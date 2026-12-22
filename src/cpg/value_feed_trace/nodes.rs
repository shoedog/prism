//! The graph side of the value-feed trace: a file's Variable nodes and the walkers' same-line
//! pair universe, plus the trace keys of a verdict.
use crate::cpg::{CodePropertyGraph, CpgNode, VarAccess};
use crate::languages::write_sites::{FeedVerdict, UNKNOWN_TAGS};
use petgraph::graph::NodeIndex;
use std::collections::BTreeMap;
use std::ops::Range;

/// `text` spells the name `base` itself, or `base` followed by a field or index (`o.f`, `d[k]`):
/// never a longer name (`prompt_text` does not spell `prompt`; a name continued by a character
/// outside ASCII, a combining accent say, is longer too).
pub(super) fn spells(text: &str, base: &str) -> bool {
    text.strip_prefix(base).is_some_and(|rest| {
        !rest
            .chars()
            .next()
            .is_some_and(|c| c.is_alphanumeric() || c == '_' || !c.is_ascii())
    })
}

/// (owner, line): the walkers' same-line scope.
pub(super) type LineKey<'g> = ((&'g str, usize), usize);

/// One Variable node of the file.
pub(super) struct Var<'g> {
    pub idx: NodeIndex,
    pub base: &'g str,
    pub owner: (&'g str, usize),
    pub line: usize,
    pub span: Range<usize>,
}

/// Trace key of a verdict (`feeds:<role>`, `notfeeds:<reason>`, `unknown:<tag>`).
pub(super) fn verdict_key(v: FeedVerdict) -> String {
    match v {
        FeedVerdict::Feeds(r) => format!("feeds:{}", r.name()),
        FeedVerdict::NotFeeds(r) => format!("notfeeds:{}", r.name()),
        FeedVerdict::Unknown(t) => unknown_key(t),
    }
}

pub(super) fn unknown_key(tag: &str) -> String {
    if UNKNOWN_TAGS.contains(&tag) {
        format!("unknown:{tag}")
    } else {
        format!("unknown:unlisted_kind:{tag}")
    }
}

/// The Variable nodes of `file`, Uses and Defs, from the graph's location index.
pub(super) fn vars<'g>(cpg: &'g CodePropertyGraph, file: &str) -> (Vec<Var<'g>>, Vec<Var<'g>>) {
    let (mut uses, mut defs) = (Vec::new(), Vec::new());
    let from = (file.to_string(), 0usize);
    let to = (file.to_string(), usize::MAX);
    for nodes in cpg.location_index.range(from..=to).map(|(_, v)| v) {
        for &idx in nodes {
            if let Some(CpgNode::Variable {
                path,
                function,
                function_start_line,
                line,
                access,
                start_byte,
                end_byte,
                ..
            }) = cpg.graph.node_weight(idx)
            {
                let var = Var {
                    idx,
                    base: path.base.as_str(),
                    owner: (function.as_str(), *function_start_line),
                    line: *line,
                    span: *start_byte..*end_byte,
                };
                match access {
                    VarAccess::Use => uses.push(var),
                    VarAccess::Def => defs.push(var),
                }
            }
        }
    }
    (uses, defs)
}

/// Same-line (use, def) pairs per (owner, line): exactly the walkers' hop universe.
pub(super) fn count_line_pairs(cpg: &CodePropertyGraph, file: &str) -> u64 {
    let (uses, defs) = vars(cpg, file);
    let mut by: BTreeMap<LineKey<'_>, (u64, u64)> = BTreeMap::new();
    for u in &uses {
        by.entry((u.owner, u.line)).or_default().0 += 1;
    }
    for d in &defs {
        by.entry((d.owner, d.line)).or_default().1 += 1;
    }
    by.values().map(|(u, d)| u * d).sum()
}
