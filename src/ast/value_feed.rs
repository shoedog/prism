//! The FEEDS relation of one parsed file (track stmt-span S0a, #1093): its write sites, its name
//! tokens by line and its error spans. A pure function of the `ParsedFile`; nothing is cached and
//! no field is added to `ParsedFile`. Its only consumer in S0a is the `PRISM_VALUE_FEED_TRACE`
//! trace (`cpg::value_feed_trace`).
use super::ParsedFile;
use crate::languages::write_sites::{
    self, FeedVerdict, NotFeedsReason, WriteSite, UNKNOWN_CALLBACK, UNKNOWN_ERROR,
};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use tree_sitter::Node;

pub(crate) struct FileFeeds {
    pub sites: Vec<WriteSite>,
    /// (site, target) by the line its target starts on.
    targets_by_line: BTreeMap<usize, Vec<(u32, u32)>>,
    /// Name tokens (the table's `name_leaves`) by the line they start on.
    tokens_by_line: BTreeMap<usize, Vec<Range<usize>>>,
    /// Spans of ERROR and MISSING nodes.
    errors: Vec<Range<usize>>,
}

/// Graph-free occurrence counts (brief 7.4), keyed `<scope>.<site kind>`.
pub(crate) type OccurrenceCounts = BTreeMap<String, BTreeMap<&'static str, u64>>;

fn collect_tokens(
    parsed: &ParsedFile,
    names: &dyn Fn(Node<'_>) -> bool,
    node: Node<'_>,
    tokens: &mut BTreeMap<usize, Vec<Range<usize>>>,
    errors: &mut Vec<Range<usize>>,
) {
    if node.is_error() || node.is_missing() {
        errors.push(node.start_byte()..node.end_byte());
    }
    if names(node) && !node.is_extra() {
        tokens
            .entry(parsed.line_for_byte(node.start_byte()))
            .or_default()
            .push(node.start_byte()..node.end_byte());
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        collect_tokens(parsed, names, child, tokens, errors);
    }
}

impl ParsedFile {
    /// The file's write sites and FEEDS facts; `None` when its language has no table.
    pub(crate) fn value_feeds(&self) -> Option<FileFeeds> {
        let table = write_sites::table(self.language)?;
        let root = self.tree.root_node();
        let source = self.source.as_bytes();
        let cx = write_sites::file_cx(table, root, source);
        let sites = write_sites::collect_with(table, root, source, &cx);
        let mut targets_by_line: BTreeMap<usize, Vec<(u32, u32)>> = BTreeMap::new();
        for (s, site) in sites.iter().enumerate() {
            for (t, target) in site.targets.iter().enumerate() {
                targets_by_line
                    .entry(self.line_for_byte(target.span.start))
                    .or_default()
                    .push((s as u32, t as u32));
            }
        }
        let mut tokens_by_line = BTreeMap::new();
        let mut errors = Vec::new();
        let names = |n: Node<'_>| table.is_name_leaf(n, source, &cx);
        collect_tokens(self, &names, root, &mut tokens_by_line, &mut errors);
        Some(FileFeeds {
            sites,
            targets_by_line,
            tokens_by_line,
            errors,
        })
    }
}

/// Kinds whose node is a compound statement or a clause header (an `Outside` token whose lowest
/// common ancestor with the site is one of these is a header token, else a sibling).
const COMPOUND: &[&str] = &[
    "if_statement",
    "elif_clause",
    "while_statement",
    "for_statement",
    "with_statement",
    "with_clause",
    "try_statement",
    "match_statement",
    "case_clause",
    "expression_switch_statement",
    "type_switch_statement",
    "select_statement",
    "communication_case",
    "expression_case",
    "type_case",
    "for_clause",
    "range_clause",
];

impl FileFeeds {
    /// (site, target) whose target starts on `line`.
    pub(crate) fn targets_on_line(&self, line: usize) -> &[(u32, u32)] {
        self.targets_by_line.get(&line).map_or(&[], Vec::as_slice)
    }

    /// Name tokens starting on `line`.
    pub(crate) fn tokens_on_line(&self, line: usize) -> &[Range<usize>] {
        self.tokens_by_line.get(&line).map_or(&[], Vec::as_slice)
    }

    /// Name tokens inside `range`.
    pub(crate) fn tokens_in(&self, parsed: &ParsedFile, range: &Range<usize>) -> Vec<Range<usize>> {
        let (first, last) = (
            parsed.line_for_byte(range.start),
            parsed.line_for_byte(range.end.max(range.start + 1) - 1),
        );
        self.tokens_by_line
            .range(first..=last)
            .flat_map(|(_, tokens)| tokens)
            .filter(|t| range.start <= t.start && t.end <= range.end)
            .cloned()
            .collect()
    }

    pub(crate) fn site(&self, site: u32) -> Option<&WriteSite> {
        self.sites.get(site as usize)
    }

    /// `WriteSite::verdict`, after: a token under an ERROR or MISSING node is `Unknown("ERROR")`.
    pub(crate) fn verdict(&self, site: u32, target: u32, token: &Range<usize>) -> FeedVerdict {
        if self
            .errors
            .iter()
            .any(|e| e.start <= token.start && token.end <= e.end)
        {
            return FeedVerdict::Unknown(UNKNOWN_ERROR);
        }
        match self.site(site) {
            Some(s) => s.verdict(target as usize, token),
            None => FeedVerdict::Unknown("no_site"),
        }
    }

    /// Trace only: an `Outside` token is "header" when its lowest common ancestor with the site is
    /// a compound statement or clause, "sibling" otherwise (a block, statement list or file).
    pub(crate) fn outside_class(
        &self,
        parsed: &ParsedFile,
        site: u32,
        token: &Range<usize>,
    ) -> &'static str {
        let Some(s) = self.site(site) else {
            return "sibling";
        };
        let root = parsed.tree.root_node();
        let (Some(a), Some(b)) = (
            root.descendant_for_byte_range(token.start, token.end),
            root.descendant_for_byte_range(s.node_span.start, s.node_span.end),
        ) else {
            return "sibling";
        };
        let ancestors: BTreeSet<usize> = std::iter::successors(Some(b), |n| n.parent())
            .map(|n| n.id())
            .collect();
        let lca =
            std::iter::successors(Some(a), |n| n.parent()).find(|n| ancestors.contains(&n.id()));
        match lca {
            Some(n) if COMPOUND.contains(&n.kind()) => "header",
            _ => "sibling",
        }
    }

    /// Graph-free counts per `<scope>.<site kind>` (brief 7.4): what DESIGN section 3 measured. Each
    /// physical token of the site's values counts once, by its effective verdicts over every valued
    /// target (`verdict`, so an ERROR site or token is Unknown): a read when some target has a
    /// `Feeds` for it that is not a bare callee name (`mixed_unknown_reads` also counts the reads
    /// another target is Unknown for), else a callee read, a deferred, Unknown or test-only read.
    pub(crate) fn occurrence_counts(&self, parsed: &ParsedFile) -> OccurrenceCounts {
        let root = parsed.tree.root_node();
        let mut out: OccurrenceCounts = BTreeMap::new();
        for (si, site) in self.sites.iter().enumerate() {
            let scope = scope_of(root, site.node_span.clone());
            let row = out.entry(format!("{scope}.{}", site.kind)).or_default();
            *row.entry("sites").or_default() += 1;
            if site.targets.iter().all(|t| t.group.is_none()) {
                *row.entry("sites_no_value").or_default() += 1;
                continue;
            }
            let target_lines: BTreeSet<usize> = site
                .targets
                .iter()
                .map(|t| parsed.line_for_byte(t.span.start))
                .collect();
            let tokens: BTreeSet<(usize, usize)> = site
                .groups
                .iter()
                .flatten()
                .map(|r| (r.span.start, r.span.end))
                .collect();
            let (mut on, mut off) = (0u64, 0u64);
            for (start, end) in tokens {
                let token = start..end;
                let (mut read, mut callee, mut deferred, mut unknown, mut test) =
                    (false, false, false, false, false);
                for (ti, t) in site.targets.iter().enumerate() {
                    if t.group.is_none() {
                        continue;
                    }
                    let verdict = self.verdict(si as u32, ti as u32, &token);
                    let is_callee = site.occurrence(ti, &token).is_some_and(|r| r.callee_name);
                    match verdict {
                        FeedVerdict::Feeds(_) if is_callee => callee = true,
                        FeedVerdict::Feeds(_) => read = true,
                        FeedVerdict::NotFeeds(NotFeedsReason::ControlTest) => test = true,
                        FeedVerdict::NotFeeds(NotFeedsReason::ClosureValue)
                        | FeedVerdict::Unknown(UNKNOWN_CALLBACK) => deferred = true,
                        FeedVerdict::Unknown(_) => unknown = true,
                        FeedVerdict::NotFeeds(_) => {}
                    }
                }
                let key = if read {
                    if target_lines.contains(&parsed.line_for_byte(start)) {
                        on += 1;
                    } else {
                        off += 1;
                    }
                    if unknown || deferred {
                        *row.entry("mixed_unknown_reads").or_default() += 1;
                    }
                    "reads"
                } else if callee {
                    "callee_reads"
                } else if deferred {
                    "deferred_reads"
                } else if unknown {
                    "unknown_reads"
                } else if test {
                    "control_test_reads"
                } else {
                    continue;
                };
                *row.entry(key).or_default() += 1;
            }
            *row.entry("reads_off_target_line").or_default() += off;
            if on == 0 && off > 0 {
                *row.entry("sites_no_read_on_target_line").or_default() += 1;
            } else if on > 0 && off > 0 {
                *row.entry("sites_some_reads_off").or_default() += 1;
            }
        }
        for row in out.values_mut() {
            row.retain(|_, v| *v > 0);
        }
        out
    }
}

/// `function`, `class` or `module`: the innermost enclosing callable or class of a site.
fn scope_of(root: Node<'_>, span: Range<usize>) -> &'static str {
    let Some(node) = root.descendant_for_byte_range(span.start, span.end) else {
        return "module";
    };
    for n in std::iter::successors(node.parent(), |n| n.parent()) {
        match n.kind() {
            "function_definition"
            | "lambda"
            | "function_declaration"
            | "method_declaration"
            | "func_literal" => return "function",
            "class_definition" => return "class",
            _ => {}
        }
    }
    "module"
}
