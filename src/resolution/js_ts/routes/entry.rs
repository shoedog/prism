//! Certificate E (#352), its first form: the source file that an exact `exports` key of a
//! workspace package names, once certificate P (`identity.rs`) has proved which directory the
//! package name leads to. The specifier is `NAME/SUB` with a `SUB`.
//!
//! - E1, the key. `exports` is an object whose keys all begin with `.`, its value at the exact
//!   key `./SUB` is one string `./PATH` without `*`, and there is no `publishConfig.directory`
//!   (pnpm links that directory in place of the package's).
//! - E2, the file. `PATH` is an indexed `.ts` or `.tsx` file, no declaration, as written:
//!   nothing is completed or guessed.
//! - E3, the plain route. `SUB` below the package directory, which tools without `exports`
//!   read, names nothing or the same file (`candidate::plain_route`).
//! - E4, no other route names another file (C6 and C7, `JsModuleRouter::unrivalled`: another
//!   entry field, a `typesVersions` redirect, an installed copy, an ambient module, TypeScript's
//!   Classic walk, a `browser` map). A matching table entry elsewhere must be readable and agree.
//! - E5, config authority. The governing chains must be proved, and no captured project's
//!   `paths` may lead to another file.
//!
//! E is asked only for a specifier that no TypeScript config claims and that no bundler or
//! test-runner table above the importer names or may name: those keep the answer they have,
//! also where it is the same file.
//!
//! Not read, `entry_uncertified`: the bare name; a package without `exports`; conditions, an
//! array, `null`, a `*` or folder key; a repository without a TypeScript config, whose cache key
//! does not hold the paths asked here.
use super::alias::candidate;
use super::alias::package::split;
use super::bundler::alias::Ask;
use super::manifest::join;
use super::{browser_map, identity, rule_f};
use super::{AliasLimits, JsModuleRouter, LinkProof, Manager, PackageReason, RouteProof};
use serde_json::Value;

/// A path that stays below the package directory in every tool.
fn plain(path: &str) -> bool {
    !path.contains(['*', '%', '?', '#', '\\'])
        && path
            .split('/')
            .all(|s| !matches!(s, "" | "." | ".." | "node_modules"))
}

/// E1: the path, below the package directory, that the exact key for `sub` names.
fn value<'v>(pkg: &'v Value, sub: &str) -> Option<&'v str> {
    if !plain(sub) || pkg.pointer("/publishConfig/directory").is_some() {
        return None;
    }
    let map = pkg.get("exports")?.as_object()?;
    if !map.keys().all(|k| k.starts_with('.')) {
        return None;
    }
    let path = map.get(&format!("./{sub}"))?.as_str()?.strip_prefix("./")?;
    plain(path).then_some(path)
}

/// What certificate E says: the file and the limits of its proof, or why there is none.
type Entry = Result<(String, AliasLimits), PackageReason>;

impl JsModuleRouter<'_> {
    /// Every captured table can participate in a relative hop behind a package entry.
    pub(in super::super) fn package_hop_rival(&self, spec: &str, answer: &str) -> bool {
        self.bundlers.elsewhere(
            None,
            &Ask {
                spec,
                answer,
                proof: RouteProof::PackageSource,
                occupancy: &|p| self.snapshot.occupancy(p),
                link: &|p| self.snapshot.link_at(p),
            },
        )
    }

    /// Certificates P and E for `spec`; `None` when P does not hold.
    pub(super) fn package(
        &self,
        importer: &str,
        spec: &str,
        named: Option<(&str, Result<Option<&str>, ()>)>,
    ) -> Option<((LinkProof, Manager), Entry)> {
        let inv = &self.snapshot.module_inventory;
        let (name, Ok(Some(dir))) = named? else {
            return None;
        };
        let link = identity::certificate_p(inv, importer, name, dir).ok();
        let link = link.filter(|_| inv.complete)?;
        Some((link, self.entry(importer, spec, dir)))
    }

    /// The file that `spec`, a specifier of the package at `dir`, names for `importer`.
    fn entry(&self, importer: &str, spec: &str, dir: &str) -> Entry {
        let (name, sub) = split(spec);
        let inv = &self.snapshot.module_inventory;
        let read = inv.pkg(dir).and_then(|pkg| value(pkg, sub));
        let Some(path) = read.filter(|_| !self.snapshot.configs.is_empty()) else {
            return Err(PackageReason::EntryUncertified);
        };
        let file = join(dir, path);
        let occupancy = |p: &str| self.snapshot.occupancy(p);
        let source =
            (file.ends_with(".ts") || file.ends_with(".tsx")) && !rule_f::declaration(&file);
        if !source || !self.indexed.contains(&file) || occupancy(&file) != Some(0) {
            return Err(PackageReason::EntryNoSource);
        }
        if !candidate::plain_route(&join(dir, sub), &file, &occupancy) {
            return Err(PackageReason::EntryAmbiguous);
        }
        let governing = self.configs.governing(importer);
        let absolute = self.configs.absolute_members(importer);
        if governing.iter().chain(absolute).any(|e| {
            e.suffixes == Some(true)
                || e.root_dirs == Some(true)
                || self.config_authority(e).is_err()
        }) {
            return Err(PackageReason::EntryConfigOption);
        }
        let paths_rival = self.configs.paths_rival(spec, &file, &occupancy, |e| {
            self.config_authority(e).is_ok()
        });
        let resolver = rule_f::RuleF {
            indexed: self.indexed,
            entries: &self.snapshot.entries,
            inv,
        };
        if paths_rival
            || absolute
                .iter()
                .any(|e| e.claims(spec, &|p| resolver.exists(p)))
            || browser_map(self.snapshot, importer, |_, key| key == name)
        {
            return Err(PackageReason::EntryConflict);
        }
        let configs = self.configs.participants(importer);
        match self.unrivalled(importer, spec, &file, &configs, RouteProof::PackageSource) {
            Ok(limits) if !limits.bundler_elsewhere => Ok((file, limits)),
            _ => Err(PackageReason::EntryConflict),
        }
    }
}
