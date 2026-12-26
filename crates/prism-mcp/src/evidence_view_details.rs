use super::*;
use prism::navigation::{module_graph::ModuleCallReason, queries::CallSiteContext};

#[derive(Clone, Copy)]
pub(crate) enum ViewDetails<'a> {
    Plain,
    Calls {
        sites: &'a [CallSiteContext],
        filtered: bool,
        wire: Option<(&'a Evidence, &'a (Evidence, usize, bool))>,
    },
    Module(&'a BTreeMap<String, Vec<ModuleCallReason>>),
}

impl ViewDetails<'_> {
    pub(super) fn site(&self, index: usize) -> Option<&CallSiteContext> {
        match self {
            Self::Calls { sites, .. } => sites.get(index),
            _ => None,
        }
    }

    pub(super) fn constructor_class(
        self,
        session: &NavigationSession,
        item: &EvidenceItem,
        kind: &NavigationViewKind,
        index: usize,
    ) -> Option<String> {
        let constructor = ["python_constructor_call", "js_constructor_call"];
        if !item.why.iter().any(
            |reason| matches!(reason, Reason::Resolution { kind } if constructor.contains(&kind.as_str())),
        ) {
            return None;
        }
        let graph = session.index.call_graph();
        if matches!(kind, NavigationViewKind::Callers { .. }) {
            return graph
                .python_constructor_class(&self.site(index)?.peer)
                .map(str::to_owned);
        }
        let SymbolRef::Function {
            file,
            name,
            start_line,
            end_line,
            ..
        } = item.symbol.as_ref()?
        else {
            return None;
        };
        graph
            .python_constructor_class(&prism::call_graph::FunctionId {
                file: file.clone(),
                name: name.clone(),
                start_line: *start_line,
                end_line: *end_line,
            })
            .map(str::to_owned)
    }

    pub(super) fn compact_calls(
        self,
        kind: &NavigationViewKind,
        view: ViewOptions,
    ) -> Option<(bool, usize)> {
        if view.format != ViewFormat::AgentMarkdown || view.profile == EvidenceProfile::Audit {
            return None;
        }
        match kind {
            NavigationViewKind::Callers { depth, .. } => Some((true, *depth)),
            NavigationViewKind::Callees { depth, .. } => Some((false, *depth)),
            _ => None,
        }
    }

    pub(super) fn empty_exact_hint(self, kind: &NavigationViewKind) -> Option<&'static str> {
        if !exact_only(kind)
            || matches!(
                kind,
                NavigationViewKind::Callers { depth: 0, .. }
                    | NavigationViewKind::Callees { depth: 0, .. }
            )
        {
            return None;
        }
        let hint = match (kind, self) {
            (NavigationViewKind::Callers { .. }, Self::Calls { filtered: true, .. }) =>
                "No statically resolved callers found. You can retry with confidence=\"all\" to include name-only matches.",
            (NavigationViewKind::Callees { .. }, Self::Calls { filtered: true, .. }) =>
                "No statically resolved callees found. You can retry with confidence=\"all\" to include other sites.",
            _ => "No statically resolved call sites found.",
        };
        Some(hint)
    }

    pub(super) fn module_facts(self, item: &EvidenceItem) -> Vec<ModuleFact> {
        let Self::Module(calls) = self else {
            return Vec::new();
        };
        if matches!(item.why.first(), Some(Reason::Calls { .. })) {
            return calls
                .get(&item.location.file)
                .into_iter()
                .flatten()
                .map(|call| ModuleFact::Call(call.clone()))
                .collect();
        }
        item.why
            .iter()
            .filter_map(|reason| match reason {
                Reason::ResolvedImport { module, .. } => Some(ModuleFact::Import(module.clone())),
                _ => None,
            })
            .collect()
    }
}

pub(super) fn exact_only(kind: &NavigationViewKind) -> bool {
    matches!(
        kind,
        NavigationViewKind::Callers {
            confidence: CallConfidence::Exact,
            ..
        } | NavigationViewKind::Callees {
            confidence: CallConfidence::Exact,
            ..
        }
    )
}

#[derive(Debug, Clone)]
pub(super) enum ModuleFact {
    Call(ModuleCallReason),
    Import(String),
}

pub(crate) fn dedup_callers(items: &mut Vec<EvidenceItem>, sites: &mut Vec<CallSiteContext>) {
    let mut innermost = BTreeMap::new();
    let key = |item: &EvidenceItem, site: &CallSiteContext| {
        (
            item.location.file.clone(),
            site.start_byte,
            site.end_byte,
            site.peer.clone(),
        )
    };
    let span = |item: &EvidenceItem| {
        (
            item.location
                .end_byte
                .saturating_sub(item.location.start_byte),
            item.location
                .end_line
                .saturating_sub(item.location.start_line),
        )
    };
    for (index, (item, site)) in items.iter().zip(sites.iter()).enumerate() {
        let location = innermost.entry(key(item, site)).or_insert(index);
        if span(item) < span(&items[*location]) {
            *location = index;
        }
    }
    let mut index = 0;
    let retained = std::mem::take(items)
        .into_iter()
        .zip(std::mem::take(sites))
        .filter(|(item, site)| {
            let keep = innermost[&key(item, site)] == index;
            index += 1;
            keep
        })
        .unzip();
    (*items, *sites) = retained;
}

pub(super) fn narrow(kind: &NavigationViewKind) -> &'static str {
    match kind {
        NavigationViewKind::NodesAt => "Read the requested line.",
        NavigationViewKind::Callers { depth: 2.., .. }
        | NavigationViewKind::Callees { depth: 2.., .. } => "Query one call level.",
        NavigationViewKind::EgoGraph => "Query a smaller graph.",
        NavigationViewKind::ModuleDeps { .. } | NavigationViewKind::RepoMap => "Narrow the query.",
        _ => "Narrow the query.",
    }
}

pub(super) fn clip(full: &Evidence, limit: usize) -> (Evidence, usize, bool) {
    if full.graph.is_some() {
        crate::tools::clip_graph(full.clone(), limit)
    } else {
        crate::tools::clip_flat(full.clone(), limit)
    }
}

pub(super) fn canonical_result(
    full: &Evidence,
    kind: &NavigationViewKind,
    canonical: Evidence,
    total: usize,
    max_results_clipped: bool,
    verbosity: Verbosity,
    cap: usize,
    mode: StructuredContentMode,
) -> McpToolResult {
    let limit = max_results_clipped.then(|| (view_count(&canonical), total));
    crate::cut_recovery::advise_json(
        |retry, budget| {
            let (evidence, clipped) = if let Some(limit) = retry {
                let (evidence, _, clipped) = clip(full, limit);
                (evidence, clipped)
            } else {
                (canonical.clone(), max_results_clipped)
            };
            crate::output::shape_result(evidence, total, clipped, verbosity, budget, mode)
        },
        limit,
        narrow(kind),
        cap,
        mode,
    )
}

pub(super) fn is_module_caller(name: &str) -> bool {
    name == "<module>" || prism::anon_owner::is_module_owner_name(name)
}
