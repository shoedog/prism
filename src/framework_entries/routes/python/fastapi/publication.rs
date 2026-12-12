//! 3c-lite publication projection of the FastAPI replay.
use self::scope::SourceScope;
use super::{snapshots, FastApiFact};
use crate::framework_entries::routes::{
    receivers::{index_fastapi, PythonBindings},
    Callback, Declaration, Diagnostic, Exposure, ExposureStatus, FailedRoot, HostConstraint,
    HostKind, IncompleteApplication, IncompleteApplicationCause, MethodSet, Mount, MountChild,
    MountPrefix, Protocol, Reason, Receiver, RouterId, Site,
};
use crate::languages::Language;
use crate::repo_loader::{LoadedRepo, SkipReason};
use std::collections::{BTreeMap, BTreeSet};

pub(in crate::framework_entries::routes) mod evidence;
mod listing;
mod scope;
pub(in crate::framework_entries::routes) use listing::{
    list_fastapi, list_fastapi_indexed, FastApiListing,
};

/// The production replay copy budget per scheduled entry.
pub(in crate::framework_entries::routes) const COPY_LIMIT: usize = 65_536;

/// One staged origin: a decorator or registration call span.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::framework_entries::routes) struct Origin {
    pub repo: String,
    pub file: String,
    pub start_byte: usize,
    pub end_byte: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::framework_entries::routes) enum Disposition {
    Public,
    DiagnosticOnly,
    Inactive,
}

/// The four application-wide candidate triggers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::framework_entries::routes) enum Trigger {
    UnresolvedMount,
    RouteObject,
    RouteClass,
    RouteListWrite,
}

impl Trigger {
    /// The bit of an exclusive-mask key (`Counts::exclusive`).
    pub(in crate::framework_entries::routes) fn bit(self) -> u8 {
        match self {
            Self::UnresolvedMount => 1,
            Self::RouteObject => 2,
            Self::RouteClass => 4,
            Self::RouteListWrite => 8,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::framework_entries::routes) struct TriggerEvidence {
    pub kind: Trigger,
    pub site: Site,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::framework_entries::routes) struct CopyStep {
    pub site: Site,
    pub child_ordinal: usize,
    pub prefix: MountPrefix,
}

/// One exposure of an origin: a direct slot (empty chain) or a copy (origin outward).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::framework_entries::routes) struct PathEvidence {
    pub owner: RouterId,
    pub exposure: Exposure,
    pub chain: Vec<CopyStep>,
    pub withheld_reason: Option<Reason>,
    pub failed_root: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::framework_entries::routes) struct OriginRecord {
    pub origin: Origin,
    pub site: Site,
    pub family: &'static str,
    pub protocol: Protocol,
    pub disposition: Disposition,
    pub receiver: Receiver,
    pub attributed: Option<RouterId>,
    pub declaration: Option<Declaration>,
    pub default_methods: Option<MethodSet>,
    pub callbacks: Vec<Callback>,
    /// The ordinary (non-trigger) candidate reason: an unproved receiver's refusal.
    pub ordinary_reason: Option<Reason>,
    pub triggers: BTreeMap<RouterId, Vec<TriggerEvidence>>,
    pub candidate: bool,
    pub reason: Option<Reason>,
    pub retained: Vec<PathEvidence>,
    pub withheld: Vec<PathEvidence>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::framework_entries::routes) enum Provenance {
    /// A certified native allocation (an empty application included).
    Certified,
    /// A refusal traced to native constructor provenance.
    ConstructorTraced,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::framework_entries::routes) struct ActivationWitness {
    pub site: Site,
    pub identity: Option<RouterId>,
    pub kind: Provenance,
}

/// A withheld tail: a work, copy or traversal budget ran out at `site`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::framework_entries::routes) struct Cutoff {
    pub entry: String,
    pub site: Site,
    pub owner: Option<RouterId>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(in crate::framework_entries::routes) struct Counts {
    pub public: usize,
    pub diagnostic_only: usize,
    pub inactive: usize,
    /// Public origins by receiver grade.
    pub proven: usize,
    pub unproven: usize,
    /// The distinct candidate union (ordinary and trigger).
    pub candidates: usize,
    /// Candidate origins per trigger (inclusive: an origin counts under each of its triggers).
    pub by_trigger: BTreeMap<Trigger, usize>,
    /// Candidate origins per exact trigger-bit mask; key 0 is ordinary-only.
    pub exclusive: BTreeMap<u8, usize>,
    /// Distinct origins with at least one retained rooted `full` exposure.
    pub rooted_full: usize,
    pub retained_exposures: usize,
    pub withheld_exposures: usize,
}

#[derive(Clone, Debug, Default)]
pub(in crate::framework_entries::routes) struct Publication {
    pub activation: Vec<ActivationWitness>,
    applications: BTreeSet<RouterId>,
    pub origins: BTreeMap<Origin, OriginRecord>,
    pub application_triggers: BTreeMap<RouterId, Vec<TriggerEvidence>>,
    pub mounts: Vec<Mount>,
    pub diagnostics: Vec<Diagnostic>,
    pub failed_roots: Vec<FailedRoot>,
    pub incomplete_applications: Vec<IncompleteApplication>,
    pub cutoffs: Vec<Cutoff>,
    pub counts: Counts,
}

/// Project the loaded repository with the production budgets and Python inventory.
pub(in crate::framework_entries::routes) fn project_loaded(
    repo: &str,
    loaded: &LoadedRepo,
) -> Publication {
    let bindings = index_fastapi(&loaded.files, parse_failed_python(loaded), None);
    project(repo, &bindings, COPY_LIMIT)
}

pub(in crate::framework_entries::routes) fn parse_failed_python(
    loaded: &LoadedRepo,
) -> impl Iterator<Item = &str> {
    loaded.skipped.iter().filter_map(|skip| {
        (skip.reason == SkipReason::ParseFailed
            && Language::from_path(&skip.path) == Some(Language::Python))
        .then_some(skip.path.as_str())
    })
}

/// The fixture seam: one bound index and an explicit copy limit.
pub(in crate::framework_entries::routes) fn project<'a>(
    repo: &str,
    bindings: &'a PythonBindings<'a>,
    copy_limit: usize,
) -> Publication {
    let mut entries = Entries::default();
    let staged =
        snapshots::collect_for_publication(bindings, copy_limit, |entry, replay, evidence| {
            entries.observe(entry, replay, evidence);
        });
    entries.finish(repo, bindings, staged)
}

#[derive(Default)]
struct Entries {
    activation: BTreeMap<(Site, Option<RouterId>), Provenance>,
    applications: BTreeSet<RouterId>,
    triggers: BTreeMap<RouterId, BTreeSet<TriggerEvidence>>,
    source_scope: SourceScope,
    unsupported: BTreeSet<Site>,
    unvalidated: BTreeSet<RouterId>,
    paths: BTreeMap<Site, Vec<PathEvidence>>,
    diagnostics: BTreeSet<Diagnostic>,
    failed_roots: BTreeSet<FailedRoot>,
    incomplete_applications: BTreeSet<IncompleteApplication>,
    cutoffs: Vec<Cutoff>,
}

impl Entries {
    fn observe(
        &mut self,
        entry: &str,
        replay: &snapshots::Snapshots,
        evidence: &evidence::ReplayEvidence,
    ) {
        for witness in &evidence.activation {
            let key = (witness.site.clone(), witness.identity.clone());
            self.activation
                .entry(key)
                .and_modify(|kind| *kind = (*kind).min(witness.kind))
                .or_insert(witness.kind);
        }
        self.applications
            .extend(evidence.applications.iter().cloned());
        let handoffs = evidence
            .handoffs
            .iter()
            .map(|(root, sites)| (root, sites, IncompleteApplicationCause::EscapedApplication));
        let lifespans = evidence
            .application_lifespans()
            .map(|(root, sites)| (root, sites, IncompleteApplicationCause::UncertifiedLifespan));
        self.incomplete_applications
            .extend(handoffs.chain(lifespans).flat_map(|(root, sites, cause)| {
                sites.iter().map(move |site| IncompleteApplication {
                    root: root.clone(),
                    site: site.clone(),
                    cause,
                })
            }));
        self.unsupported
            .extend(evidence.unsupported.iter().cloned());
        self.unvalidated
            .extend(evidence.unvalidated.iter().cloned());
        self.diagnostics
            .extend(evidence.diagnostics.iter().cloned());
        self.source_scope.observe(evidence);
        for (app, triggers) in &evidence.triggers {
            self.triggers
                .entry(app.clone())
                .or_default()
                .extend(triggers.iter().cloned());
        }
        if let Some((site, owner)) = &evidence.cutoff {
            self.cutoffs.push(Cutoff {
                entry: entry.into(),
                site: site.clone(),
                owner: owner.clone(),
            });
            self.diagnostics.insert(Diagnostic {
                site: site.clone(),
                reason: Reason::ExpansionTruncated,
            });
        }
        for (site, root) in &replay.rejections {
            self.diagnostics.insert(Diagnostic {
                site: site.clone(),
                reason: Reason::UnsupportedRegistration,
            });
            if let Some(root) = root {
                self.failed_roots.insert(FailedRoot {
                    root: root.clone(),
                    site: site.clone(),
                    reason: Reason::UnsupportedRegistration,
                });
            }
        }
        let prefixes: BTreeMap<_, _> = replay
            .mounts
            .iter()
            .map(|mount| (&mount.site, &mount.prefix))
            .collect();
        for (owner, sequence) in &replay.sequences {
            let rooted = evidence.applications.contains(owner);
            let failed = rooted
                && replay
                    .rejections
                    .iter()
                    .any(|(_, root)| root.as_ref() == Some(owner));
            for slot in &sequence.slots {
                let fact = &replay.facts[slot.origin];
                let mut chain = Vec::new();
                let mut link = slot.copy_link;
                while let Some(index) = link {
                    let copy = &sequence.copy_links[index];
                    chain.push(CopyStep {
                        site: copy.site.clone(),
                        child_ordinal: copy.ordinal,
                        prefix: prefixes[&copy.site].clone(),
                    });
                    link = copy.child_link;
                }
                chain.reverse();
                let status = if rooted {
                    ExposureStatus::Full {
                        value: slot.path.clone(),
                    }
                } else {
                    ExposureStatus::Suffix {
                        value: slot.path.clone(),
                        reason: Reason::NoKnownMount,
                    }
                };
                self.paths
                    .entry(fact.site.clone())
                    .or_default()
                    .push(PathEvidence {
                        owner: owner.clone(),
                        exposure: exposure(fact, rooted.then_some(owner), status),
                        chain,
                        withheld_reason: None,
                        failed_root: failed,
                    });
            }
        }
        for mount in &replay.mounts {
            self.diagnostics
                .extend(mount.reasons.iter().map(|&(_, reason)| Diagnostic {
                    site: mount.site.clone(),
                    reason,
                }));
        }
    }

    fn finish<'a>(
        mut self,
        repo: &str,
        bindings: &'a PythonBindings<'a>,
        staged: snapshots::Snapshots,
    ) -> Publication {
        let activation: Vec<_> = self
            .activation
            .into_iter()
            .map(|((site, identity), kind)| ActivationWitness {
                site,
                identity,
                kind,
            })
            .collect();
        let active = !activation.is_empty();
        let affected_sources = self.source_scope.affected_sources(&mut self.triggers);
        let application_triggers: BTreeMap<_, _> = self
            .triggers
            .into_iter()
            .map(|(app, evidence)| (app, evidence.into_iter().collect::<Vec<_>>()))
            .collect();
        self.diagnostics.extend(
            application_triggers
                .values()
                .flatten()
                .filter(|trigger| trigger.kind != Trigger::UnresolvedMount)
                .map(|trigger| Diagnostic {
                    site: trigger.site.clone(),
                    reason: Reason::UnsupportedRegistration,
                }),
        );
        let mut origins = BTreeMap::new();
        let mut counts = Counts::default();
        for fact in &staged.facts {
            let origin = Origin {
                repo: repo.into(),
                file: fact.site.file.clone(),
                start_byte: fact.site.start_byte,
                end_byte: fact.site.end_byte,
            };
            let receiver_owner = match &fact.receiver {
                Receiver::Router { identity, .. } => Some(identity),
                Receiver::Unproven { .. } => fact.attributed.as_ref(),
            };
            let ordinary_reason = match &fact.receiver {
                Receiver::Unproven { reason } => Some(*reason),
                _ => None,
            };
            let disposition = if !active {
                Disposition::Inactive
            } else if fact.family == "legacy" {
                Disposition::DiagnosticOnly
            } else {
                Disposition::Public
            };
            let mut record = OriginRecord {
                origin: origin.clone(),
                site: fact.site.clone(),
                family: fact.family,
                protocol: fact.protocol,
                disposition,
                receiver: fact.receiver.clone(),
                attributed: fact.attributed.clone(),
                declaration: fact.path.clone().map(|path| Declaration {
                    methods: fact.methods.clone(),
                    path,
                }),
                default_methods: fact.default_methods.clone(),
                callbacks: fact.callback.iter().cloned().collect(),
                ordinary_reason,
                triggers: BTreeMap::new(),
                candidate: false,
                reason: None,
                retained: Vec::new(),
                withheld: Vec::new(),
            };
            let unsupported = self.unsupported.contains(&fact.site)
                || receiver_owner.is_some_and(|owner| self.unvalidated.contains(owner));
            if disposition == Disposition::DiagnosticOnly
                || (disposition == Disposition::Public && unsupported)
            {
                self.diagnostics.insert(Diagnostic {
                    site: fact.site.clone(),
                    reason: Reason::UnsupportedRegistration,
                });
            }
            if disposition == Disposition::Public {
                let mut paths = self.paths.remove(&fact.site).unwrap_or_default();
                if ordinary_reason.is_some() {
                    paths.clear();
                }
                paths.sort_by(|a, b| {
                    (&a.owner, &a.exposure.status, &a.chain)
                        .cmp(&(&b.owner, &b.exposure.status, &b.chain))
                        .then_with(|| b.failed_root.cmp(&a.failed_root))
                });
                paths.dedup_by(|a, b| {
                    (&a.owner, &a.exposure.status, &a.chain)
                        == (&b.owner, &b.exposure.status, &b.chain)
                });
                let source_roots = receiver_owner
                    .filter(|owner| owner.file == fact.site.file)
                    .filter(|_| {
                        !fact
                            .reasons
                            .iter()
                            .any(|&(_, reason)| reason == Reason::SetupActivationUnproven)
                    })
                    .and_then(|owner| affected_sources.get(owner))
                    .into_iter()
                    .flatten()
                    .filter(|(_, before)| fact.site.start_byte < *before)
                    .map(|(root, _)| root);
                for app in receiver_owner
                    .into_iter()
                    .chain(paths.iter().filter_map(|path| path.exposure.root.as_ref()))
                    .chain(source_roots)
                {
                    if let Some(evidence) = application_triggers.get(app) {
                        record
                            .triggers
                            .entry(app.clone())
                            .or_insert_with(|| evidence.clone());
                    }
                }
                record.reason = (unsupported || !record.triggers.is_empty())
                    .then_some(Reason::UnsupportedRegistration)
                    .or(ordinary_reason);
                record.candidate = record.reason.is_some();
                for mut path in paths {
                    if record.triggers.contains_key(&path.owner) {
                        path.withheld_reason = Some(Reason::UnsupportedRegistration);
                        record.withheld.push(path);
                    } else {
                        record.retained.push(path);
                    }
                }
            }
            counts.record(&record);
            origins.insert(origin, record);
        }
        if active {
            for refusal in bindings.reported_import_refusals() {
                self.diagnostics.insert(Diagnostic {
                    site: Site {
                        line: bindings.files[refusal.file.as_str()]
                            .line_for_byte(refusal.start_byte),
                        file: refusal.file,
                        start_byte: refusal.start_byte,
                        end_byte: refusal.end_byte,
                    },
                    reason: refusal.reason.into(),
                });
            }
        }
        Publication {
            activation,
            applications: self.applications,
            origins,
            application_triggers,
            counts,
            mounts: if active {
                staged.mounts.into_iter().map(publish_mount).collect()
            } else {
                Vec::new()
            },
            diagnostics: self.diagnostics.into_iter().collect(),
            failed_roots: self.failed_roots.into_iter().collect(),
            incomplete_applications: self.incomplete_applications.into_iter().collect(),
            cutoffs: self.cutoffs,
        }
    }
}

fn exposure(fact: &FastApiFact, owner: Option<&RouterId>, status: ExposureStatus) -> Exposure {
    Exposure {
        root: owner.cloned(),
        status,
        path_tokens: None,
        normalized: None,
        host: HostConstraint {
            host_kind: HostKind::Unconstrained,
            hosts: Vec::new(),
        },
        method_guard: fact
            .methods
            .clone()
            .or_else(|| fact.default_methods.clone())
            .unwrap_or(MethodSet::ANY),
        binding_blocked: Some(MethodSet::ANY),
        version: None,
        strict_slashes: None,
        setup_guard: fact.setup_guard.clone(),
        shadowed: Some(None),
        mount_refusal: None,
    }
}

fn publish_mount(mount: snapshots::Mount) -> Mount {
    Mount {
        parent: mount.parent,
        child: MountChild {
            receiver: match mount.child {
                Receiver::Unproven { .. } => Receiver::Unproven {
                    reason: Reason::MountChildUnproven,
                },
                proven => proven,
            },
            realm: None,
        },
        site: mount.site,
        prefix: mount.prefix,
        guard_pattern: None,
        end_guard: None,
        method_guard: None,
        host: None,
        setup_guard: mount.guard,
        transform: None,
        alternative_ordinal: 0,
        child_ordinal: 0,
    }
}

impl Counts {
    fn record(&mut self, record: &OriginRecord) {
        match record.disposition {
            Disposition::DiagnosticOnly => self.diagnostic_only += 1,
            Disposition::Inactive => self.inactive += 1,
            Disposition::Public => {
                self.public += 1;
                match record.receiver {
                    Receiver::Router { .. } => self.proven += 1,
                    Receiver::Unproven { .. } => self.unproven += 1,
                }
                if record.candidate {
                    self.candidates += 1;
                    let kinds: BTreeSet<_> =
                        record.triggers.values().flatten().map(|e| e.kind).collect();
                    let mut mask = 0;
                    for kind in kinds {
                        *self.by_trigger.entry(kind).or_default() += 1;
                        mask |= kind.bit();
                    }
                    *self.exclusive.entry(mask).or_default() += 1;
                }
                self.rooted_full += usize::from(record.retained.iter().any(|path| {
                    path.exposure.root.is_some()
                        && matches!(path.exposure.status, ExposureStatus::Full { .. })
                }));
                self.retained_exposures += record.retained.len();
                self.withheld_exposures += record.withheld.len();
            }
        }
    }
}
