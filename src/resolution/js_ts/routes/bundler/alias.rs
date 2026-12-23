//! C7 of the alias certificate: which path a bundler or test-runner configuration above the
//! importer maps the specifier to, read as text and never executed.
//!
//! In each literal alias table the first literal entry that matches the specifier is its entry
//! `E`. `E` is established when nothing the text leaves open (a spread, a computed or unread
//! key) can come before it or, in an object table, replace it, and the file does not touch the
//! table elsewhere. A specifier that only an unread form spells (`Table::claims` without a
//! literal entry) is unread. The tables are read by `values.rs`.
use super::super::super::paths_syntax::{dir, norm};
use super::super::alias::candidate::{meets, Meets, Occupancy};
use super::super::manifest::{join, RouteInventory};
use super::super::{identity, UnknownReason};
use super::values::{Item, Key, Literal};
use super::{Bundlers, Table};

/// What one configuration's entry for the specifier names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Names {
    /// The answer, or nothing that exists.
    Agrees,
    Other,
    Unread,
}

/// `$1`..`$9` of `value` from the captures; `None` for any other use of `$`.
fn expand(value: &str, captures: &regex::Captures<'_>) -> Option<String> {
    let mut parts = value.split('$');
    let mut out = parts.next()?.to_owned();
    for part in parts {
        let digit = part.chars().next()?.to_digit(10).filter(|d| *d > 0)?;
        let rest = &part[1..];
        if rest.starts_with(|c: char| c.is_ascii_digit()) {
            return None;
        }
        out += captures.get(digit as usize).map_or("", |m| m.as_str());
        out += rest;
    }
    Some(out)
}

/// The path an entry maps `spec` to: outer `None` when it does not match, inner when its
/// value was not read.
fn mapped(mapper: bool, key: &Key, value: Option<&str>, spec: &str) -> Option<Option<String>> {
    match key {
        Key::Pattern(p) => {
            let captures = p.captures(spec)?;
            let hit = captures.get(0)?;
            Some(value.and_then(|v| {
                let to = expand(v, &captures)?;
                if mapper {
                    return norm("", &to);
                }
                // `specifier.replace(find, replacement)`.
                (hit.start() == 0).then(|| norm("", &format!("{to}{}", &spec[hit.end()..])))?
            }))
        }
        Key::Name(name) => {
            let value = value.filter(|v| !v.contains('$'));
            if let Some(exact) = name.strip_suffix('$') {
                return (spec == exact).then(|| value.map(str::to_owned));
            }
            if let Some((pre, post)) = name.split_once('*') {
                let hit = !post.contains('*')
                    && spec.len() >= pre.len() + post.len()
                    && spec.starts_with(pre)
                    && spec.ends_with(post);
                return hit.then(|| {
                    let capture = &spec[pre.len()..spec.len() - post.len()];
                    norm("", &value?.replace('*', capture))
                });
            }
            let rest = spec.strip_prefix(name.trim_end_matches('/'))?;
            if name.is_empty() || !(rest.is_empty() || rest.starts_with('/')) {
                return None;
            }
            Some(value.and_then(|v| norm(v, rest.trim_start_matches('/'))))
        }
    }
}

/// The certified answer and what the snapshot knows of the paths a table names.
pub(in super::super) struct Ask<'q> {
    pub(in super::super) spec: &'q str,
    pub(in super::super) answer: &'q str,
    pub(in super::super) occupancy: Occupancy<'q>,
    /// The target of a captured link at exactly this path.
    pub(in super::super) link: &'q dyn Fn(&str) -> Option<String>,
}

impl Ask<'_> {
    /// What `path` names; a path below `<D>/node_modules/<name>` counts as the in-repo package
    /// of that name only with evidence of the link.
    fn names(&self, inv: &RouteInventory, path: &str) -> Names {
        let below = |p: &str| match meets(p, self.answer, self.occupancy) {
            Meets::Other => Names::Other,
            Meets::Answer | Meets::Nothing => Names::Agrees,
        };
        let split = if let Some(rest) = path.strip_prefix("node_modules/") {
            Some(("", rest))
        } else {
            path.split_once("/node_modules/")
        };
        let Some((base, rest)) = split else {
            return below(path);
        };
        let (name, sub) = super::super::alias::package::split(rest);
        let [package] = inv.packages_named(name) else {
            return Names::Unread;
        };
        let at = join(base, &format!("node_modules/{name}"));
        let linked = if (self.occupancy)(&at).is_some() {
            match (self.link)(&at) {
                Some(target) if target == *package => true,
                _ => return Names::Other,
            }
        } else {
            let from = join(base, "package.json");
            identity::certificate_p(inv, &from, name, package).is_ok()
        };
        if !linked || sub.split('/').any(|s| s == "node_modules") {
            return Names::Unread;
        }
        below(&join(package, sub))
    }
}

impl Literal {
    fn names(&self, inv: &RouteInventory, ask: &Ask<'_>, mentions: usize) -> Option<Names> {
        let hits = self.items.iter().enumerate().filter_map(|(i, item)| {
            let Item::Entry(key, value) = item else {
                return None;
            };
            let to = mapped(self.mapper, key, value.as_deref(), ask.spec)?;
            Some((i, to.map_or(Names::Unread, |p| ask.names(inv, &p))))
        });
        if !self.ordered {
            let open = self.items.iter().any(|i| matches!(i, Item::Open));
            let worst = hits.map(|(_, n)| n).reduce(worse)?;
            return Some(if open {
                worse(worst, Names::Unread)
            } else {
                worst
            });
        }
        let (at, names) = { hits }.next()?;
        let open = |items: &[Item]| items.iter().any(|i| matches!(i, Item::Open));
        let again = |items: &[Item]| {
            items.iter().any(|i| match (i, &self.items[at]) {
                (Item::Entry(Key::Name(a), _), Item::Entry(Key::Name(b), _)) => a == b,
                (Item::Entry(Key::Pattern(a), _), Item::Entry(Key::Pattern(b), _)) => {
                    a.as_str() == b.as_str()
                }
                _ => false,
            })
        };
        let later = &self.items[at + 1..];
        let established = !open(&self.items[..at])
            && !(self.object && (open(later) || again(later)))
            && mentions <= self.own;
        Some(if established {
            names
        } else {
            worse(names, Names::Unread)
        })
    }
}

fn worse(a: Names, b: Names) -> Names {
    match (a, b) {
        (Names::Other, _) | (_, Names::Other) => Names::Other,
        (Names::Unread, _) | (_, Names::Unread) => Names::Unread,
        _ => Names::Agrees,
    }
}

impl Table {
    /// `None` when nothing in the configuration spells the specifier.
    fn names(&self, inv: &RouteInventory, ask: &Ask<'_>) -> Option<Names> {
        if self.unread {
            return Some(Names::Unread);
        }
        let literal = self
            .literal
            .iter()
            .filter_map(|t| t.names(inv, ask, self.mentions))
            .reduce(worse);
        literal.or_else(|| self.claims(ask.spec).then_some(Names::Unread))
    }
}

impl Bundlers<'_> {
    /// C7 for the configurations above `importer`.
    pub(in super::super) fn certify(
        &self,
        importer: &str,
        ask: &Ask<'_>,
    ) -> Result<(), UnknownReason> {
        let tables = self.tables_above(importer).into_iter();
        let all = tables
            .filter_map(|t| t.names(self.inv, ask))
            .fold(Names::Agrees, worse);
        match all {
            Names::Agrees => Ok(()),
            Names::Other => Err(UnknownReason::AliasBundlerConflict),
            Names::Unread => Err(UnknownReason::AliasBundlerUnread),
        }
    }

    /// Known limit 2: a configuration above `importer` fills its table in code and spells no
    /// entry for the specifier.
    pub(in super::super) fn computed(&self, importer: &str, ask: &Ask<'_>) -> bool {
        let mut tables = self.tables_above(importer).into_iter();
        tables.any(|t| t.computed && t.names(self.inv, ask).is_none())
    }

    /// Known limit 3: a configuration that is not above the importer maps the specifier to
    /// another file.
    pub(in super::super) fn elsewhere(&self, importer: &str, ask: &Ask<'_>) -> bool {
        let key = (ask.spec.to_owned(), ask.answer.to_owned());
        if !self.others.borrow().contains_key(&key) {
            let dirs: std::collections::BTreeSet<&str> = self
                .by_dir
                .keys()
                .copied()
                .chain(self.inv.packages.keys().map(String::as_str))
                .collect();
            let other = dirs.into_iter().filter(|d| {
                let mut tables = self.tables_in(d).into_iter();
                tables.any(|t| t.names(self.inv, ask) == Some(Names::Other))
            });
            let other = other.map(str::to_owned).collect();
            self.others.borrow_mut().insert(key.clone(), other);
        }
        let above =
            |d: &str| d.is_empty() || importer.strip_prefix(d).is_some_and(|r| r.starts_with('/'));
        self.others.borrow()[&key].iter().any(|d| !above(d))
    }
}
