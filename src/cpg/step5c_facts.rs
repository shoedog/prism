//! Immutable caller-file work; collection order is also serial emission order.
use super::*;
use crate::ast::PathSpan;
use crate::cpg::go_returns::tracked_site;
use crate::resolution::go::satisfiers::PreservedReturns;
use crate::resolution::ResolvedCallee;
use rayon::prelude::*;

pub(super) struct SiteFacts<'a> {
    pub(super) lvalues: Vec<PathSpan>,
    pub(super) resolved: Vec<ResolvedCallee<'a>>,
    pub(super) rhs_uses: Vec<NodeIndex>,
}

pub(super) type CallerFacts<'a> = (&'a FunctionId, Vec<SiteFacts<'a>>, SiteMetadata<'a>);

pub(super) struct SiteMetadata<'a> {
    /// A collection-time snapshot. An off trace needs no per-site allocation.
    pub(super) traced: Option<Vec<&'a CallSite>>,
    /// Potential Go interface returns retain the source site and any preserved singleton.
    pub(super) interface: BTreeMap<usize, (&'a CallSite, PreservedReturns<'a>)>,
}

pub(super) fn collect<'a>(
    resolver: &crate::resolution::go::satisfiers::GoSatisfierMemo<'a>,
    files: &BTreeMap<String, ParsedFile>,
    uses: &uses::UseIndex,
) -> Vec<CallerFacts<'a>> {
    // CallGraph::calls is ordered by FunctionId (file first). Group contiguous
    // callers so every file is one independently stealable build-pool job.
    let mut by_file: Vec<Vec<_>> = Vec::new();
    for (caller, sites) in &resolver.graph().calls {
        if by_file.last().is_none_or(|group| {
            let (previous, _): &(&FunctionId, &BTreeSet<CallSite>) = &group[0];
            previous.file != caller.file
        }) {
            by_file.push(Vec::new());
        }
        by_file.last_mut().unwrap().push((caller, sites));
    }
    // One snapshot per collection: every caller sees the same flag.
    let trace = crate::cpg::s1_trace::enabled();
    #[cfg(test)]
    let work = tests::current_work();
    let per_file: Vec<Vec<CallerFacts<'a>>> = crate::build_pool::install(|| {
        crate::build_pool::per_item(&by_file)
            .map(|callers| {
                #[cfg(test)]
                let _scope = tests::inherit_work(work.clone());
                callers
                    .iter()
                    .map(|&(caller, sites)| {
                        let parsed = files.get(&caller.file);
                        let mut facts = Vec::new();
                        let mut metadata = SiteMetadata {
                            traced: trace.then(Vec::new),
                            interface: BTreeMap::new(),
                        };
                        for site in sites {
                            let Some(parsed) = parsed else { break };
                            // Construction can discard the constructor body's return value.
                            if resolver
                                .graph()
                                .js_ts_super_constructor_target(site)
                                .is_some()
                            {
                                continue;
                            }
                            let Some(assignment) =
                                parsed.assignment_for_exact_call(site.start_byte, site.end_byte)
                            else {
                                continue;
                            };
                            let outcome = resolver.resolve_call_site_full(site);
                            let singleton = singleton_exact(&outcome).is_some();
                            if let Some(site) = tracked_site(
                                parsed,
                                site,
                                &outcome.resolved,
                                &outcome.preserved_returns,
                            ) {
                                metadata
                                    .interface
                                    .insert(facts.len(), (site, outcome.preserved_returns));
                            }
                            if let Some(traced) = metadata.traced.as_mut() {
                                traced.push(site);
                            }
                            // The old path queried these reads only after admitting a
                            // singleton exact callee and simple LHS. Keep that gate so
                            // unresolved calls never trigger semantic-use walks.
                            let rhs_uses = if (singleton
                                || metadata.interface.contains_key(&facts.len()))
                                && !assignment.lvalues.is_empty()
                                && assignment
                                    .lvalues
                                    .iter()
                                    .all(|lhs| lhs.path.fields.is_empty())
                            {
                                uses.within_certificate(
                                    caller,
                                    site.start_byte,
                                    site.end_byte,
                                    parsed,
                                )
                            } else {
                                Vec::new()
                            };
                            facts.push(SiteFacts {
                                lvalues: assignment.lvalues,
                                resolved: outcome.resolved,
                                rhs_uses,
                            });
                        }
                        (caller, facts, metadata)
                    })
                    .collect()
            })
            .collect()
    });
    per_file.into_iter().flatten().collect()
}
