//! Raw legacy discovery; recording never changes the span buffer passed to gap emitters.
use super::*;
use crate::queries::{get_query, QueryKind};
use tree_sitter::StreamingIterator;

struct Collector<'request, 'file, 'tree, F> {
    inspect: F,
    request: &'request Request<'file, 'tree>,
    spans: Vec<PathSpan>,
    contributions: Vec<AssignmentSpanContribution>,
    dispatch: DefSiteDispatch,
    observe: bool,
    discovery: usize,
}

impl<F: FnMut(Node<'_>, &[PathSpan])> Collector<'_, '_, '_, F> {
    fn emit(
        &mut self,
        emitter: &'static str,
        node: Node<'_>,
        emit: impl FnOnce(&mut Vec<PathSpan>),
    ) {
        let start = self.spans.len();
        emit(&mut self.spans);
        (self.inspect)(node, &self.spans[start..]);
        if self.observe && start < self.spans.len() {
            let macro_calls = if matches!(self.dispatch, DefSiteDispatch::C | DefSiteDispatch::Cpp)
            {
                Vec::new()
            } else {
                context::macro_calls(self.request, node)
            };
            for (emission, span) in self.spans[start..].iter().enumerate() {
                self.contributions.push(AssignmentSpanContribution {
                    span: span.clone(),
                    baseline_id: LegacyContributionId {
                        owner: (
                            self.request.owner.start_byte(),
                            self.request.owner.end_byte(),
                        ),
                        emitter,
                        capture: (node.start_byte(), node.end_byte()),
                        discovery: self.discovery,
                        emission,
                    },
                    dispatch: self.dispatch,
                    rule_id: "legacy",
                    rule_version: 1,
                    disposition: "legacy-retained",
                    macro_calls: macro_calls.clone(),
                });
            }
        }
        self.discovery += 1;
    }

    fn manual(&mut self, node: Node<'_>) {
        let p = self.request.file;
        let lines = self.request.lines;
        self.emit("manual.node", node, |out| {
            p.collect_assignment_spans_at_node(node, lines, out)
        });
        for child in node.children(&mut node.walk()) {
            self.manual(child);
        }
    }
}

pub(super) fn collect(
    request: &Request<'_, '_>,
    dispatch: DefSiteDispatch,
    observe: bool,
) -> (Vec<PathSpan>, Vec<AssignmentSpanContribution>) {
    let (mut spans, records) = discover(request, dispatch, observe, |_, _| {});
    spans.sort_by_key(|s| (s.line, s.start_byte, s.end_byte));
    (spans, records)
}

// Inspect the emitting capture before equal spans from independent walks are sorted.
// Spans are in discovery order; observation records retain their public sorted order.
pub(super) fn discover(
    request: &Request<'_, '_>,
    dispatch: DefSiteDispatch,
    observe: bool,
    inspect: impl FnMut(Node<'_>, &[PathSpan]),
) -> (Vec<PathSpan>, Vec<AssignmentSpanContribution>) {
    let p = request.file;
    let owner = request.owner;
    let lines = request.lines;
    let mut c = Collector {
        inspect,
        request,
        spans: Vec::new(),
        contributions: Vec::new(),
        dispatch,
        observe,
        discovery: 0,
    };
    if let Some(query) = get_query(p.language, QueryKind::Assignments)
        .filter(|_| request.route == AssignmentSpanRoute::Query)
    {
        let assign = query
            .capture_index_for_name("assign")
            .expect("Assignments query must have @assign capture");
        let mut cursor = tree_sitter::QueryCursor::new();
        cursor.set_byte_range(owner.byte_range());
        let mut matches = cursor.matches(query, p.tree.root_node(), p.source.as_bytes());
        while let Some(m) = matches.next() {
            for capture in m.captures {
                if capture.index == assign {
                    c.emit("query.assign", capture.node, |out| {
                        if lines.contains(&(capture.node.start_position().row + 1)) {
                            p.extract_assignment_lvalue_spans(&capture.node, out)
                        }
                    });
                }
            }
        }
        c.emit("query.gaps", owner, |out| {
            p.collect_assignment_span_gaps(owner, lines, out)
        });
        c.emit("query.go-header", owner, |out| {
            p.collect_go_header_def_spans(owner, lines, out)
        });
        // Only for Python: every `emit` advances the discovery counter, so running it for another
        // language would shift the later emitters' contribution ids (PR #1111 review 2).
        if p.language == Language::Python {
            c.emit("query.py-header", owner, |out| {
                p.collect_python_header_def_spans(owner, lines, out)
            });
        }
        c.emit("query.js-default-alias", owner, |out| {
            p.js_ts_param_default_alias_spans(&owner, lines, out)
        });
    } else {
        c.manual(owner);
    }
    c.contributions
        .sort_by_key(|c| (c.span.line, c.span.start_byte, c.span.end_byte));
    (c.spans, c.contributions)
}
