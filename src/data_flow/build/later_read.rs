//! Apply the producer's per-occurrence proofs to physical arguments on mixed read lines.
use super::{
    lexical_prune::LexicalFacts, order_prune::OrderFacts, python_order, scope_prune::ScopeFacts,
};
use crate::access_path::AccessPath;
use crate::ast::{ParsedFile, PathSpan};
use crate::cpg::{DefId, DefSite, FlowConfidence, RdFileStats};
use crate::languages::Language;
use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

pub(crate) use python_order::FileFacts as LaterReadFileFacts;

pub(crate) fn retain_read_definitions<'a, 'd, T: 'a>(
    parsed: &'a ParsedFile,
    owner: Node<'a>,
    file_facts: &LaterReadFileFacts,
    reads: impl Iterator<Item = (Node<'a>, &'a mut Vec<T>)>,
    definition: impl Fn(&T) -> Option<(&'d AccessPath, usize, usize, usize)>,
    label: impl Fn(&T) -> FlowConfidence,
) {
    let (start, end) = parsed.node_line_range(&owner);
    let lvalues = parsed.assignment_lvalue_spans_on_lines(&owner, &(start..=end).collect());
    if parsed.language == Language::Python {
        let facts = LexicalFacts::new(
            parsed,
            owner,
            &lvalues,
            &[],
            &Default::default(),
            &Default::default(),
            &OnceCell::new(),
        );
        let mut peers = BTreeMap::<_, BTreeMap<_, Vec<&PathSpan>>>::new();
        for span in lvalues.iter().filter(|span| span.path.is_simple()) {
            peers
                .entry(span.path.base.as_str())
                .or_default()
                .entry(span.line)
                .or_default()
                .push(span);
        }
        let order = OnceCell::new();
        for (read, incoming) in reads {
            let name = parsed.node_text(&read);
            let read_line = read.start_position().row + 1;
            let window = facts.python_read_window(&AccessPath::simple(name), read);
            let by_line = peers.get(name);
            incoming.retain(|item| {
                let Some((_, start, end, line)) = matching_def(&definition, item, name) else {
                    return true;
                };
                let coalesced = by_line.and_then(|lines| lines.get(&line));
                if line > read_line
                    && python_order::order_uncertain(label(item))
                    && order
                        .get_or_init(|| file_facts.owner(parsed, owner))
                        .as_ref()
                        .is_some_and(|order| {
                            let spans = std::iter::once((start, end)).chain(
                                coalesced
                                    .into_iter()
                                    .flatten()
                                    .map(|span| (span.start_byte, span.end_byte)),
                            );
                            order.no_read_path(read, spans)
                        })
                {
                    return false;
                }
                window.as_ref().is_none_or(|window| {
                    facts.nested_at(start)
                        || window.contains(start, end)
                        || coalesced.is_some_and(|spans| {
                            spans.iter().any(|span| {
                                facts.nested_at(span.start_byte)
                                    || window.contains(span.start_byte, span.end_byte)
                            })
                        })
                })
            });
        }
    } else {
        let defs: Vec<_> = lvalues
            .iter()
            .filter(|span| span.path.is_simple())
            .map(|span| (span.path.clone(), span.line, span.start_byte))
            .chain(
                parsed
                    .function_parameter_occurrences(&owner)
                    .into_iter()
                    .map(|(param, byte, _)| (AccessPath::simple(param), start, byte)),
            )
            .enumerate()
            .map(|(i, (path, line, start_byte))| DefSite {
                id: DefId(i as u32),
                path,
                line,
                start_byte,
                alias_derived: false,
                s1_entry: false,
            })
            .collect();
        let def_names: BTreeSet<_> = defs.iter().map(|def| def.path.base.as_str()).collect();
        let declared_types = OnceCell::new();
        let facts = ScopeFacts::new(parsed, owner, &defs, &declared_types);
        let order = OrderFacts::new(parsed, owner, &defs);
        let mut discarded = RdFileStats::default();
        for (read, incoming) in reads {
            let name = parsed.node_text(&read);
            // The single-name inventory previously disabled scope pruning for
            // names with no syntactic def, even if the CPG had an incoming edge.
            if !def_names.contains(name) {
                continue;
            }
            let read_line = read.start_position().row + 1;
            incoming.retain(|item| {
                matching_def(&definition, item, name).is_none_or(|(path, start, end, line)| {
                    facts.keep_at(
                        path,
                        start,
                        end,
                        line,
                        read_line,
                        Some(read.start_byte()),
                        &mut discarded,
                    ) && order.keep_at(
                        path,
                        start,
                        end,
                        line,
                        (read_line, Some(read)),
                        &mut discarded,
                    )
                })
            });
        }
    }
}

fn matching_def<'d, T>(
    definition: &impl Fn(&T) -> Option<(&'d AccessPath, usize, usize, usize)>,
    item: &T,
    name: &str,
) -> Option<(&'d AccessPath, usize, usize, usize)> {
    definition(item).filter(|(path, ..)| path.is_simple() && path.base == name)
}
