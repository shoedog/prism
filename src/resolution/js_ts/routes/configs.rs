//! The alias flag certificate N needs: does any `tsconfig*.json`/`jsconfig.json` in an
//! ancestor directory of the importer map the specifier (a `paths` key, or `baseUrl` plus
//! the specifier reaching a file)? Certificate A (slice 1) decides WHICH file; slice 0 only
//! asks whether a config claims the specifier, so a claimed specifier is never `External`.
use super::super::paths_syntax::{dir, jsonc, norm};
use super::manifest::{extends_entries, Extends, RouteInventory};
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

#[derive(Debug, Default, Clone)]
struct Effective {
    base_url: Option<String>,
    /// Directory of the config that defines `paths`, and the keys with their targets.
    paths: Option<(String, Vec<(String, Vec<String>)>)>,
    unreadable: bool,
    /// The chain passes a base config from outside the repository.
    external_parent: bool,
    /// `moduleSuffixes` other than `[""]` is set on the chain (slice 2a refuses).
    module_suffixes: bool,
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
    memo: RefCell<BTreeMap<(String, String), Rc<Effective>>>,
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
        for p in configs.keys() {
            by_dir.entry(dir(p).to_owned()).or_default().push(p.clone());
        }
        Self {
            configs,
            inv,
            by_dir,
            memo: RefCell::new(BTreeMap::new()),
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
        let Some(value) = jsonc(bytes) else {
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
                e.module_suffixes |= parent.module_suffixes;
                if parent.base_url.is_some() {
                    e.base_url.clone_from(&parent.base_url);
                }
                if parent.paths.is_some() {
                    e.paths.clone_from(&parent.paths);
                }
            }
        } else if !extends_entries(self.inv, path, bytes).is_empty() {
            e.unreadable = true; // the chain is deeper than the bound (a cycle included)
        }

        let config_dir = dir(path);
        if let Some(opts) = value.get("compilerOptions").and_then(|v| v.as_object()) {
            if let Some(m) = opts.get("moduleSuffixes") {
                e.module_suffixes = m != &serde_json::json!([""]);
            }
            if let Some(b) = opts.get("baseUrl").and_then(|v| v.as_str()) {
                match substitute(b, config_dir, leaf_dir) {
                    Some(b) => e.base_url = Some(b),
                    None => e.unreadable = true,
                }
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
                                    Some(rest) => format!(
                                        "/{}",
                                        norm(leaf_dir, rest.trim_start_matches('/'))
                                            .unwrap_or_default()
                                    ),
                                    None => t.to_owned(),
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

    /// Whether a config in an ancestor directory of `importer` sets `moduleSuffixes` (with
    /// its `extends` chain) to anything but `[""]`.
    pub(super) fn module_suffixes(&self, importer: &str) -> bool {
        let mut d = dir(importer);
        loop {
            if self
                .by_dir
                .get(d)
                .into_iter()
                .flatten()
                .any(|path| self.effective(path, d, 0).module_suffixes)
            {
                return true;
            }
            if d.is_empty() {
                return false;
            }
            d = dir(d);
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
        let mut d = dir(importer);
        loop {
            for path in self.by_dir.get(d).into_iter().flatten() {
                let e = self.effective(path, d, 0);
                unreadable |= e.unreadable;
                *external_parent |= e.external_parent;
                if let Some((def_dir, keys)) = &e.paths {
                    if let Some((key, capture, targets)) = best_key(keys, spec) {
                        let base = e.base_url.as_deref().unwrap_or(def_dir);
                        let resolves = targets.iter().any(|t| {
                            let t = t.replace('*', capture);
                            let p = match t.strip_prefix('/') {
                                Some(rooted) => Some(rooted.to_owned()),
                                None => norm(base, &t),
                            };
                            p.is_some_and(|p| exists(&p))
                        });
                        if key != "*" || resolves {
                            return AliasMatch::Claimed;
                        }
                    }
                }
                if let Some(base) = &e.base_url {
                    if norm(base, spec).is_some_and(|p| exists(&p)) {
                        return AliasMatch::Claimed;
                    }
                }
            }
            if d.is_empty() {
                break;
            }
            d = dir(d);
        }
        if unreadable {
            AliasMatch::Unreadable
        } else {
            AliasMatch::None
        }
    }
}

/// TypeScript's key choice: an exact key, else the one-star key with the longest prefix.
fn best_key<'k>(
    keys: &'k [(String, Vec<String>)],
    spec: &'k str,
) -> Option<(&'k str, &'k str, &'k [String])> {
    if let Some((k, t)) = keys.iter().find(|(k, _)| !k.contains('*') && k == spec) {
        return Some((k, "", t));
    }
    let mut best: Option<(usize, &str, &str, &[String])> = None;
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
