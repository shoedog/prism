//! Certificate A (js-modules slice 1a, #352): the one source file a tsconfig `paths` alias
//! names, proved for every configuration above the importer and every module mode.
//!
//! - C1/C2: every `tsconfig*.json` and `jsconfig*.json` in the importer's directory and above
//!   it takes part, whether or not it includes the importer; one that is not fully read refuses.
//! - C3/C4: each participant claims the single source its key's one target names
//!   (`alias/candidate.rs`), is silent, or is undecided.
//! - C5: all claims agree, and a config in the nearest directory that has one claims.
//! - C6: no package entry, installed package, own output (`alias/package.rs`), Classic file or
//!   ambient module offers another file.
//! - C7: no bundler or test-runner table above the importer maps the name elsewhere
//!   (`bundler/alias.rs`).
//! - C8, the export behind the file, is `CallGraph::certify_path_modules`.
//!
//! The reasons are a closed list (`UnknownReason::Alias*`, `NoFile`, `Ambient*`, `BrowserMap`).
//! What is not read refuses, except a bundler table filled in code. What prism answers although a program may name something else is counted
//! per row ([`AliasLimits`]).
pub(super) mod candidate;
pub(super) mod package;

use super::bundler::alias::Ask;
use super::configs::{best_key, tied, Effective, PackageParent, Participants, Target as Written};
use super::manifest::join;
use super::{browser_map, browser_swaps, external, JsModuleRouter, RouteProof, UnknownReason};
use crate::resolution::js_ts::paths_syntax::{dir, exclude_matches, pattern_matches};
use candidate::Target;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// Known limits an admitted alias row touches, each counted in `js_module_routes`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AliasLimits {
    /// The file lies in a project a config above the importer references: TypeScript binds
    /// its built declaration (`alias_reference_output`, with the terminals' share).
    pub reference_output: bool,
    /// A bundler configuration elsewhere maps the name to another file.
    pub bundler_elsewhere: bool,
    /// A declared `@types/*` package above the importer is not installed, and a config takes
    /// automatic types in: it might declare the name.
    pub types_uninstalled: bool,
    /// A bundler configuration above the importer fills its table in code, and none of its
    /// literal entries matches (`bundler_computed_alias`).
    pub bundler_computed: bool,
}

type Certified = Result<(String, AliasLimits), UnknownReason>;
/// `typeRoots` and `types`, each with the directory of the config that sets them.
type TypeInputs = (Option<(String, Vec<String>)>, Option<(String, Vec<String>)>);
/// The projects a config references, by path, with the memo of the files they include.
type Projects = Rc<Vec<(String, Rc<Effective>)>>;

/// Answers shared by the importers of one directory or by one target path.
#[derive(Default)]
pub(super) struct Memo {
    answers: RefCell<BTreeMap<(String, String), Certified>>,
    targets: RefCell<BTreeMap<(String, bool), Result<Option<String>, UnknownReason>>>,
    types: RefCell<BTreeMap<TypeInputs, bool>>,
    projects: RefCell<BTreeMap<String, Projects>>,
    included: RefCell<BTreeMap<(String, String), bool>>,
    uninstalled: RefCell<BTreeMap<String, bool>>,
}

/// What one participant says of the specifier (C3, C4).
#[derive(Debug, PartialEq, Eq)]
enum Says {
    Claims { file: String, by_paths: bool },
    Silent,
    Undecided(UnknownReason),
}

impl JsModuleRouter<'_> {
    fn occupancy(&self) -> impl Fn(&str) -> Option<u8> + '_ {
        |p| self.snapshot.occupancy(p)
    }

    /// The certified file of `spec` imported by `importer`, or the reason there is none.
    pub(super) fn alias(&self, importer: &str, spec: &str) -> Certified {
        let key = (dir(importer).to_owned(), spec.to_owned());
        if let Some(answer) = self.alias_memo.answers.borrow().get(&key) {
            return answer.clone();
        }
        let answer = self.certify(importer, spec);
        self.alias_memo
            .answers
            .borrow_mut()
            .insert(key, answer.clone());
        answer
    }

    fn certify(&self, importer: &str, spec: &str) -> Certified {
        let participants = self.configs.participants(importer);
        let file = self.agreement(&participants, spec)?;
        let limits = self.unrivalled(importer, spec, &file, &participants, RouteProof::Alias)?;
        Ok((file, limits))
    }

    /// C6 and C7: no other route a tool takes for `spec` names another file than `file`. The
    /// package entry (`entry.rs`) asks the same.
    pub(super) fn unrivalled(
        &self,
        importer: &str,
        spec: &str,
        file: &str,
        participants: &Participants,
        proof: RouteProof,
    ) -> Result<AliasLimits, UnknownReason> {
        let occupancy = self.occupancy();
        if browser_swaps(self.snapshot, file)
            || browser_map(self.snapshot, importer, |_, key| key == spec)
        {
            return Err(UnknownReason::BrowserMap);
        }
        if self
            .ambient_anywhere
            .iter()
            .any(|n| match n.split_once('*') {
                None => n == spec,
                Some((pre, post)) => {
                    spec.len() >= pre.len() + post.len()
                        && spec.starts_with(pre)
                        && spec.ends_with(post)
                }
            })
        {
            return Err(UnknownReason::AmbientClaim);
        }
        let covered = participants
            .iter()
            .all(|(_, e)| self.types_covered(&e.type_roots, &e.types));
        if !self.snapshot.external_first_pass_absent() || !covered {
            return Err(UnknownReason::AmbientUnread);
        }
        // The answer itself, and its declaration twin, are no competitors of theirs.
        let twin = file
            .rsplit_once('.')
            .map(|(stem, _)| format!("{stem}.d.ts"));
        let other = |p: &str| p != file && Some(p) != twin.as_deref() && occupancy(p).is_some();
        if external::classic_candidate(importer, spec, &other) {
            return Err(UnknownReason::AliasClassicCandidate);
        }
        let inv = &self.snapshot.module_inventory;
        let link = |p: &str| self.snapshot.link_at(p);
        let question = package::Question {
            importer,
            spec,
            answer: file,
            participants,
        };
        if let Some(reason) = package::conflict(inv, &question, &occupancy, &link) {
            return Err(reason);
        }
        let ask = Ask {
            spec,
            answer: file,
            proof,
            occupancy: &occupancy,
            link: &link,
        };
        self.bundlers.certify(importer, &ask)?;
        Ok(AliasLimits {
            reference_output: self.referenced(participants, file),
            bundler_elsewhere: self.bundlers.elsewhere(Some(importer), &ask),
            types_uninstalled: participants.iter().any(|(_, e)| e.types.is_none())
                && self.types_uninstalled(dir(importer)),
            bundler_computed: self.bundlers.computed(importer, &ask),
        })
    }

    /// C5 over what every participant says.
    fn agreement(&self, participants: &Participants, spec: &str) -> Result<String, UnknownReason> {
        let mut claims: Vec<(&str, String, bool)> = Vec::new();
        for (path, e) in participants.iter() {
            match self.says(path, e, spec) {
                Says::Undecided(reason) => return Err(reason),
                Says::Silent => {}
                Says::Claims { file, by_paths } => claims.push((dir(path), file, by_paths)),
            }
        }
        let Some((claiming, file, _)) = claims.first() else {
            return Err(UnknownReason::NoFile);
        };
        if claims.iter().any(|(_, f, _)| f != file) {
            Err(UnknownReason::AliasConfigsDisagree)
        } else if participants
            .first()
            .is_none_or(|(p, _)| dir(p) != *claiming)
        {
            Err(UnknownReason::AliasNearestSilent)
        } else if claims.iter().any(|(.., by_paths)| !by_paths) {
            Err(UnknownReason::AliasBaseUrl)
        } else {
            Ok(file.clone())
        }
    }

    fn says(&self, path: &str, e: &Effective, spec: &str) -> Says {
        // A config whose name the snapshot does not capture has no topology entry.
        if e.config_dir_substitution || !self.configs.captured(path) {
            return Says::Undecided(UnknownReason::AliasConfigUnread);
        }
        if let Err(reason) = self.config_authority(e) {
            return Says::Undecided(reason);
        }
        if e.suffixes.is_some() || e.root_dirs.is_some() || e.custom_conditions {
            return Says::Undecided(UnknownReason::AliasConfigOption);
        }
        let answer = |target: Option<Target>, by_paths| {
            // A target outside the checkout is not visible here.
            let Some(target) = target else {
                return Says::Undecided(UnknownReason::AliasCandidateUncertifiable);
            };
            match self.candidate(&target) {
                Ok(Some(file)) => Says::Claims { file, by_paths },
                Ok(None) => Says::Silent,
                Err(reason) => Says::Undecided(reason),
            }
        };
        if let Some((origin, keys)) = &e.paths {
            if let Some((key, capture, targets)) = best_key(keys, spec) {
                let dots = capture.split('/').any(|s| s == "." || s == "..");
                if tied(keys, key, spec) || dots || (key.contains('*') && capture.is_empty()) {
                    return Says::Undecided(UnknownReason::AliasKeyTie);
                }
                let [target] = targets else {
                    return Says::Undecided(UnknownReason::AliasTargetList);
                };
                // A matched key decides: TypeScript does not go on to `baseUrl`.
                let target = match target {
                    Written::Relative(t) => {
                        let base = e.base_url.as_deref().unwrap_or(origin);
                        Target::new(base, &t.replacen('*', capture, 1))
                    }
                    Written::Rooted(_) | Written::Outside => None,
                };
                return answer(target, true);
            }
        }
        match &e.base_url {
            Some(base) => answer(Target::new(base, spec), false),
            None => Says::Silent,
        }
    }

    pub(super) fn config_authority(&self, e: &Effective) -> Result<(), UnknownReason> {
        if e.unreadable || e.unproven {
            return Err(UnknownReason::AliasConfigUnread);
        }
        if e.external_parent {
            return Err(UnknownReason::AliasConfigExternalParent);
        }
        if e.package_parents.iter().any(|p| self.shadowed(p)) {
            return Err(UnknownReason::AliasConfigUnread);
        }
        Ok(())
    }

    /// Whether the first `node_modules` that holds the package of an `extends` entry holds
    /// something else than the workspace link the entry was read through.
    fn shadowed(&self, parent: &PackageParent) -> bool {
        let up = std::iter::successors(Some(dir(&parent.config)), |d| {
            (!d.is_empty()).then(|| dir(d))
        });
        up.map(|d| join(d, &format!("node_modules/{}", parent.name)))
            .find(|at| self.snapshot.occupancy(at).is_some())
            .is_some_and(|at| self.snapshot.link_at(&at).as_deref() != Some(&parent.dir))
    }

    fn candidate(&self, target: &Target) -> Result<Option<String>, UnknownReason> {
        let key = (target.path.clone(), target.directory);
        if let Some(known) = self.alias_memo.targets.borrow().get(&key) {
            return known.clone();
        }
        let found = candidate::certify(target, &self.occupancy(), self.indexed);
        self.alias_memo
            .targets
            .borrow_mut()
            .insert(key, found.clone());
        found
    }

    /// Whether every type input a program under these options can load was scanned: the
    /// `typeRoots`, the listed `types` and the triple-slash references of the repository.
    fn types_covered(
        &self,
        type_roots: &Option<(String, Vec<String>)>,
        types: &Option<(String, Vec<String>)>,
    ) -> bool {
        let key = (type_roots.clone(), types.clone());
        if let Some(known) = self.alias_memo.types.borrow().get(&key) {
            return *known;
        }
        let snapshot = self.snapshot;
        let roots: Option<Option<Vec<String>>> = type_roots.as_ref().map(|(origin, roots)| {
            let roots = roots.iter().map(|r| snapshot.covered_root(origin, r));
            roots.collect()
        });
        let covered =
            roots != Some(None) && {
                let roots = roots.flatten();
                let roots = roots.as_deref();
                roots.unwrap_or_default().iter().all(|root| {
                    snapshot.input_references_covered(root, roots, &mut BTreeSet::new())
                }) && types.iter().all(|(origin, names)| {
                    names
                        .iter()
                        .all(|n| snapshot.covered_type(origin, n, roots))
                }) && snapshot.references.iter().all(|(file, references)| {
                    references.iter().all(|(kind, name)| {
                        snapshot.reference_covered(dir(file), kind, name, roots)
                    })
                })
            };
        self.alias_memo.types.borrow_mut().insert(key, covered);
        covered
    }

    /// Known limit 1: whether `file` is an input of a project a participant references.
    fn referenced(&self, participants: &Participants, file: &str) -> bool {
        participants.iter().any(|(path, e)| {
            self.projects(path, e)
                .iter()
                .any(|(project, e)| self.includes(project, e, file))
        })
    }

    /// The same for the callable behind an admitted row.
    pub(super) fn terminal_referenced(&self, importer: &str, terminal: &str) -> bool {
        self.referenced(&self.configs.participants(importer), terminal)
    }

    /// Every project reachable through `references` from the config at `path`.
    fn projects(&self, path: &str, e: &Rc<Effective>) -> Projects {
        if let Some(known) = self.alias_memo.projects.borrow().get(path) {
            return known.clone();
        }
        let (mut out, mut seen, mut pending) = (
            Vec::new(),
            BTreeSet::from([path.to_owned()]),
            vec![e.clone()],
        );
        while let Some(e) = pending.pop() {
            for reference in &e.references {
                let named = [reference.clone(), join(reference, "tsconfig.json")];
                let project = named
                    .into_iter()
                    .find_map(|p| Some((self.configs.project(&p)?, p)));
                let Some((project, p)) = project else {
                    continue;
                };
                if seen.insert(p.clone()) {
                    pending.push(project.clone());
                    out.push((p, project));
                }
            }
        }
        let out = Rc::new(out);
        let known = &self.alias_memo.projects;
        known.borrow_mut().insert(path.to_owned(), out.clone());
        out
    }

    /// Whether a project's `files`, `include` and `exclude` hold `file`; a pattern outside the
    /// supported subset counts as a match (this feeds a counter, never a verdict).
    fn includes(&self, project: &str, e: &Effective, file: &str) -> bool {
        let key = (project.to_owned(), file.to_owned());
        if let Some(known) = self.alias_memo.included.borrow().get(&key) {
            return *known;
        }
        let whole = vec![join(dir(project), "**/*")];
        let include = match (&e.include, &e.files) {
            (Some(include), _) => include.as_slice(),
            (None, Some(_)) => &[],
            (None, None) => &whole,
        };
        let listed = e.files.iter().flatten().any(|f| f == file);
        let excluded = |p: &String| exclude_matches(p, file).unwrap_or(false);
        let hit = listed
            || include
                .iter()
                .any(|p| pattern_matches(p, file).unwrap_or(true))
                && !e.exclude.iter().flatten().any(excluded);
        self.alias_memo.included.borrow_mut().insert(key, hit);
        hit
    }

    /// Known limit 4: whether a `package.json` in `from` or above it declares an `@types/*`
    /// package that is not installed.
    fn types_uninstalled(&self, from: &str) -> bool {
        if let Some(known) = self.alias_memo.uninstalled.borrow().get(from) {
            return *known;
        }
        let up = || std::iter::successors(Some(from), |d| (!d.is_empty()).then(|| dir(d)));
        let maps = ["dependencies", "devDependencies", "optionalDependencies"];
        let missing = |name: &String| {
            name.starts_with("@types/")
                && !up().any(|d| {
                    let at = join(d, &format!("node_modules/{name}"));
                    self.snapshot.occupancy(&at).is_some()
                })
        };
        let found = up()
            .filter_map(|d| self.snapshot.module_inventory.pkg(d))
            .flat_map(|pkg| maps.iter().filter_map(|m| pkg.get(*m)?.as_object()))
            .any(|map| map.keys().any(missing));
        let known = &self.alias_memo.uninstalled;
        known.borrow_mut().insert(from.to_owned(), found);
        found
    }
}
