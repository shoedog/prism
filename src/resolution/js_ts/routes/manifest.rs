//! The route inventory captured with the paths snapshot: every `package.json` and
//! `pnpm-workspace.yaml` outside `node_modules` and `.git` (directories the indexing walk
//! skips included), the configuration files that captured configs extend under other file
//! names, and whether the inventory is complete. Package identity (certificate P) and the
//! external certificate (N) read only this inventory, so it joins the snapshot topology.
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// Bytes above this size are not read (`package.json`, workspace manifests, extended configs).
const MAX_BYTES: u64 = 262_144;
/// Entries the scan of skipped directories may visit before the inventory is incomplete.
const BLOCKED_SCAN_ENTRIES: usize = 200_000;
/// Extended configuration files read beyond the captured `tsconfig*.json`/`jsconfig.json`.
const EXTENDS_FILES: usize = 1_000;

#[derive(Debug, Clone, Default)]
pub(crate) struct RouteInventory {
    /// Package directory (`""` for the root) -> `package.json` bytes; `None` when unread.
    pub(crate) packages: BTreeMap<String, Option<Vec<u8>>>,
    /// Directory -> `pnpm-workspace.yaml` bytes; `None` when unread.
    pub(crate) pnpm: BTreeMap<String, Option<Vec<u8>>>,
    /// Extended configuration files whose names the paths snapshot does not capture.
    pub(crate) extends: BTreeMap<String, Option<Vec<u8>>>,
    /// False when any input could not be read or a budget was exhausted. Default false:
    /// an inventory lost to a serde round trip certifies nothing.
    pub(crate) complete: bool,
    /// Whether the indexing walk saw a JS-family source file; without one nothing is kept.
    pub(crate) js_present: bool,
    /// `tsconfig*.json`/`jsconfig*.json` names the paths snapshot does not capture.
    pub(super) extra_configs: BTreeMap<String, Option<Vec<u8>>>,
    /// Lock files (their first bytes), `.yarnrc.yml` and the `.npmrc` settings read.
    pub(super) manager_files: BTreeMap<String, Option<Vec<u8>>>,
    /// Bundler, test-runner and transpiler configurations.
    pub(super) bundler: BTreeMap<String, Option<Vec<u8>>>,
    /// Directories whose listing is not complete (`""` for the root).
    unread_dirs: BTreeSet<String>,
    blocked_dirs: Vec<String>,
    links: Vec<String>,
    /// Parsed `package.json` values by package directory, and package directories by name.
    values: BTreeMap<String, serde_json::Value>,
    names: BTreeMap<String, Vec<String>>,
}

pub(crate) fn js_source_name(name: &str) -> bool {
    [".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs", ".mts", ".cts"]
        .iter()
        .any(|e| name.ends_with(e))
}

fn read_capped(path: &Path) -> Option<Vec<u8>> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_BYTES {
        return None;
    }
    std::fs::read(path).ok()
}

/// The first `n` bytes of a file.
fn read_head(path: &Path, n: usize) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut out = Vec::new();
    let file = std::fs::File::open(path).ok()?;
    file.take(n as u64).read_to_end(&mut out).ok()?;
    Some(out)
}

pub(super) fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_owned()
    } else {
        format!("{dir}/{name}")
    }
}

impl RouteInventory {
    /// One entry of the indexing walk. `blocked` is the walk's own verdict (symlink, hidden
    /// name, skipped directory); a blocked directory is scanned later for manifests only.
    pub(crate) fn observe(
        &mut self,
        path: &Path,
        rel: &str,
        name: &str,
        ft: &std::fs::FileType,
        blocked: bool,
    ) -> Option<Vec<u8>> {
        let dir = super::super::paths_syntax::dir(rel).to_owned();
        if ft.is_symlink() && name != "node_modules" {
            self.links.push(rel.to_owned());
        }
        if ft.is_dir() {
            if blocked && !ft.is_symlink() && name != ".git" && name != "node_modules" {
                self.blocked_dirs.push(rel.to_owned());
            }
            return None;
        }
        if !blocked && ft.is_file() && js_source_name(name) {
            self.js_present = true;
        }
        let readable = !blocked && ft.is_file();
        if !ft.is_symlink() || path.is_file() {
            self.observe_settings(path, rel, name, ft.is_file());
        }
        match name {
            "package.json" => {
                let bytes = readable.then(|| read_capped(path)).flatten();
                self.packages.insert(dir, bytes.clone());
                bytes
            }
            "pnpm-workspace.yaml" => {
                let bytes = readable.then(|| read_capped(path)).flatten();
                self.pnpm.insert(dir, bytes);
                None
            }
            _ => None,
        }
    }

    /// Configuration files certificates P and N read beside the manifests (hidden names
    /// included; a symbolic link counts as unread).
    fn observe_settings(&mut self, path: &Path, rel: &str, name: &str, regular: bool) {
        use super::manager::{npmrc_settings, LOCK_HEAD, MANAGER_FILES};
        if MANAGER_FILES.contains(&name) {
            let settings = name.starts_with('.');
            let bytes = regular
                .then(|| {
                    if settings {
                        read_capped(path)
                    } else {
                        read_head(path, LOCK_HEAD)
                    }
                })
                .flatten();
            let bytes = if name == ".npmrc" {
                bytes.map(|b| npmrc_settings(&b))
            } else {
                bytes
            };
            self.manager_files.insert(rel.to_owned(), bytes);
        } else if super::bundler::config_name(name) {
            let bytes = regular.then(|| read_capped(path)).flatten();
            self.bundler.insert(rel.to_owned(), bytes);
        } else {
            let n = name.to_ascii_lowercase();
            let config = (n.starts_with("tsconfig") || n.starts_with("jsconfig"))
                && n.ends_with(".json")
                && n != "tsconfig.json"
                && n != "jsconfig.json"
                && !n.starts_with("tsconfig.");
            if config {
                let bytes = regular.then(|| read_capped(path)).flatten();
                self.extra_configs.insert(rel.to_owned(), bytes);
            }
        }
    }

    /// The indexing walk could not list all of directory `dir`.
    pub(crate) fn unread(&mut self, dir: &str) {
        self.unread_dirs.insert(dir.to_owned());
    }

    /// Whether the listing of the directory of `p`, of `p` itself, or of a directory above
    /// them is not complete: a competing file may be missing from it.
    pub(super) fn unread_near(&self, p: &str) -> bool {
        if self.unread_dirs.is_empty() {
            return false;
        }
        let mut d = p;
        loop {
            if self.unread_dirs.contains(d) {
                return true;
            }
            if d.is_empty() {
                return false;
            }
            d = super::super::paths_syntax::dir(d);
        }
    }

    /// After the indexing walk: scan the skipped directories for manifests and read the
    /// configuration files captured configs extend. Nothing is kept for a repository
    /// without JS-family sources.
    pub(crate) fn finish(
        &mut self,
        root: &Path,
        walk_complete: bool,
        configs: &BTreeMap<String, Option<Vec<u8>>>,
    ) {
        if !self.js_present {
            *self = Self::default();
            return;
        }
        self.complete = walk_complete && self.unread_dirs.is_empty();
        if !walk_complete {
            self.unread(""); // the walk's entry budget: any directory may be cut
        }
        // A directory linked from outside the repository may hold a package.
        for link in std::mem::take(&mut self.links) {
            let target = root.join(link).canonicalize();
            if target.is_ok_and(|t| t.is_dir() && !t.starts_with(root)) {
                self.complete = false;
            }
        }
        let mut budget = BLOCKED_SCAN_ENTRIES;
        for dir in std::mem::take(&mut self.blocked_dirs) {
            if !self.scan_blocked(root, &dir, &mut budget) {
                self.complete = false;
                break;
            }
        }
        if self.packages.values().any(Option::is_none) || self.pnpm.values().any(Option::is_none) {
            self.complete = false;
        }
        self.index();
        self.read_extends(root, configs);
    }

    fn index(&mut self) {
        for (dir, bytes) in &self.packages {
            if let Some(v) = package_json(bytes.as_deref()) {
                if let Some(name) = v.get("name").and_then(|n| n.as_str()) {
                    self.names
                        .entry(name.to_owned())
                        .or_default()
                        .push(dir.clone());
                }
                self.values.insert(dir.clone(), v);
            }
        }
    }

    /// The parsed `package.json` of package directory `dir`.
    pub(crate) fn pkg(&self, dir: &str) -> Option<&serde_json::Value> {
        self.values.get(dir)
    }

    fn scan_blocked(&mut self, root: &Path, dir: &str, budget: &mut usize) -> bool {
        let mut pending = vec![dir.to_owned()];
        while let Some(dir) = pending.pop() {
            let full = root.join(&dir);
            if full.join("CACHEDIR.TAG").exists() {
                continue; // a cache directory (cargo `target/`): no package lives there
            }
            let Ok(entries) = std::fs::read_dir(&full) else {
                return false;
            };
            for entry in entries {
                let Ok(entry) = entry else { return false };
                if *budget == 0 {
                    return false;
                }
                *budget -= 1;
                let Ok(ft) = entry.file_type() else {
                    return false;
                };
                let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                    if ft.is_dir() {
                        return false;
                    }
                    continue;
                };
                let rel = join(&dir, &name);
                if ft.is_dir() {
                    if name != ".git" && name != "node_modules" {
                        pending.push(rel);
                    }
                } else if ft.is_file() && name == "package.json" {
                    self.packages
                        .insert(dir.clone(), read_capped(&entry.path()));
                } else if ft.is_file() && name == "pnpm-workspace.yaml" {
                    self.pnpm.insert(dir.clone(), read_capped(&entry.path()));
                } else if ft.is_symlink() && name == "package.json" {
                    self.packages.insert(dir.clone(), None);
                } else if ft.is_symlink() && name == "pnpm-workspace.yaml" {
                    self.pnpm.insert(dir.clone(), None);
                } else if ft.is_symlink() && name != "node_modules" {
                    let target = entry.path().canonicalize();
                    if target.is_ok_and(|t| t.is_dir() && !t.starts_with(root)) {
                        return false;
                    }
                }
            }
        }
        true
    }

    /// Package directory of the unique in-repo `package.json` named `name`, `Err` when two
    /// or more carry it, `Ok(None)` when none does.
    pub(crate) fn package_named(&self, name: &str) -> Result<Option<&str>, ()> {
        match self.names.get(name).map(Vec::as_slice) {
            None | Some([]) => Ok(None),
            Some([dir]) => Ok(Some(dir.as_str())),
            Some(_) => Err(()),
        }
    }

    fn read_extends(&mut self, root: &Path, configs: &BTreeMap<String, Option<Vec<u8>>>) {
        let mut pending: Vec<(String, Vec<u8>)> = configs
            .iter()
            .chain(&self.extra_configs)
            .filter_map(|(p, b)| Some((p.clone(), b.clone()?)))
            .collect();
        let mut seen: BTreeSet<String> = configs
            .keys()
            .chain(self.extra_configs.keys())
            .cloned()
            .collect();
        while let Some((path, bytes)) = pending.pop() {
            for target in extends_candidates(self, &path, &bytes) {
                if !seen.insert(target.clone()) {
                    continue;
                }
                let full = root.join(&target);
                match std::fs::symlink_metadata(&full) {
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                    Ok(m) if m.is_dir() => continue,
                    _ => {}
                }
                if self.extends.len() >= EXTENDS_FILES {
                    self.complete = false;
                    return;
                }
                let read = read_capped(&full);
                if let Some(b) = &read {
                    pending.push((target.clone(), b.clone()));
                }
                self.extends.insert(target, read);
            }
        }
    }

    /// Bytes of a configuration file: captured by the paths snapshot or by `read_extends`.
    /// `None` when absent; `Some(None)` when present but unread.
    pub(crate) fn config_bytes<'a>(
        &'a self,
        configs: &'a BTreeMap<String, Option<Vec<u8>>>,
        path: &str,
    ) -> Option<Option<&'a [u8]>> {
        configs
            .get(path)
            .or_else(|| self.extra_configs.get(path))
            .or_else(|| self.extends.get(path))
            .map(Option::as_deref)
    }

    /// Topology entry, only for a repository with JS-family sources, so other repositories
    /// keep their topology: every input the table reads besides the indexed file set, that is
    /// the captured configuration files, the listing's completeness, and the files prism does
    /// not index that can compete with an indexed one (`entries`: the walk's entries).
    pub(crate) fn topology(&self, entries: &BTreeMap<String, u8>) -> Option<(String, String)> {
        if !self.js_present {
            return None;
        }
        let digest = |m: &BTreeMap<String, Option<Vec<u8>>>| -> BTreeMap<String, String> {
            m.iter()
                .map(|(k, v)| {
                    let h = v
                        .as_ref()
                        .map(|b| format!("{:x}", Sha256::digest(b)))
                        .unwrap_or_else(|| "opaque".into());
                    (k.clone(), h)
                })
                .collect()
        };
        let competitors: Vec<(&String, &u8)> = entries
            .iter()
            .filter(|(p, kind)| **kind != 1 && super::rule_f::competes(entries, p))
            .collect();
        let bytes = bincode::serialize(&(
            "js-module-routes-v2",
            [
                &self.packages,
                &self.pnpm,
                &self.extends,
                &self.extra_configs,
                &self.manager_files,
                &self.bundler,
            ]
            .map(digest),
            competitors,
            &self.unread_dirs,
            self.complete,
        ))
        .expect("route inventory serializes");
        Some((
            "js_paths_module_routes".into(),
            format!("{:x}", Sha256::digest(bytes)),
        ))
    }
}

/// `package.json` is strict JSON (npm reads it with `JSON.parse`); a BOM is tolerated.
pub(crate) fn package_json(bytes: Option<&[u8]>) -> Option<serde_json::Value> {
    let b = bytes?;
    let b = b.strip_prefix(b"\xef\xbb\xbf").unwrap_or(b);
    serde_json::from_slice::<serde_json::Value>(b)
        .ok()
        .filter(serde_json::Value::is_object)
}

/// One `extends` entry of a config.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Extends {
    /// The files it may name, in TypeScript's order: as written, with `.json`, and (a
    /// package or directory) its `tsconfig.json`.
    Paths([String; 3]),
    /// A package name with no in-repo `package.json`: a base config from outside the
    /// repository (an assumption: it is taken to set no `paths`/`baseUrl` that name files
    /// here; counted as `alias_external_parent`).
    External,
    /// Not readable as a reference (not a string, absolute, escaping the root, or a name
    /// two in-repo packages carry).
    Invalid,
}

/// The `extends` entries of a config (a string, or an array whose later entries win).
pub(crate) fn extends_entries(inv: &RouteInventory, config: &str, bytes: &[u8]) -> Vec<Extends> {
    use super::super::paths_syntax::{dir, jsonc, norm};
    let Some(value) = jsonc(bytes) else {
        return Vec::new();
    };
    let list: Vec<Option<String>> = match value.get("extends") {
        None => return Vec::new(),
        Some(serde_json::Value::String(s)) => vec![Some(s.clone())],
        Some(serde_json::Value::Array(a)) => {
            a.iter().map(|v| v.as_str().map(str::to_owned)).collect()
        }
        Some(_) => vec![None],
    };
    list.into_iter()
        .map(|ext| {
            let Some(ext) = ext else {
                return Extends::Invalid;
            };
            let base = if ext.starts_with('.') {
                norm(dir(config), &ext)
            } else if let Some((name, rest)) = super::external::package_name(&ext) {
                match inv.package_named(name) {
                    Ok(None) => return Extends::External,
                    Ok(Some(d)) => package_config(inv, d, rest),
                    Err(()) => None,
                }
            } else {
                None
            };
            match base {
                Some(p) => {
                    Extends::Paths([p.clone(), format!("{p}.json"), join(&p, "tsconfig.json")])
                }
                None => Extends::Invalid,
            }
        })
        .collect()
}

/// The path `extends: "<package>[/<rest>]"` names in the in-repo package at `dir`, as
/// TypeScript reads it: through `exports` when the package has it (an exact key with a
/// string target; any other shape is not read), else the `tsconfig` field for the bare name.
fn package_config(inv: &RouteInventory, dir: &str, rest: &str) -> Option<String> {
    use super::super::paths_syntax::norm;
    let pkg = inv.pkg(dir)?;
    if let Some(exports) = pkg.get("exports") {
        let target = if rest.is_empty() {
            exports.as_str().or_else(|| exports.get(".")?.as_str())
        } else {
            exports.get(format!("./{rest}"))?.as_str()
        };
        return norm(dir, target?);
    }
    match pkg.get("tsconfig") {
        Some(field) if rest.is_empty() => norm(dir, field.as_str()?),
        _ => norm(dir, rest),
    }
}

/// Every file the `extends` entries of a config may name (for `read_extends`).
fn extends_candidates(inv: &RouteInventory, config: &str, bytes: &[u8]) -> Vec<String> {
    extends_entries(inv, config, bytes)
        .into_iter()
        .flat_map(|e| match e {
            Extends::Paths(p) => p.to_vec(),
            _ => Vec::new(),
        })
        .collect()
}

/// One workspace manifest: its directory, globs, and whether pnpm reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Manifest {
    pub(crate) dir: String,
    pub(crate) globs: Vec<String>,
    pub(crate) pnpm: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ManifestError {
    /// No ancestor directory of the importer holds a workspace manifest.
    None,
    /// `package.json` `workspaces` and `pnpm-workspace.yaml` in one directory disagree.
    Ambiguous,
    /// The manifest could not be read as data.
    Unreadable,
}

fn workspaces_field(value: &serde_json::Value) -> Option<Result<Vec<String>, ()>> {
    let ws = value.get("workspaces")?;
    let list = match ws {
        serde_json::Value::Array(a) => a,
        serde_json::Value::Object(o) => match o.get("packages") {
            Some(serde_json::Value::Array(a)) => a,
            _ => return Some(Err(())),
        },
        _ => return Some(Err(())),
    };
    Some(
        list.iter()
            .map(|v| v.as_str().map(str::to_owned).ok_or(()))
            .collect(),
    )
}

impl RouteInventory {
    /// The workspace manifest governing `importer`: the nearest ancestor directory with a
    /// `package.json` `workspaces` field or a `pnpm-workspace.yaml` with `packages`.
    pub(crate) fn manifest_for(&self, importer: &str) -> Result<Manifest, ManifestError> {
        use super::super::paths_syntax::dir;
        let mut d = dir(importer);
        loop {
            let npm = match self.packages.get(d) {
                Some(None) => return Err(ManifestError::Unreadable),
                Some(Some(_)) => self.pkg(d).and_then(workspaces_field),
                None => None,
            };
            let pnpm = match self.pnpm.get(d) {
                Some(Some(b)) => match pnpm_packages(b) {
                    Ok(p) => p.map(Ok),
                    Err(()) => Some(Err(())),
                },
                Some(None) => Some(Err(())),
                None => None,
            };
            match (npm, pnpm) {
                (None, None) => {}
                (Some(Err(())), _) | (_, Some(Err(()))) => return Err(ManifestError::Unreadable),
                (Some(Ok(a)), Some(Ok(b))) => {
                    if a != b {
                        return Err(ManifestError::Ambiguous);
                    }
                    return Ok(Manifest {
                        dir: d.to_owned(),
                        globs: b,
                        pnpm: true,
                    });
                }
                (Some(Ok(globs)), None) => {
                    return Ok(Manifest {
                        dir: d.to_owned(),
                        globs,
                        pnpm: false,
                    })
                }
                (None, Some(Ok(globs))) => {
                    return Ok(Manifest {
                        dir: d.to_owned(),
                        globs,
                        pnpm: true,
                    })
                }
            }
            if d.is_empty() {
                return Err(ManifestError::None);
            }
            d = dir(d);
        }
    }
}

/// The `packages` list of `pnpm-workspace.yaml`: `Ok(None)` without the key, `Err` for
/// any shape this reader does not know (anchors, multi-line scalars, nested maps).
pub(crate) fn pnpm_packages(bytes: &[u8]) -> Result<Option<Vec<String>>, ()> {
    let text = std::str::from_utf8(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes))
        .map_err(|_| ())?;
    let mut out: Option<Vec<String>> = None;
    let mut inside = false;
    for raw in text.lines() {
        let line = strip_comment(raw);
        if line.trim().is_empty() {
            continue;
        }
        let top = !line.starts_with([' ', '\t']);
        if top && !line.starts_with('-') {
            inside = false;
            if let Some(rest) = line.strip_prefix("packages:") {
                if out.is_some() {
                    return Err(());
                }
                let rest = rest.trim();
                if rest.is_empty() {
                    inside = true;
                    out = Some(Vec::new());
                } else if let Some(flow) = rest.strip_prefix('[').and_then(|r| r.strip_suffix(']'))
                {
                    let items = flow
                        .split(',')
                        .filter(|s| !s.trim().is_empty())
                        .map(scalar)
                        .collect::<Result<Vec<_>, ()>>()?;
                    out = Some(items);
                } else {
                    return Err(());
                }
            }
            continue;
        }
        if inside {
            let item = line.trim_start().strip_prefix('-').ok_or(())?;
            out.as_mut().expect("inside packages").push(scalar(item)?);
        }
    }
    Ok(out)
}

fn strip_comment(line: &str) -> &str {
    let mut quote = None;
    for (i, c) in line.char_indices() {
        match (quote, c) {
            (None, '\'' | '"') => quote = Some(c),
            (Some(q), c) if c == q => quote = None,
            (None, '#') if i == 0 || line[..i].ends_with([' ', '\t']) => return &line[..i],
            _ => {}
        }
    }
    line
}

fn scalar(s: &str) -> Result<String, ()> {
    let s = s.trim();
    let unquoted = if let Some(inner) = s.strip_prefix('\'').and_then(|r| r.strip_suffix('\'')) {
        inner
    } else if let Some(inner) = s.strip_prefix('"').and_then(|r| r.strip_suffix('"')) {
        if inner.contains('\\') {
            return Err(());
        }
        inner
    } else {
        if s.is_empty() || s.starts_with(['&', '*', '|', '>', '[', '{', '!', '%', '@', '`']) {
            return Err(());
        }
        s
    };
    if unquoted.is_empty() {
        return Err(());
    }
    Ok(unquoted.to_owned())
}

/// Whether workspace glob `glob` (relative to the manifest directory) matches `rel`.
/// Literal segments, `*` within a segment and `**` as a whole segment are supported;
/// `Err` for any other glob syntax.
pub(crate) fn glob_matches(glob: &str, rel: &str) -> Result<bool, ()> {
    let g = glob
        .strip_prefix("./")
        .unwrap_or(glob)
        .trim_end_matches('/');
    if g.is_empty()
        || g.starts_with('/')
        || g.contains(['?', '[', ']', '{', '}', '(', ')', '\\'])
        || g.split('/').any(|s| s == ".." || s == "." || s.is_empty())
    {
        return Err(());
    }
    let pat: Vec<&str> = g.split('/').collect();
    if pat.iter().any(|s| s.contains("**") && *s != "**") {
        return Err(());
    }
    let path: Vec<&str> = rel.split('/').collect();
    Ok(segments_match(&pat, &path))
}

fn segments_match(p: &[&str], s: &[&str]) -> bool {
    match p.split_first() {
        None => s.is_empty(),
        Some((&"**", rest)) => (0..=s.len()).any(|k| segments_match(rest, &s[k..])),
        Some((head, rest)) => {
            !s.is_empty() && segment_match(head, s[0]) && segments_match(rest, &s[1..])
        }
    }
}

fn segment_match(p: &str, s: &str) -> bool {
    let parts: Vec<&str> = p.split('*').collect();
    if parts.len() == 1 {
        return p == s;
    }
    let (first, last) = (parts[0], parts[parts.len() - 1]);
    if !s.starts_with(first)
        || !s[first.len()..].ends_with(last)
        || s.len() < first.len() + last.len()
    {
        return false;
    }
    let mut rest = &s[first.len()..s.len() - last.len()];
    for mid in &parts[1..parts.len() - 1] {
        match rest.find(mid) {
            Some(i) => rest = &rest[i + mid.len()..],
            None => return false,
        }
    }
    true
}

#[cfg(test)]
mod scan_tests {
    use super::*;

    fn dir_with(files: &[&str]) -> tempfile::TempDir {
        let d = tempfile::TempDir::new().unwrap();
        for f in files {
            let full = d.path().join(f);
            std::fs::create_dir_all(full.parent().unwrap()).unwrap();
            std::fs::write(full, "{}").unwrap();
        }
        d
    }

    #[test]
    fn the_scan_budget_counts_entries_and_fails_closed() {
        let d = dir_with(&[".hid/a.txt", ".hid/b.txt", ".hid/c.txt"]);
        let mut inv = RouteInventory::default();
        // Three entries do not fit a budget of two.
        let mut budget = 2;
        assert!(!inv.scan_blocked(d.path(), ".hid", &mut budget));
        // Nor a budget of zero; with room, every entry is charged once.
        assert!(!inv.scan_blocked(d.path(), ".hid", &mut 0));
        let mut budget = 10;
        assert!(inv.scan_blocked(d.path(), ".hid", &mut budget));
        assert_eq!(budget, 7);
    }

    #[test]
    fn a_missing_directory_fails_the_scan() {
        let d = dir_with(&[]);
        assert!(!RouteInventory::default().scan_blocked(d.path(), ".gone", &mut 10));
    }

    #[cfg(unix)]
    #[test]
    fn a_non_utf8_entry_name_is_skipped_not_fatal() {
        use std::os::unix::ffi::OsStrExt;
        let d = dir_with(&[".hid/package.json"]);
        let bad = d
            .path()
            .join(".hid")
            .join(std::ffi::OsStr::from_bytes(b"\xff.txt"));
        if std::fs::write(&bad, b"x").is_err() {
            return; // the filesystem refuses such names (APFS): nothing to observe
        }
        let mut inv = RouteInventory::default();
        assert!(inv.scan_blocked(d.path(), ".hid", &mut 10));
        assert!(inv.packages.contains_key(".hid"));
        assert_eq!(inv.packages.len(), 1);
    }
}
