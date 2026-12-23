//! Certified request reads on a changed line (lane 6 port, S3; Refs #845, #1079).
//!
//! A fact is a whole-value read of an unmarked builtin-scalar path or query parameter of a
//! module-level FastAPI handler, certified by the request-reads reader. On a changed line the
//! identifier nodes whose byte span is a fact root give the line's fact spellings; a fact
//! spelling is reported as `user_input` whatever the patterns and the signature heuristic say,
//! with the evidence the claim rests on (the registration, ungraded) and the lines that prove it.
use super::Origin;
use prism::api::RequestRead;
use prism::ast::ParsedFile;
use prism::diff::{DiffBlock, ModifyType};
use prism::finding_confidence::EvidencePath;
use prism::framework_entries::request_reads::review::row_of;
use prism::slice::SliceFinding;
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

/// The fact of each spelling among `identifiers` (the identifier nodes of one line) whose span is
/// a fact root of the file.
pub(super) fn on_line<'a>(
    parsed: &ParsedFile,
    identifiers: &[Node<'_>],
    reads: &'a [RequestRead],
) -> BTreeMap<String, &'a RequestRead> {
    let mut out = BTreeMap::new();
    if reads.is_empty() {
        return out;
    }
    for node in identifiers {
        let span = (node.start_byte(), node.end_byte());
        if let Some(read) = reads.iter().find(|read| read.root == span) {
            out.entry(parsed.node_text(node).to_string())
                .or_insert(read);
        }
    }
    out
}

/// The rows of the formal and the registration in the review's file, ascending, one each.
fn proof_lines(parsed: &ParsedFile, read: &RequestRead) -> Vec<usize> {
    let mut lines = vec![
        row_of(&parsed.source, read.formal_start),
        row_of(&parsed.source, read.site_start),
    ];
    lines.sort_unstable();
    lines.dedup();
    lines
}

/// The `user_input`/`concern` finding of a fact, with its ungraded evidence.
pub(super) fn finding(
    parsed: &ParsedFile,
    file: &str,
    line: usize,
    name: &str,
    read: &RequestRead,
) -> (SliceFinding, EvidencePath) {
    let origin = Origin::UserInput;
    let finding = SliceFinding {
        algorithm: "provenance".to_string(),
        file: file.to_string(),
        line,
        severity: "concern".to_string(),
        description: format!(
            "variable '{}' has {} origin: {} (FastAPI {} parameter of handler '{}')",
            name,
            origin.name(),
            origin.risk_level(),
            read.channel,
            read.handler
        ),
        function_name: None,
        related_lines: proof_lines(parsed, read),
        related_files: vec![],
        category: Some("untrusted_origin".to_string()),
        parse_quality: None,
        diagrams: vec![],
        rules: Vec::new(),
    };
    // Ungraded on purpose: a formal-to-use hop could grade `exact`, while the claim rests on the
    // registration, which the listing does not grade.
    (finding, EvidencePath::unlabeled_for("provenance"))
}

/// The block of a fact: the use line, the formal line and the registration line. A proof line
/// that the diff changes (the use line among them) keeps its changed mark.
pub(super) fn block(
    parsed: &ParsedFile,
    block_id: usize,
    file: &str,
    line: usize,
    changed: &BTreeSet<usize>,
    read: &RequestRead,
) -> DiffBlock {
    let mut block = DiffBlock::new(block_id, file.to_string(), ModifyType::Modified);
    block.add_line(file, line, true);
    for proof in proof_lines(parsed, read) {
        block.add_line(file, proof, changed.contains(&proof));
    }
    block
}
