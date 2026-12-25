use crate::call_graph::{CallGraph, CallSite};
use std::collections::BTreeMap;
use tree_sitter::Node;

type CallerKey<'a> = (&'a str, &'a str, usize);

#[derive(Default)]
pub(super) struct Sites<'a> {
    by_name: BTreeMap<&'a str, BTreeMap<CallerKey<'a>, CallerSites<'a>>>,
}

#[derive(Default)]
struct CallerSites<'a> {
    lines: BTreeMap<usize, Vec<&'a CallSite>>,
    spans: Vec<(&'a CallSite, usize)>,
}

fn caller_key(site: &CallSite) -> CallerKey<'_> {
    (&site.caller.file, &site.caller.name, site.caller.start_line)
}

impl<'a> Sites<'a> {
    /// Preserve the walk's union of same-line and byte-containment candidates.
    pub(super) fn unique(
        &mut self,
        cg: &'a CallGraph,
        site: &CallSite,
        name: &'a str,
        value: Node<'_>,
    ) -> bool {
        let callers = self.by_name.entry(name).or_insert_with(|| {
            let mut callers = BTreeMap::<_, CallerSites<'_>>::new();
            for candidate in cg.callers.get(name).into_iter().flatten() {
                let owner = callers.entry(caller_key(candidate)).or_default();
                owner
                    .lines
                    .entry(candidate.line)
                    .or_default()
                    .push(candidate);
                owner.spans.push((candidate, candidate.end_byte));
            }
            for caller in callers.values_mut() {
                caller
                    .spans
                    .sort_unstable_by_key(|(site, _)| site.start_byte);
                let mut max_end = 0;
                for (_, end) in &mut caller.spans {
                    max_end = max_end.max(*end);
                    *end = max_end;
                }
            }
            callers
        });
        let Some(caller) = callers.get(&caller_key(site)) else {
            return false;
        };
        let line = value.start_position().row + 1;
        let mut candidates = caller.lines.get(&line).into_iter().flatten().copied();
        let first_later = caller
            .spans
            .partition_point(|(site, _)| site.start_byte <= value.start_byte());
        let containing = caller.spans[..first_later]
            .iter()
            .rev()
            .take_while(|(_, max_end)| *max_end >= value.end_byte())
            .filter_map(|(candidate, _)| {
                (candidate.line != line && candidate.end_byte >= value.end_byte())
                    .then_some(*candidate)
            });
        let mut matches = candidates.by_ref().chain(containing);
        matches.next() == Some(site) && matches.next().is_none()
    }
}
