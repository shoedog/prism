//! Source membership at identifiable includes, independent of installation proof.
use super::{evidence::ReplayEvidence, RouterId, Site, Trigger, TriggerEvidence};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(super) struct SourceScope {
    applications: BTreeSet<RouterId>,
    includes: BTreeMap<RouterId, BTreeSet<(usize, RouterId)>>,
    route_classes: BTreeMap<RouterId, Site>,
}

impl SourceScope {
    pub(super) fn observe(&mut self, evidence: &ReplayEvidence) {
        self.applications
            .extend(evidence.applications.iter().cloned());
        for (owner, includes) in &evidence.source_includes {
            self.includes
                .entry(owner.clone())
                .or_default()
                .extend(includes.iter().cloned());
        }
        self.route_classes.extend(evidence.route_classes.clone());
    }

    pub(super) fn affected_sources(
        &self,
        triggers: &mut BTreeMap<RouterId, BTreeSet<TriggerEvidence>>,
    ) -> BTreeMap<RouterId, Vec<(RouterId, usize)>> {
        let mut affected: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for app in &self.applications {
            let members = self.members(app);
            for router in members.keys() {
                if let Some(site) = self.route_classes.get(*router) {
                    triggers
                        .entry(app.clone())
                        .or_default()
                        .insert(TriggerEvidence {
                            kind: Trigger::RouteClass,
                            site: site.clone(),
                        });
                }
            }
            if triggers.contains_key(app) {
                for (child, before) in members {
                    if child != app {
                        affected
                            .entry(child.clone())
                            .or_default()
                            .push((app.clone(), before));
                    }
                }
            }
        }
        affected
    }

    fn members<'a>(&'a self, app: &'a RouterId) -> BTreeMap<&'a RouterId, usize> {
        let mut members = BTreeMap::new();
        let mut pending = vec![(app, usize::MAX)];
        while let Some((owner, before)) = pending.pop() {
            let limit = members.entry(owner).or_insert(0);
            if *limit >= before {
                continue;
            }
            *limit = before;
            for (at, child) in self.includes.get(owner).into_iter().flatten() {
                if *at >= before {
                    break;
                }
                // Same-module includes take the router as of the statement. A directly
                // imported child supplies its module's source declarations.
                let child_before = if child.file == owner.file {
                    *at
                } else {
                    usize::MAX
                };
                pending.push((child, child_before));
            }
        }
        members
    }
}
