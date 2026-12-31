//! Rule F: one indexed source file for a path, independent of extension priority (the
//! place where `moduleResolution` modes, Node and bundlers differ).
use super::manifest::{join, RouteInventory};
use super::{JsModuleRoute, RouteProof, UnknownReason};
use std::collections::BTreeSet;

const SOURCE_EXTS: [&str; 8] = [".ts", ".tsx", ".mts", ".cts", ".js", ".jsx", ".mjs", ".cjs"];
/// The extensions some profile adds to a path that has none (no profile adds `.cjs`/`.cts`).
const ADDED_EXTS: [&str; 6] = [".ts", ".tsx", ".mts", ".js", ".jsx", ".mjs"];
/// Of those, the ones Node and TypeScript do not both leave to the directory index or both
/// read before it: some bundlers read `x.mjs`, and TypeScript `x.jsx`, where Node reads
/// `x/index.js`.
const LATE_EXTS: [&str; 3] = [".mjs", ".mts", ".jsx"];
const DECL_EXTS: [&str; 3] = [".d.ts", ".d.mts", ".d.cts"];

/// `x.d.ts`, `x.d.mts`, `x.d.cts` and TypeScript's arbitrary-extension `x.d.css.ts`.
fn declaration(p: &str) -> bool {
    let name = p.rsplit('/').next().unwrap_or(p);
    DECL_EXTS.iter().any(|e| name.ends_with(e)) || (name.ends_with(".ts") && name.contains(".d."))
}

fn source(p: &str) -> bool {
    SOURCE_EXTS.iter().any(|e| p.ends_with(e)) && !declaration(p)
}

/// Emitted-name substitution: the sources a `.js`/`.jsx`/`.mjs`/`.cjs` name is emitted from,
/// and the declaration a `.js`/`.mjs`/`.cjs` name is described by.
fn substitutions(p: &str) -> (Vec<String>, Option<String>) {
    for (emitted, sources, decl) in [
        (".js", &[".ts", ".tsx"][..], Some(".d.ts")),
        (".jsx", &[".tsx"][..], None),
        (".mjs", &[".mts"][..], Some(".d.mts")),
        (".cjs", &[".cts"][..], Some(".d.cts")),
    ] {
        if let Some(stem) = p.strip_suffix(emitted) {
            return (
                sources.iter().map(|s| format!("{stem}{s}")).collect(),
                decl.map(|d| format!("{stem}{d}")),
            );
        }
    }
    (Vec::new(), None)
}

/// The declaration that can describe a JavaScript source for a type lookup.
pub(super) fn field_declaration(file: &str) -> Option<String> {
    if let Some(stem) = file.strip_suffix(".jsx") {
        return Some(format!("{stem}.d.ts"));
    }
    substitutions(file).1
}

/// TypeScript-family and JavaScript-family files: Node and tsc order a file against a
/// directory index differently across the two families.
fn ts_family(p: &str) -> bool {
    [".ts", ".tsx", ".mts", ".cts"]
        .iter()
        .any(|e| p.ends_with(e))
}

pub(super) struct RuleF<'a> {
    pub(super) indexed: &'a BTreeSet<String>,
    /// Every entry of the paths snapshot's walk: a candidate that exists on disk but is
    /// not indexed still competes (it can be the file another convention loads).
    pub(super) entries: &'a std::collections::BTreeMap<String, u8>,
    pub(super) inv: &'a RouteInventory,
}

/// Suffixes React Native's and other platform bundlers put before the extension.
pub(super) const PLATFORM_SUFFIXES: [&str; 4] = [".ios", ".android", ".native", ".web"];
/// What Node's CommonJS lookup adds to a path besides `.js`.
const NODE_EXTS: [&str; 2] = [".json", ".node"];

/// Whether `spec` ends in a directory segment: Node and TypeScript read the directory only.
fn directory_only(spec: &str) -> bool {
    matches!(spec, "." | "..") || ["/", "/.", "/.."].iter().any(|e| spec.ends_with(e))
}

impl RuleF<'_> {
    pub(super) fn present(&self, p: &str) -> bool {
        self.indexed.contains(p) || self.entries.get(p).is_some_and(|kind| *kind != 1)
    }

    fn file_candidates(&self, p: &str) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        if p.is_empty() {
            return out;
        }
        if source(p) {
            out.insert(p.to_owned());
        }
        out.extend(substitutions(p).0);
        out.extend(ADDED_EXTS.iter().map(|e| format!("{p}{e}")));
        out.retain(|c| !declaration(c) && self.present(c));
        out
    }

    fn index_candidates(&self, p: &str) -> BTreeSet<String> {
        ADDED_EXTS
            .iter()
            .map(|e| join(p, &format!("index{e}")))
            .filter(|c| self.present(c))
            .collect()
    }

    fn declaration_exists(&self, p: &str) -> bool {
        let mut c: Vec<String> = DECL_EXTS.iter().map(|e| format!("{p}{e}")).collect();
        c.extend(DECL_EXTS.iter().map(|e| join(p, &format!("index{e}"))));
        c.extend(substitutions(p).1);
        if declaration(p) {
            c.push(p.to_owned());
        }
        c.iter().any(|c| self.present(c))
    }

    /// A file prism does not index that some profile loads for `p`: the extension-less file,
    /// `p.json`/`p.node` (Node tries them after `p.js` and before the directory), the same in
    /// the directory index, or a platform variant (`p.native.ts`).
    fn unindexed_competitor(
        &self,
        p: &str,
        files: &BTreeSet<String>,
        index: &BTreeSet<String>,
    ) -> bool {
        if p.is_empty() {
            return false;
        }
        let bare = !source(p) && !declaration(p) && self.present(p);
        let spelled = files.contains(p);
        let node = |stem: &str, winners: &BTreeSet<String>| {
            !winners.contains(&format!("{stem}.js"))
                && NODE_EXTS
                    .iter()
                    .any(|e| self.present(&format!("{stem}{e}")))
        };
        let platform = |stem: &str| {
            PLATFORM_SUFFIXES.iter().any(|s| {
                SOURCE_EXTS
                    .iter()
                    .any(|e| self.present(&format!("{stem}{s}{e}")))
            })
        };
        if bare || (!spelled && (node(p, files) || platform(p))) {
            return true;
        }
        let stem = join(p, "index");
        (files.is_empty() || self.added_late(p, files)) && (node(&stem, index) || platform(&stem))
    }

    /// Whether the only file is `p` plus an extension that some profiles read after the
    /// directory index, or not at all.
    fn added_late(&self, p: &str, files: &BTreeSet<String>) -> bool {
        let late = |f: &String| LATE_EXTS.iter().any(|e| f.strip_suffix(e) == Some(p));
        files.len() == 1 && files.iter().all(late)
    }

    /// Rule F on a repository path (`directory`: the specifier names the directory only). A candidate that exists but is not indexed competes
    /// like any other; a file beats the directory index only within one family and with no
    /// `package.json` in the directory (Node reads `button/index.js` where tsc reads
    /// `button.tsx`; a nested manifest's `main` wins in Node and in ES-format `node16`).
    pub(super) fn path(&self, p: &str, directory: bool) -> Result<String, UnknownReason> {
        let indexed_one = |set: BTreeSet<String>| -> Result<String, UnknownReason> {
            match set.len() {
                1 => {
                    let f = set.into_iter().next().expect("one candidate");
                    if self.indexed.contains(&f) {
                        Ok(f)
                    } else {
                        Err(UnknownReason::NoFile)
                    }
                }
                _ => Err(UnknownReason::RouteAmbiguous),
            }
        };
        if self.inv.unread_near(p) {
            return Err(UnknownReason::InventoryIncomplete);
        }
        let files = self.file_candidates(p);
        let index = self.index_candidates(p);
        let manifest = self.inv.packages.contains_key(p);
        if directory && !files.is_empty() {
            // Classic reads `foo.ts` for `./foo/.`.
            let both = manifest || !index.is_empty();
            return Err(if both {
                UnknownReason::RouteAmbiguous
            } else {
                UnknownReason::NoFile
            });
        }
        if files.len() + index.len() > 0 && self.unindexed_competitor(p, &files, &index) {
            return Err(UnknownReason::RouteAmbiguous);
        }
        if !files.is_empty() {
            let family = files.iter().next().is_some_and(|f| ts_family(f));
            let other = |i: &String| ts_family(i) != family || self.added_late(p, &files);
            if files.len() == 1 && (manifest || index.iter().any(other)) {
                return Err(UnknownReason::RouteAmbiguous);
            }
            return indexed_one(files);
        }
        if manifest {
            return Err(UnknownReason::DirectoryPackage);
        }
        if !index.is_empty() {
            return indexed_one(index);
        }
        Err(if self.declaration_exists(p) {
            UnknownReason::DeclarationOnly
        } else {
            UnknownReason::NoFile
        })
    }

    /// Rule F for a relative specifier.
    pub(super) fn relative(&self, importer: &str, spec: &str) -> JsModuleRoute {
        use super::super::paths_syntax::{dir, norm};
        let Some(p) = norm(dir(importer), spec) else {
            return JsModuleRoute::Unknown {
                reason: UnknownReason::OutsideRoot,
            };
        };
        match self.path(&p, directory_only(spec)) {
            Ok(file) => JsModuleRoute::File {
                file,
                proof: RouteProof::Relative,
            },
            Err(reason) => JsModuleRoute::Unknown { reason },
        }
    }

    /// Whether anything a module step could reach exists at `p`: the alias claim test. True
    /// for any candidate of rule F, a declaration, a file Node loads, a directory with a
    /// `package.json`, and a path below a directory the indexing walk did not enter
    /// (`node_modules` apart, which holds no source of the repository).
    pub(super) fn exists(&self, p: &str) -> bool {
        use super::super::paths_syntax::dir;
        if self.present(p)
            || !self.file_candidates(p).is_empty()
            || !self.index_candidates(p).is_empty()
            || self.declaration_exists(p)
            || self.inv.packages.contains_key(p)
            || self.inv.unread_near(p)
            || [p.to_owned(), join(p, "index")]
                .iter()
                .any(|s| NODE_EXTS.iter().any(|e| self.present(&format!("{s}{e}"))))
        {
            return true;
        }
        let mut d = dir(p);
        while !d.is_empty() {
            let name = d.rsplit('/').next().unwrap_or(d);
            if name != "node_modules" && self.entries.get(d) == Some(&2) {
                return !p.split('/').any(|s| s == "node_modules");
            }
            d = dir(d);
        }
        false
    }
}
