//! Unrepresented setup writes to a router during replay.
use super::*;

#[derive(PartialEq, Eq)]
enum RefusedWrite {
    Site,
    Import,
}

#[derive(Default)]
pub(super) struct RefusedWrites {
    targets: BTreeMap<RouterId, RefusedWrite>,
    import: Option<BTreeSet<RouterId>>,
}

impl RefusedWrites {
    pub(super) fn contains(&self, id: &RouterId) -> bool {
        self.targets.contains_key(id)
    }

    pub(super) fn blocks_rejection<'a>(
        &self,
        bindings: &PythonBindings<'a>,
        file: &'a ParsedFile,
        parent: &RouterId,
        children: [Option<Node<'a>>; 2],
    ) -> bool {
        let blocked = |id: &RouterId| {
            self.targets.get(id) == Some(&RefusedWrite::Import)
                || self
                    .import
                    .as_ref()
                    .is_some_and(|pending| pending.contains(id))
        };
        blocked(parent)
            || children
                .into_iter()
                .flatten()
                .flat_map(|arg| bindings.fastapi_write_targets(file, arg))
                .any(|id| blocked(&id))
    }
}

impl Snapshots {
    pub(super) fn stop_after_refused_write(
        &mut self,
        writes: &RefusedWrites,
        owner: &RouterId,
        at: &Site,
    ) {
        if writes.contains(owner) {
            self.sequences
                .entry(owner.clone())
                .or_default()
                .stop
                .get_or_insert_with(|| (at.clone(), SetupOrderUnproven));
        }
    }
}

impl Replay {
    /// Collect transitive effects at the outermost import. Publish its stops only on completion.
    pub(in super::super) fn begin_import(&mut self) -> bool {
        if self.refused_into.import.is_some() {
            return false;
        }
        self.refused_into.import = Some(BTreeSet::new());
        true
    }

    pub(in super::super) fn finish_import(
        &mut self,
        importer: &ParsedFile,
        node: Node<'_>,
        complete: bool,
    ) {
        for target in self
            .refused_into
            .import
            .take()
            .filter(|_| complete)
            .into_iter()
            .flatten()
        {
            // Preserve the proved prefix and versions taken before the import.
            let sequence = self.result.sequences.entry(target.clone()).or_default();
            sequence
                .stop
                .get_or_insert_with(|| (site(importer, node), SetupOrderUnproven));
            self.refused_into
                .targets
                .insert(target, RefusedWrite::Import);
        }
    }

    pub(in super::super) fn observe_write<'a>(
        &mut self,
        bindings: &PythonBindings<'a>,
        file: &'a ParsedFile,
        owner: Node<'a>,
        event: Node<'a>,
        kind: super::super::publication::Trigger,
    ) {
        if let Some(evidence) = &mut self.evidence {
            evidence.observe_write(bindings, file, owner, event, kind);
        }
    }

    pub(in super::super) fn withhold_write<'a>(
        &mut self,
        bindings: &PythonBindings<'a>,
        file: &'a ParsedFile,
        owner: Node<'a>,
    ) {
        self.withhold_targets(file, bindings.fastapi_write_targets(file, owner));
    }

    pub(super) fn withhold_targets(
        &mut self,
        file: &ParsedFile,
        targets: impl IntoIterator<Item = RouterId>,
    ) {
        for target in targets {
            if let Some(pending) = self
                .refused_into
                .import
                .as_mut()
                .filter(|_| target.file != file.path && self.reached.contains(&target))
            {
                pending.insert(target.clone());
            }
            self.refused_into
                .targets
                .entry(target)
                .or_insert(RefusedWrite::Site);
        }
    }
}
