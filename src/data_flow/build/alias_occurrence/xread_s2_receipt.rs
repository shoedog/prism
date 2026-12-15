//! Test-only evidence for an alias receipt change across extractor revisions.
use crate::ast::{AssignmentSpanRoute, ParsedFile};
use crate::call_graph::c::macro_census::CMacroCensus;
use serde_json::{json, Value};

pub(super) fn changed_owners(p: &ParsedFile) -> Vec<Value> {
    let census = CMacroCensus::of_file(p);
    let mut changed = Vec::new();
    for owner in p.all_functions() {
        let Some(name) = p.dfg_owner_name(&owner) else {
            continue;
        };
        let (start, end) = p.node_line_range(&owner);
        let got = p.observe_assignment_lvalue_spans(
            &owner,
            &(start..=end).collect(),
            AssignmentSpanRoute::Query,
            &census,
        );
        let deltas: Vec<_> = got
            .removed
            .iter()
            .chain(got.emitted.iter().filter(|c| c.rule_id == "declaration"))
            .map(|c| {
                let s = &c.span;
                json!({"path":s.path, "bytes":[s.start_byte,s.end_byte],"line":s.line,
                   "text":&p.source[s.start_byte..s.end_byte],"rule":c.rule_id,
                   "emitter":c.baseline_id.emitter,"capture":c.baseline_id.capture,
                   "discovery":c.baseline_id.discovery,"emission":c.baseline_id.emission})
            })
            .collect();
        if !deltas.is_empty() {
            changed.push(
                json!({"fn":name,"range":[owner.start_byte(),owner.end_byte()],"deltas":deltas}),
            );
        }
    }
    changed
}
