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
use super::super::paths_snapshot::JsPathsSnapshot;
use super::super::paths_syntax::{dir, norm, pattern_matches};
use super::alias::candidate::{plain_route, Occupancy};
use super::manifest::{config_json, extends_entries, Extends, RouteInventory};
use super::UnknownReason;
use serde_json::Value;
use std::cell::{OnceCell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

/// Extends chains deeper than this contribute nothing further (a cycle included).
const MAX_DEPTH: usize = 8;
const CONFIG_DIR: &str = "${configDir}";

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
pub(super) enum Target {
    /// As written, resolved against `baseUrl` or the defining config's directory.
    Relative(String),
    /// Repository-relative (`${configDir}`).
    Rooted(String),
    /// An absolute path, or one that climbs out of the repository: not visible here.
    Outside,
}

#[derive(Debug, Default, Clone)]
pub(super) struct Effective {
    pub(super) base_url: Option<String>,
    /// Directory of the config that defines `paths`, and the keys with their targets.
    pub(super) paths: Option<(String, Keys)>,
    /// `moduleSuffixes`, when a config sets it: whether it is other than `[""]`.
    pub(super) suffixes: Option<bool>,
    /// `rootDirs`, when a config sets it: whether it has a second root.
    pub(super) root_dirs: Option<bool>,
    module: Option<String>,
    resolution: Option<String>,
    /// `include` and `files`, as repository-relative patterns.
    pub(super) include: Option<Vec<String>>,
    pub(super) files: Option<Vec<String>>,
    absolute_files: Vec<String>,
    pub(super) exclude: Option<Vec<String>>,
    pub(super) unreadable: bool,
    /// The chain passes a base config from outside the repository.
    pub(super) external_parent: bool,
    /// A malformed option, an unsubstituted variable, or an unproved package parent.
    pub(super) unproven: bool,
    /// Certificate A also refuses substituted configurations.
    pub(super) config_dir_substitution: bool,
    pub(super) custom_conditions: bool,
    pub(super) out_dir: Option<String>,
    pub(super) declaration_dir: Option<String>,
    /// `types` and `typeRoots` with the directory of the config that sets them.
    pub(super) types: Option<(String, Vec<String>)>,
    pub(super) type_roots: Option<(String, Vec<String>)>,
    /// The workspace packages an `extends` of the chain goes through.
    pub(super) package_parents: Vec<PackageParent>,
    /// The project references of the config itself (they are not inherited), as paths.
    pub(super) references: Vec<String>,
}

/// An `extends` entry that names a file of the workspace package `name`, linked to `dir`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PackageParent {
    pub(super) config: String,
    pub(super) name: String,
    pub(super) dir: String,
}

/// `paths` keys with their targets, in the order of the parsed map.
pub(super) type Keys = Vec<(String, Vec<Target>)>;

/// The claim test's answer, with whether the chain passed an external base config.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Claim {
    pub(super) matched: AliasMatch,
    pub(super) external_parent: bool,
}

pub(super) struct Configs<'a> {
    snapshot: &'a JsPathsSnapshot,
    configs: &'a BTreeMap<String, Option<Vec<u8>>>,
    inv: &'a RouteInventory,
    by_dir: BTreeMap<String, Vec<String>>,
    /// Configs whose `include`/`files` leave their directory, with those patterns.
    reaching: OnceCell<Vec<(String, Vec<String>)>>,
    absolute_members: OnceCell<BTreeMap<String, Vec<Rc<Effective>>>>,
    node_esm: OnceCell<bool>,
    paths_index: OnceCell<PathIndex>,
    memo: RefCell<BTreeMap<(String, String, usize), Rc<Effective>>>,
    /// The last importer asked about and its configs: the table asks importer by importer.
    last: RefCell<Option<(String, Governing)>>,
    /// The configs above each importer directory.
    above: RefCell<BTreeMap<String, Participants>>,
}

type Governing = Rc<Vec<Rc<Effective>>>;
/// The configs above an importer with their paths, nearest directory first.
pub(super) type Participants = Rc<Vec<(String, Rc<Effective>)>>;

struct IndexedPath {
    base: String,
    targets: Vec<Target>,
    uncertain: bool,
}

#[derive(Default)]
struct PathIndex {
    exact: BTreeMap<String, Vec<IndexedPath>>,
    patterns: BTreeMap<String, Vec<(String, IndexedPath)>>,
    rivals: RefCell<BTreeMap<(String, String), bool>>,
}

impl IndexedPath {
    fn rivals(&self, capture: &str, file: &str, occupancy: Occupancy<'_>) -> bool {
        self.targets.iter().any(|target| {
            if self.uncertain {
                return true;
            }
            let path = match target {
                Target::Rooted(t) => norm("", &t.replacen('*', capture, 1)),
                Target::Relative(t) => norm(&self.base, &t.replacen('*', capture, 1)),
                Target::Outside => None,
            };
            path.is_none_or(|p| p.is_empty() || !plain_route(&p, file, occupancy))
        })
    }
}

impl PathIndex {
    fn insert(&mut self, config: &Effective, has_authority: &impl Fn(&Effective) -> bool) {
        let Some((origin, keys)) = &config.paths else {
            return;
        };
        let base = config.base_url.as_ref().unwrap_or(origin);
        let uncertain = config.suffixes == Some(true) || !has_authority(config);
        for (key, targets) in keys {
            let path = IndexedPath {
                base: base.clone(),
                targets: targets.clone(),
                uncertain,
            };
            match key.split_once('*') {
                None => self.exact.entry(key.clone()).or_default().push(path),
                Some((prefix, suffix)) if !suffix.contains('*') => self
                    .patterns
                    .entry(prefix.to_owned())
                    .or_default()
                    .push((suffix.to_owned(), path)),
                Some(_) => {}
            }
        }
    }

    fn rivals(&self, spec: &str, file: &str, occupancy: Occupancy<'_>) -> bool {
        let key = (spec.to_owned(), file.to_owned());
        if let Some(&rival) = self.rivals.borrow().get(&key) {
            return rival;
        }
        let mut exact = self.exact.get(spec).into_iter().flatten();
        let splits = spec.char_indices().map(|(i, _)| i).chain([spec.len()]);
        let rival = exact.any(|path| path.rivals("", file, occupancy))
            || splits
                .flat_map(|i| {
                    let (prefix, rest) = spec.split_at(i);
                    self.patterns.get(prefix).into_iter().flatten().filter_map(
                        move |(suffix, path)| {
                            rest.strip_suffix(suffix).map(|capture| (capture, path))
                        },
                    )
                })
                .any(|(capture, path)| path.rivals(capture, file, occupancy));
        self.rivals.borrow_mut().insert(key, rival);
        rival
    }
}

/// A list of strings, or `None` for any other value.
fn strings(v: &serde_json::Value) -> Option<Vec<String>> {
    let items = v.as_array()?.iter();
    items.map(|v| v.as_str().map(str::to_owned)).collect()
}

/// Whether the options certificate A reads have the shape TypeScript gives them.
fn well_formed(value: &serde_json::Value) -> bool {
    let Some(opts) = value.get("compilerOptions") else {
        return value.is_object();
    };
    let one_star = |s: &str| s.matches('*').count() <= 1;
    let paths = opts.get("paths").is_none_or(|p| {
        p.as_object().is_some_and(|map| {
            map.iter().all(|(k, v)| {
                let targets = strings(v);
                one_star(k)
                    && targets.is_some_and(|t| {
                        t.iter()
                            .all(|t| one_star(t) && (k.contains('*') || !t.contains('*')))
                    })
            })
        })
    });
    let text = ["baseUrl", "outDir", "declarationDir"];
    let lists = ["types", "typeRoots"];
    opts.is_object()
        && paths
        && text
            .iter()
            .all(|k| opts.get(k).is_none_or(|v| v.is_string()))
        && lists
            .iter()
            .all(|k| opts.get(k).is_none_or(|v| strings(v).is_some()))
}

fn unresolved_config_dir(value: &Value, substitutes: bool) -> bool {
    match value {
        Value::String(text) => {
            let text = if substitutes {
                text.strip_prefix(CONFIG_DIR).unwrap_or(text)
            } else {
                text
            };
            text.contains(CONFIG_DIR)
        }
        Value::Array(items) => items.iter().any(|v| unresolved_config_dir(v, substitutes)),
        Value::Object(map) => map
            .iter()
            .any(|(k, v)| k.contains(CONFIG_DIR) || unresolved_config_dir(v, substitutes)),
        _ => false,
    }
}

fn has_unsubstituted_option(config: &Value) -> bool {
    config.as_object().is_some_and(|options| {
        options.iter().any(|(key, value)| match key.as_str() {
            "include" | "files" | "exclude" => unresolved_config_dir(value, true),
            "compilerOptions" => value.as_object().is_some_and(|compiler| {
                compiler.iter().any(|(key, value)| {
                    unresolved_config_dir(value, matches!(key.as_str(), "baseUrl" | "paths"))
                })
            }),
            _ => unresolved_config_dir(value, false),
        })
    })
}

/// The in-repo packages `extends` names a parent through, each with whether it is proved: the
/// entry has an explicit subpath and certificate P proves the link from the config's directory.
fn package_parents(
    inv: &RouteInventory,
    path: &str,
    value: &serde_json::Value,
) -> Vec<(PackageParent, bool)> {
    let entries = match value.get("extends") {
        Some(serde_json::Value::Array(a)) => a.iter().collect(),
        Some(v) => vec![v],
        None => Vec::new(),
    };
    let texts = entries.into_iter().filter_map(|v| v.as_str());
    texts
        .filter(|ext| !ext.starts_with('.'))
        .filter_map(|ext| {
            let (name, rest) = super::external::package_name(ext)?;
            let dir = inv.package_named(name).ok().flatten()?;
            let proved =
                !rest.is_empty() && super::identity::certificate_p(inv, path, name, dir).is_ok();
            let parent = PackageParent {
                config: path.to_owned(),
                name: name.to_owned(),
                dir: dir.to_owned(),
            };
            Some((parent, proved))
        })
        .collect()
}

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
    match value.strip_prefix(CONFIG_DIR) {
        Some(rest) => norm(leaf_dir, rest.trim_start_matches('/')),
        None => norm(config_dir, value),
    }
}

impl<'a> Configs<'a> {
    pub(super) fn new(snapshot: &'a JsPathsSnapshot) -> Self {
        let configs = &snapshot.configs;
        let inv = &snapshot.module_inventory;
        let mut by_dir: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for p in configs.keys().chain(inv.extra_configs.keys()) {
            by_dir.entry(dir(p).to_owned()).or_default().push(p.clone());
        }
        Self {
            snapshot,
            configs,
            inv,
            by_dir,
            reaching: OnceCell::new(),
            absolute_members: OnceCell::new(),
            node_esm: OnceCell::new(),
            paths_index: OnceCell::new(),
            memo: RefCell::new(BTreeMap::new()),
            last: RefCell::new(None),
            above: RefCell::default(),
        }
    }

    fn effective(&self, path: &str, leaf_dir: &str, depth: usize) -> Rc<Effective> {
        let key = (path.to_owned(), leaf_dir.to_owned(), depth);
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
                    e.absolute_files.clone_from(&parent.absolute_files);
                }
                e.unproven |= parent.unproven;
                e.config_dir_substitution |= parent.config_dir_substitution;
                e.package_parents.extend_from_slice(&parent.package_parents);
                e.custom_conditions |= parent.custom_conditions;
                e.exclude = parent.exclude.clone().or(e.exclude);
                e.out_dir = parent.out_dir.clone().or(e.out_dir);
                e.declaration_dir = parent.declaration_dir.clone().or(e.declaration_dir);
                e.types = parent.types.clone().or(e.types);
                e.type_roots = parent.type_roots.clone().or(e.type_roots);
                e.suffixes = parent.suffixes.or(e.suffixes);
                e.root_dirs = parent.root_dirs.or(e.root_dirs);
                e.module = parent.module.clone().or(e.module);
                e.resolution = parent.resolution.clone().or(e.resolution);
            }
        } else if !extends_entries(self.inv, path, bytes).is_empty() {
            e.unreadable = true; // the chain is deeper than the bound (a cycle included)
        }

        let config_dir = dir(path);
        // TypeScript reads `\` as `/` in these three lists.
        let list = |key: &str| -> Option<Vec<String>> {
            let items = value.get(key)?.as_array()?.iter();
            Some(
                items
                    .filter_map(|v| {
                        substitute(&v.as_str()?.replace('\\', "/"), config_dir, leaf_dir)
                    })
                    .collect(),
            )
        };
        e.include = list("include").or(e.include);
        if let Some(files) = value.get("files").and_then(Value::as_array) {
            e.files = list("files");
            e.absolute_files = files
                .iter()
                .filter_map(|v| {
                    let path = v.as_str()?.replace('\\', "/");
                    path.starts_with('/')
                        .then(|| self.snapshot.input_path(config_dir, &path))?
                })
                .collect();
        }
        e.exclude = list("exclude").or(e.exclude);
        e.config_dir_substitution |= bytes
            .windows(CONFIG_DIR.len())
            .any(|w| w == CONFIG_DIR.as_bytes());
        e.unproven |= !well_formed(&value) || has_unsubstituted_option(&value);
        for (parent, proved) in package_parents(self.inv, path, &value) {
            e.unproven |= !proved;
            e.package_parents.push(parent);
        }
        let references = value.get("references").and_then(|v| v.as_array());
        e.references = references
            .into_iter()
            .flatten()
            .filter_map(|r| norm(config_dir, r.get("path")?.as_str()?))
            .collect();
        if let Some(opts) = value.get("compilerOptions").and_then(|v| v.as_object()) {
            if let Some(b) = opts.get("baseUrl").and_then(|v| v.as_str()) {
                match substitute(b, config_dir, leaf_dir) {
                    Some(b) => e.base_url = Some(b),
                    None => e.unreadable = true,
                }
            }
            let below = |k: &str| norm(config_dir, opts.get(k)?.as_str()?);
            e.out_dir = below("outDir").or(e.out_dir);
            e.declaration_dir = below("declarationDir").or(e.declaration_dir);
            e.custom_conditions |= opts.contains_key("customConditions");
            let origin = |k: &str| Some((config_dir.to_owned(), strings(opts.get(k)?)?));
            e.types = origin("types").or(e.types);
            e.type_roots = origin("typeRoots").or(e.type_roots);
            if let Some(v) = opts.get("moduleSuffixes") {
                e.suffixes = Some(v != &serde_json::json!([""]));
            }
            if let Some(v) = opts.get("rootDirs") {
                e.root_dirs = Some(v.as_array().is_none_or(|roots| roots.len() > 1));
            }
            if let Some(value) = opts.get("module").and_then(|v| v.as_str()) {
                e.module = Some(value.to_ascii_lowercase());
            }
            if let Some(value) = opts.get("moduleResolution").and_then(|v| v.as_str()) {
                e.resolution = Some(value.to_ascii_lowercase());
            }
            if let Some(map) = opts.get("paths").and_then(|v| v.as_object()) {
                let mut keys = Vec::new();
                for (k, v) in map {
                    let targets = v
                        .as_array()
                        .map(|a| {
                            a.iter()
                                .filter_map(|t| t.as_str())
                                .map(|t| match t.strip_prefix(CONFIG_DIR) {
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

    /// Every config in the importer's directory and above it, nearest directory first.
    pub(super) fn participants(&self, importer: &str) -> Participants {
        let from = dir(importer);
        if let Some(p) = self.above.borrow().get(from) {
            return p.clone();
        }
        let mut out = Vec::new();
        let mut d = from;
        loop {
            for path in self.by_dir.get(d).into_iter().flatten() {
                out.push((path.clone(), self.effective(path, d, 0)));
            }
            if d.is_empty() {
                break;
            }
            d = dir(d);
        }
        let out = Rc::new(out);
        self.above.borrow_mut().insert(from.to_owned(), out.clone());
        out
    }

    /// Projects listing an absolute member, used by the package entry proof.
    pub(super) fn absolute_members(&self, importer: &str) -> &[Rc<Effective>] {
        let index = self.absolute_members.get_or_init(|| {
            let mut index = BTreeMap::<_, Vec<_>>::new();
            for path in self.by_dir.values().flatten() {
                let e = self.effective(path, dir(path), 0);
                for file in &e.absolute_files {
                    index.entry(file.clone()).or_default().push(e.clone());
                }
            }
            index
        });
        index.get(importer).map_or(&[], Vec::as_slice)
    }

    /// Whether the snapshot captured `path` as a TypeScript config by its name.
    pub(super) fn captured(&self, path: &str) -> bool {
        self.configs.contains_key(path)
    }

    /// The effective options of the config at `path`, `None` when there is none.
    pub(super) fn project(&self, path: &str) -> Option<Rc<Effective>> {
        self.inv.config_bytes(self.configs, path)?;
        Some(self.effective(path, dir(path), 0))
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
    pub(super) fn governing(&self, importer: &str) -> Governing {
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

    /// A captured project may include the importer through another file.
    pub(super) fn paths_rival(
        &self,
        spec: &str,
        file: &str,
        occupancy: Occupancy<'_>,
        has_authority: impl Fn(&Effective) -> bool,
    ) -> bool {
        let index = self.paths_index.get_or_init(|| {
            let mut index = PathIndex::default();
            for path in self
                .by_dir
                .values()
                .flatten()
                .chain(self.inv.extends.keys())
            {
                index.insert(&self.effective(path, dir(path), 0), &has_authority);
            }
            index
        });
        index.rivals(spec, file, occupancy)
    }

    pub(super) fn may_use_node_esm_rules(&self) -> bool {
        // A project can import a file outside its config directory.
        *self.node_esm.get_or_init(|| {
            self.by_dir.values().flatten().any(|path| {
                let config = self.effective(path, dir(path), 0);
                matches!(
                    config.resolution.as_deref().or(config.module.as_deref()),
                    Some("node16" | "node18" | "node20" | "nodenext")
                )
            })
        })
    }

    pub(super) fn strict_relative_config(&self, importer: &str, index: bool) -> bool {
        self.governing(importer).iter().all(|config| {
            !config.external_parent
                && !config.unproven
                && !config.config_dir_substitution
                && !(index && config.resolution.as_deref() == Some("classic"))
        })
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
            if e.claims(spec, exists) {
                return AliasMatch::Claimed;
            }
        }
        if unreadable {
            AliasMatch::Unreadable
        } else {
            AliasMatch::None
        }
    }
}

impl Effective {
    pub(super) fn claims(&self, spec: &str, exists: &dyn Fn(&str) -> bool) -> bool {
        if let Some((def_dir, keys)) = &self.paths {
            if let Some((key, capture, targets)) = best_key(keys, spec) {
                let base = self.base_url.as_deref().unwrap_or(def_dir);
                // A target outside the repository, or under a module suffix, may exist.
                let resolves = targets.iter().any(|t| match t {
                    Target::Rooted(t) => exists(&t.replace('*', capture)),
                    Target::Relative(t) => {
                        norm(base, &t.replace('*', capture)).is_none_or(|p| exists(&p))
                    }
                    Target::Outside => true,
                });
                if key != "*" || resolves || self.suffixes == Some(true) {
                    return true;
                }
            }
        }
        self.base_url.as_ref().is_some_and(|base| {
            self.suffixes == Some(true) || norm(base, spec).is_some_and(|p| exists(&p))
        })
    }
}

/// Whether two one-star keys with the prefix length of the chosen `key` match `spec`.
pub(super) fn tied<T>(keys: &[(String, Vec<T>)], key: &str, spec: &str) -> bool {
    let Some((prefix, _)) = key.split_once('*') else {
        return false;
    };
    let same = keys.iter().filter(|(k, _)| {
        k.split_once('*').is_some_and(|(pre, post)| {
            pre == prefix
                && spec.len() >= pre.len() + post.len()
                && spec.starts_with(pre)
                && spec.ends_with(post)
        })
    });
    same.count() > 1
}

/// TypeScript's key choice: an exact key, else the one-star key with the longest prefix.
pub(super) fn best_key<'k, T>(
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
