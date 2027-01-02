//! C7 of the alias certificate: which path a bundler or test-runner configuration above the
//! importer maps the specifier to, read as text and never executed.
//!
//! A matching entry must name the certified file. Certificate A also accepts an absent target.
//!
//! A table is read completely when it is an object or array literal, a `const` that holds one and
//! is used for nothing else, or a conditional of these. A spread, a call, an import, a computed
//! key, an assignment, a value outside the closed list of `values.rs`, or a regular expression of
//! other parts than `^` (optional for jest), plain text, `(.*)`, `(.*?)`, `(.+)`, `([^/]+)` and
//! `$` leaves it unread, and an unread table answers by three cases:
//! - a spelled entry matches the specifier, or the unread text spells it: unread, a refusal;
//! - otherwise, with a part whose names the text does not spell: it agrees, a known limit,
//!   counted (`bundler_computed_alias`);
//! - otherwise, with a part no reader follows (`Tables::hidden`: the table handed to a variable or
//!   a call, `??=`, `alias({ entries })`): unread, a refusal.
//!
//! A matching entry is unread when its `<rootDir>` is unknown or a listed extension names a rival.
//! For package entries, a configured list must also include the extension added to the value.
//!
//! The reader does not ask which tool owns a table, so it assumes no order: the tools disagree on
//! what a key matches and on which of two matching entries wins. From the source or the
//! documentation of each, December 2026:
//!
//! | Tool (table) | Key | Winner | Join |
//! |---|---|---|---|
//! | Vite, Vitest, Rollup and what builds on Vite (`alias`) | a string is literal: the name, or the name and `/`; a `RegExp` `find` matches anywhere | first | `replace(find, replacement)` |
//! | webpack, Next, craco (`resolve.alias`) | name or name and `/`; in an object a final `$` is exact; one `*` in newer versions, literal before | first | replacement and rest; `*` once |
//! | Rspack, Rsbuild, Rolldown (`resolve.alias`) | as webpack | first; a replacement that is a file takes no rest | as webpack |
//! | Turbopack (`resolveAlias`) | the whole name, or one `*` | longest prefix | `*` |
//! | esbuild, tsup, tsdown (`alias`) | name or name and `/` | longest | replacement and rest |
//! | jest (`moduleNameMapper`) | regular expression, searched anywhere | first | the value, `$1`.. expanded, is the whole path |
//! | babel module-resolver (`alias`) | `^..` and `..$` are regular expressions, else name or name and `/` | first | value and rest |
//! | Metro (`extraNodeModules`) | the package name | one | value and subpath |
//! | module-alias (`_moduleAliases`), Nuxt | name or name and `/` | longest | value and rest |
//! | SvelteKit (`kit.alias`) | name or name and `/`; `/*` for what is below | most specific | value and rest |
//!
//! All matches of the second column count. babel's regular expressions and every relative string
//! value (Parcel, `_moduleAliases`, most of babel, Rsbuild, Turbopack and SvelteKit) are unread.
use super::super::super::paths_syntax::norm;
use super::super::alias::candidate::{meets, Meets, Occupancy};
use super::super::manifest::{join, RouteInventory};
use super::super::{identity, RouteProof, UnknownReason};
use super::values::{Entry, Key, Tables};
use super::{above, regex_name, Bundlers, Table};
use std::collections::BTreeSet;

/// What one configuration's entry for the specifier names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Names {
    /// The answer, or an absent target that certificate A accepts.
    Agrees,
    Other,
    Unread,
}

/// `$1`..`$9` of `value` from the captures; `None` for any other use of `$`. A group the
/// expression does not have is empty for jest and stays `$N` for `String.replace`: unread there.
fn expand(value: &str, captures: &regex::Captures<'_>, mapper: bool) -> Option<String> {
    let mut parts = value.split('$');
    let mut out = parts.next()?.to_owned();
    for part in parts {
        let digit = part.chars().next()?.to_digit(10).filter(|d| *d > 0)?;
        let rest = &part[1..];
        let missing = !mapper && digit as usize >= captures.len();
        if missing || rest.starts_with(|c: char| c.is_ascii_digit()) {
            return None;
        }
        out += captures.get(digit as usize).map_or("", |m| m.as_str());
        out += rest;
    }
    Some(out)
}

/// The paths an entry may map `spec` to, one per reading some tool gives it (the table in the
/// module documentation): empty when no tool matches it, `None` for a value that was not read.
fn mapped(entry: &Entry, spec: &str) -> Vec<Option<String>> {
    let value = entry.value.as_deref();
    match &entry.key {
        Key::Pattern(None) => vec![None],
        Key::Pattern(Some(p)) => {
            let (Some(hit), Some(captures)) = (p.find(spec), p.captures(spec)) else {
                // `\W` and `\b` differ between the engines beyond ASCII.
                return if value.is_none() && !spec.is_ascii() {
                    vec![None]
                } else {
                    Vec::new()
                };
            };
            let to = value.and_then(|v| expand(v, &captures, entry.mapper));
            if entry.mapper {
                return vec![to.and_then(|to| norm("", &to))];
            }
            // `specifier.replace(find, replacement)`; whether the replacement ends in `/` is
            // not kept, so what follows the match is joined both ways.
            let rest = &spec[hit.end()..];
            let joined = to
                .as_deref()
                .and_then(|to| norm(to, rest.trim_start_matches('/')));
            if rest.is_empty() || rest.starts_with('/') {
                return vec![joined];
            }
            vec![to.and_then(|to| norm("", &format!("{to}{rest}"))), joined]
        }
        Key::Name(name) => {
            let value = value.filter(|v| !v.contains('$'));
            let below = |rest: &str| value.and_then(|v| norm(v, rest.trim_start_matches('/')));
            let mut out = Vec::new();
            if let Some(exact) = name.strip_suffix('$') {
                if spec == exact {
                    return vec![below("")];
                }
            } else if let Some((pre, post)) = name.split_once('*') {
                let rest = spec.strip_prefix(pre);
                if let Some(capture) = rest.and_then(|r| r.strip_suffix(post)) {
                    out.push(value.and_then(|v| norm("", &v.replacen('*', capture, 1))));
                }
            } else if let Some(rest) = spec.strip_prefix(name.as_str()) {
                if !name.is_empty()
                    && (rest.is_empty() || (rest.starts_with('/') || name.ends_with('/')))
                {
                    out.push(below(rest));
                }
            }
            if regex_name(name, spec) {
                out.push(None);
            }
            out
        }
    }
}

/// The certified answer and what the snapshot knows of the paths a table names.
pub(in super::super) struct Ask<'q> {
    pub(in super::super) spec: &'q str,
    pub(in super::super) answer: &'q str,
    pub(in super::super) proof: RouteProof,
    pub(in super::super) occupancy: Occupancy<'q>,
    /// The target of a captured link at exactly this path.
    pub(in super::super) link: &'q dyn Fn(&str) -> Option<String>,
}

impl Ask<'_> {
    /// A path in `node_modules` names the in-repo package only with evidence of the link.
    fn names(&self, inv: &RouteInventory, path: &str, tables: &Tables) -> Names {
        let package = self.proof == RouteProof::PackageSource;
        let possible = if package {
            &tables.package_extensions.possible
        } else {
            &tables.alias_extensions
        };
        let extension_conflict = |p: &str| {
            let added = self.answer.strip_prefix(p).unwrap_or_default();
            let index_ext = added.strip_prefix("/index");
            let missing = package
                && tables
                    .package_extensions
                    .common
                    .as_ref()
                    .is_some_and(|list| !list.contains(index_ext.unwrap_or(added)));
            let taken = |stem: &str| {
                let listed = possible.iter().filter(|e| package || *e != ".d.ts");
                let mut names = listed.map(|e| format!("{stem}{e}"));
                names.any(|n| n != self.answer && (self.occupancy)(&n).is_some())
            };
            !added.is_empty()
                && (missing || taken(p) || (index_ext.is_some() && taken(&format!("{p}/index"))))
        };
        let below = |p: &str| match meets(p, self.answer, self.occupancy) {
            Meets::Other => Names::Other,
            Meets::Answer if extension_conflict(p) => Names::Unread,
            Meets::Nothing if package => Names::Unread,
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

fn worse(a: Names, b: Names) -> Names {
    match (a, b) {
        (Names::Other, _) | (_, Names::Other) => Names::Other,
        (Names::Unread, _) | (_, Names::Unread) => Names::Unread,
        _ => Names::Agrees,
    }
}

impl Table {
    fn names(&self, inv: &RouteInventory, ask: &Ask<'_>) -> Option<Names> {
        if self.unread {
            return Some(Names::Unread);
        }
        self.named(inv, ask)
            .or_else(|| (self.tables.hidden && !self.computed).then_some(Names::Unread))
    }

    /// `None` when no entry in the table names the specifier.
    fn named(&self, inv: &RouteInventory, ask: &Ask<'_>) -> Option<Names> {
        let readings = self.tables.entries.iter().flat_map(|e| mapped(e, ask.spec));
        let hit = readings
            .map(|to| to.map_or(Names::Unread, |p| ask.names(inv, &p, &self.tables)))
            .reduce(worse);
        let regex = || self.names.iter().any(|n| regex_name(n, ask.spec));
        match hit {
            Some(names) if self.tables.open => Some(worse(names, Names::Unread)),
            None if self.claims(ask.spec) || regex() => Some(Names::Unread),
            _ => hit,
        }
    }
}

impl Bundlers<'_> {
    /// C7 for the configurations above `importer`; a `package.json` there that was not read may
    /// hold a table.
    pub(in super::super) fn certify(
        &self,
        importer: &str,
        ask: &Ask<'_>,
    ) -> Result<(), UnknownReason> {
        let lost = |d: &str| self.inv.packages.contains_key(d) && self.inv.pkg(d).is_none();
        let start = if above(importer).any(lost) {
            Names::Unread
        } else {
            Names::Agrees
        };
        let tables = self.tables_above(importer).into_iter();
        let all = tables
            .filter_map(|t| t.names(self.inv, ask))
            .fold(start, worse);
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

    /// Another file is a rival. Package entries also refuse a named, unread replacement.
    /// With no importer, every captured table counts.
    pub(in super::super) fn elsewhere(&self, importer: Option<&str>, ask: &Ask<'_>) -> bool {
        let package_entry = ask.proof == RouteProof::PackageSource;
        let key = (ask.spec.to_owned(), ask.answer.to_owned(), package_entry);
        if !self.others.borrow().contains_key(&key) {
            let dirs: BTreeSet<&str> = self
                .by_dir
                .keys()
                .copied()
                .chain(self.inv.packages.keys().map(String::as_str))
                .collect();
            let other = dirs.into_iter().filter(|d| {
                let mut tables = self.tables_in(d).into_iter();
                tables.any(|t| {
                    if package_entry {
                        matches!(t.named(self.inv, ask), Some(Names::Other | Names::Unread))
                    } else {
                        t.names(self.inv, ask) == Some(Names::Other)
                    }
                })
            });
            let other = other.map(str::to_owned).collect();
            self.others.borrow_mut().insert(key.clone(), other);
        }
        let above = |d: &str| {
            importer.is_some_and(|i| {
                d.is_empty() || i.strip_prefix(d).is_some_and(|r| r.starts_with('/'))
            })
        };
        self.others.borrow()[&key].iter().any(|d| !above(d))
    }
}
