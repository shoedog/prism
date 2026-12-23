//! The alias flag certificates P and N need: does a TypeScript config that can govern the
//! importer map the specifier (a `paths` key, or `baseUrl` plus the specifier reaching a
//! file)? Certificate A (slice 1) decides WHICH file; slice 0 only asks whether a config
//! claims the specifier, so a claimed specifier is never `External`.
//!
//! The configs that can govern an importer: every `tsconfig*.json`/`jsconfig*.json` in an
//! ancestor directory, and any other one whose `include` or `files` (its own or inherited)
//! leaves its directory and matches the importer. Known limits: a config under another file
//! name used only on a command line (`tsc -p configs/web.json`), an importer that joins a
//! program only through another file's import, and an off-chain config that cannot be parsed.
use super::super::paths_syntax::{dir, norm, pattern_matches};
use super::manifest::{config_json, extends_entries, Extends, RouteInventory};
use super::UnknownReason;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

/// Extends chains deeper than this contribute nothing further (a cycle included).
const MAX_DEPTH: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AliasMatch {
    /// No config on the chain claims the specifier.
    None,
    /// A config claims it: a `paths` key matches (a bare `*` key only when a target
    /// exists), or `baseUrl` plus the specifier reaches a file.
    Claimed,
    /// No config claims it, but a config on the chain could not be read.
    Unreadable,
}

/// One `paths` target.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Target {
    /// As written, resolved against `baseUrl` or the defining config's directory.
    Relative(String),
    /// Repository-relative (`${configDir}`).
    Rooted(String),
    /// An absolute path, or one that climbs out of the repository: not visible here.
    Outside,
}

#[derive(Debug, Default, Clone)]
struct Effective {
    base_url: Option<String>,
    /// Directory of the config that defines `paths`, and the keys with their targets.
    paths: Option<(String, Vec<(String, Vec<Target>)>)>,
    /// `moduleSuffixes`, when a config sets it: whether it is other than `[""]`.
    suffixes: Option<bool>,
    /// `rootDirs`, when a config sets it: whether it has a second root.
    root_dirs: Option<bool>,
    /// `include` and `files`, as repository-relative patterns.
    include: Option<Vec<String>>,
    files: Option<Vec<String>>,
    unreadable: bool,
    /// The chain passes a base config from outside the repository.
    external_parent: bool,
}

/// The claim test's answer, with whether the chain passed an external base config.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Claim {
    pub(super) matched: AliasMatch,
    pub(super) external_parent: bool,
}

pub(super) struct Configs<'a> {
    configs: &'a BTreeMap<String, Option<Vec<u8>>>,
    inv: &'a RouteInventory,
    by_dir: BTreeMap<String, Vec<String>>,
    /// Configs whose `include`/`files` leave their directory, with those patterns.
    reaching: std::cell::OnceCell<Vec<(String, Vec<String>)>>,
    memo: RefCell<BTreeMap<(String, String), Rc<Effective>>>,
    /// The last importer asked about and its configs: the table asks importer by importer.
    last: RefCell<Option<(String, Governing)>>,
}

type Governing = Rc<Vec<Rc<Effective>>>;

/// The text every path a pattern matches starts with (up to a character that is not plain).
fn literal(pattern: &str) -> &str {
    let end = pattern
        .find(['*', '?', '[', '{', '\\', ':'])
        .unwrap_or(pattern.len());
    &pattern[..end]
}

fn inside(path: &str, dir: &str) -> bool {
    let rest = path.strip_prefix(dir);
    dir.is_empty() || rest.is_some_and(|r| r.is_empty() || r.starts_with('/'))
}

fn substitute(value: &str, config_dir: &str, leaf_dir: &str) -> Option<String> {
    match value.strip_prefix("${configDir}") {
        Some(rest) => norm(leaf_dir, rest.trim_start_matches('/')),
        None => norm(config_dir, value),
    }
}

impl<'a> Configs<'a> {
    pub(super) fn new(
        configs: &'a BTreeMap<String, Option<Vec<u8>>>,
        inv: &'a RouteInventory,
    ) -> Self {
        let mut by_dir: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for p in configs.keys().chain(inv.extra_configs.keys()) {
            by_dir.entry(dir(p).to_owned()).or_default().push(p.clone());
        }
        Self {
            configs,
            inv,
            by_dir,
            reaching: std::cell::OnceCell::new(),
            memo: RefCell::new(BTreeMap::new()),
            last: RefCell::new(None),
        }
    }

    fn effective(&self, path: &str, leaf_dir: &str, depth: usize) -> Rc<Effective> {
        let key = (path.to_owned(), leaf_dir.to_owned());
        if let Some(e) = self.memo.borrow().get(&key) {
            return e.clone();
        }
        let e = Rc::new(self.compute(path, leaf_dir, depth));
        self.memo.borrow_mut().insert(key, e.clone());
        e
    }

    fn compute(&self, path: &str, leaf_dir: &str, depth: usize) -> Effective {
        let unreadable = Effective {
            unreadable: true,
            ..Effective::default()
        };
        let Some(bytes) = self.inv.config_bytes(self.configs, path) else {
            return Effective::default();
        };
        let Some(bytes) = bytes else {
            return unreadable;
        };
        let Some(value) = config_json(bytes) else {
            return unreadable;
        };
        let mut e = Effective::default();
        if depth < MAX_DEPTH {
            // Each entry names its first present candidate. A missing or unreadable
            // in-repo parent may set `paths`/`baseUrl`, so it makes the chain unreadable.
            let mut targets = Vec::new();
            for entry in extends_entries(self.inv, path, bytes) {
                match entry {
                    Extends::Paths(candidates) => match candidates
                        .iter()
                        .find(|c| self.inv.config_bytes(self.configs, c).is_some())
                    {
                        Some(t) => targets.push(t.clone()),
                        None => e.unreadable = true,
                    },
                    Extends::External => e.external_parent = true,
                    Extends::Invalid => e.unreadable = true,
                }
            }
            for t in targets {
                let parent = self.effective(&t, leaf_dir, depth + 1);
                e.unreadable |= parent.unreadable;
                e.external_parent |= parent.external_parent;
                if parent.base_url.is_some() {
                    e.base_url.clone_from(&parent.base_url);
                }
                if parent.paths.is_some() {
                    e.paths.clone_from(&parent.paths);
                }
                if parent.include.is_some() {
                    e.include.clone_from(&parent.include);
                }
                if parent.files.is_some() {
                    e.files.clone_from(&parent.files);
                }
                e.suffixes = parent.suffixes.or(e.suffixes);
                e.root_dirs = parent.root_dirs.or(e.root_dirs);
            }
        } else if !extends_entries(self.inv, path, bytes).is_empty() {
            e.unreadable = true; // the chain is deeper than the bound (a cycle included)
        }

        let config_dir = dir(path);
        let list = |key: &str| -> Option<Vec<String>> {
            let items = value.get(key)?.as_array()?.iter();
            Some(
                items
                    .filter_map(|v| substitute(v.as_str()?, config_dir, leaf_dir))
                    .collect(),
            )
        };
        e.include = list("include").or(e.include);
        e.files = list("files").or(e.files);
        if let Some(opts) = value.get("compilerOptions").and_then(|v| v.as_object()) {
            if let Some(b) = opts.get("baseUrl").and_then(|v| v.as_str()) {
                match substitute(b, config_dir, leaf_dir) {
                    Some(b) => e.base_url = Some(b),
                    None => e.unreadable = true,
                }
            }
            if let Some(v) = opts.get("moduleSuffixes") {
                e.suffixes = Some(v != &serde_json::json!([""]));
            }
            if let Some(v) = opts.get("rootDirs") {
                e.root_dirs = Some(v.as_array().is_none_or(|roots| roots.len() > 1));
            }
            if let Some(map) = opts.get("paths").and_then(|v| v.as_object()) {
                let mut keys = Vec::new();
                for (k, v) in map {
                    let targets = v
                        .as_array()
                        .map(|a| {
                            a.iter()
                                .filter_map(|t| t.as_str())
                                .map(|t| match t.strip_prefix("${configDir}") {
                                    Some(rest) => norm(leaf_dir, rest.trim_start_matches('/'))
                                        .map_or(Target::Outside, Target::Rooted),
                                    None if t.starts_with('/') || t.contains(['\\', ':']) => {
                                        Target::Outside
                                    }
                                    None => Target::Relative(t.to_owned()),
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    keys.push((k.clone(), targets));
                }
                e.paths = Some((config_dir.to_owned(), keys));
            }
        }
        e
    }

    /// Whether a config on `importer`'s chain claims `spec`; `exists` says whether a path
    /// names a file or directory entry the module step could reach.
    pub(super) fn claim(&self, importer: &str, spec: &str, exists: &dyn Fn(&str) -> bool) -> Claim {
        let mut external_parent = false;
        let matched = self.matched(importer, spec, exists, &mut external_parent);
        Claim {
            matched,
            external_parent,
        }
    }

    /// The configs that can govern `importer`: nearest directory first, then those whose
    /// `include`/`files` reach it from elsewhere.
    fn governing(&self, importer: &str) -> Governing {
        if let Some((last, configs)) = &*self.last.borrow() {
            if last == importer {
                return configs.clone();
            }
        }
        let configs = Rc::new(self.governing_uncached(importer));
        *self.last.borrow_mut() = Some((importer.to_owned(), configs.clone()));
        configs
    }

    fn governing_uncached(&self, importer: &str) -> Vec<Rc<Effective>> {
        let mut out = Vec::new();
        let mut d = dir(importer);
        loop {
            for path in self.by_dir.get(d).into_iter().flatten() {
                out.push(self.effective(path, d, 0));
            }
            if d.is_empty() {
                break;
            }
            d = dir(d);
        }
        let reaching = self.reaching.get_or_init(|| {
            let mut all = Vec::new();
            for path in self.by_dir.values().flatten() {
                let own = dir(path);
                let e = self.effective(path, own, 0);
                let outside: Vec<String> = [&e.include, &e.files]
                    .into_iter()
                    .flatten()
                    .flatten()
                    .filter(|p| !inside(p, own))
                    .cloned()
                    .collect();
                if !outside.is_empty() {
                    all.push((path.clone(), outside));
                }
            }
            all
        });
        for (path, patterns) in reaching {
            // An unsupported pattern may match.
            let hit = |p: &String| {
                p.is_empty()
                    || importer.starts_with(literal(p))
                        && pattern_matches(p, importer).unwrap_or(true)
            };
            if patterns.iter().any(hit) && !inside(importer, dir(path)) {
                out.push(self.effective(path, dir(path), 0));
            }
        }
        out
    }

    /// Why a config that can govern `importer` may make a relative specifier name another
    /// file: `moduleSuffixes`, `rootDirs`, or an option that could not be read.
    pub(super) fn other_file(&self, importer: &str) -> Option<UnknownReason> {
        let configs = self.governing(importer);
        if configs.iter().any(|e| e.suffixes == Some(true)) {
            Some(UnknownReason::ModuleSuffixes)
        } else if configs.iter().any(|e| e.root_dirs == Some(true)) {
            Some(UnknownReason::RootDirs)
        } else if configs.iter().any(|e| e.unreadable) {
            Some(UnknownReason::AliasMayClaim)
        } else {
            None
        }
    }

    fn matched(
        &self,
        importer: &str,
        spec: &str,
        exists: &dyn Fn(&str) -> bool,
        external_parent: &mut bool,
    ) -> AliasMatch {
        let mut unreadable = false;
        for e in self.governing(importer).iter() {
            unreadable |= e.unreadable;
            *external_parent |= e.external_parent;
            if let Some((def_dir, keys)) = &e.paths {
                if let Some((key, capture, targets)) = best_key(keys, spec) {
                    let base = e.base_url.as_deref().unwrap_or(def_dir);
                    // A target outside the repository, or under a module suffix, cannot be
                    // shown absent.
                    let resolves = targets.iter().any(|t| match t {
                        Target::Rooted(t) => exists(&t.replace('*', capture)),
                        Target::Relative(t) => {
                            norm(base, &t.replace('*', capture)).is_none_or(|p| exists(&p))
                        }
                        Target::Outside => true,
                    });
                    if key != "*" || resolves || e.suffixes == Some(true) {
                        return AliasMatch::Claimed;
                    }
                }
            }
            if let Some(base) = &e.base_url {
                if e.suffixes == Some(true) || norm(base, spec).is_some_and(|p| exists(&p)) {
                    return AliasMatch::Claimed;
                }
            }
        }
        if unreadable {
            AliasMatch::Unreadable
        } else {
            AliasMatch::None
        }
    }
}

/// TypeScript's key choice: an exact key, else the one-star key with the longest prefix.
fn best_key<'k, T>(
    keys: &'k [(String, Vec<T>)],
    spec: &'k str,
) -> Option<(&'k str, &'k str, &'k [T])> {
    if let Some((k, t)) = keys.iter().find(|(k, _)| !k.contains('*') && k == spec) {
        return Some((k, "", t));
    }
    let mut best: Option<(usize, &str, &str, &[T])> = None;
    for (k, t) in keys {
        let Some((pre, post)) = k.split_once('*') else {
            continue;
        };
        if post.contains('*') {
            continue;
        }
        if spec.len() >= pre.len() + post.len() && spec.starts_with(pre) && spec.ends_with(post) {
            let capture = &spec[pre.len()..spec.len() - post.len()];
            if best.is_none_or(|(len, ..)| pre.len() > len) {
                best = Some((pre.len(), k, capture, t));
            }
        }
    }
    best.map(|(_, k, c, t)| (k, c, t))
}

#[cfg(test)]
mod tests {
    use super::best_key;

    fn keys(names: &[&str]) -> Vec<(String, Vec<String>)> {
        names
            .iter()
            .map(|k| ((*k).to_owned(), vec![format!("target-of-{k}")]))
            .collect()
    }

    #[test]
    fn the_longest_prefix_wins_in_either_key_order() {
        // `$` sorts before `*`, so a map ordered by key lists the longer prefix first.
        for names in [["a$*", "a*", "*"], ["*", "a*", "a$*"], ["a*", "*", "a$*"]] {
            let k = keys(&names);
            let (key, capture, targets) = best_key(&k, "a$b").unwrap();
            assert_eq!((key, capture), ("a$*", "b"), "{names:?}");
            assert_eq!(targets, ["target-of-a$*"]);
        }
    }

    #[test]
    fn an_exact_key_beats_a_star_key() {
        let k = keys(&["a*", "ab"]);
        assert_eq!(best_key(&k, "ab").map(|(k, c, _)| (k, c)), Some(("ab", "")));
    }

    #[test]
    fn a_key_without_a_star_matches_only_the_exact_specifier() {
        let k = keys(&["ab", "c*"]);
        assert!(best_key(&k, "x").is_none());
        assert_eq!(best_key(&k, "ab").map(|(k, _, _)| k), Some("ab"));
        assert_eq!(
            best_key(&k, "cd").map(|(k, c, _)| (k, c)),
            Some(("c*", "d"))
        );
    }

    #[test]
    fn a_key_with_two_stars_matches_nothing() {
        let k = keys(&["a*b*"]);
        assert!(best_key(&k, "axbx").is_none());
        // A prefix and suffix that overlap in the specifier do not match either.
        let k = keys(&["ab*ba"]);
        assert!(best_key(&k, "aba").is_none());
    }
}
