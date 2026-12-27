//! #1259: an owner at the fallback pair limit keeps the edges and labels it has today. The one
//! definition a field-only formal adds would take it over, so an owner large enough to be near
//! the limit is refused by its identifier count.

use super::{FileRefs, Producer};
use crate::ast::go::field_only_formal::tests::BASE_GRAPH;
use crate::ast::ParsedFile;
use crate::data_flow::{compact::CompactDfg, DataFlowGraph};
use crate::languages::Language;

fn refs(path: &str, source: &str, cap: Option<usize>) -> FileRefs {
    let parsed = ParsedFile::parse(path, source, Language::Go).unwrap();
    Producer::file_refs_with_cap(&"m.go".to_string(), &parsed, cap)
}

fn bytes(refs: FileRefs) -> Vec<u8> {
    bincode::serialize(&DataFlowGraph {
        storage: CompactDfg::from_parts(refs.into_parts()).unwrap(),
    })
    .unwrap()
}

/// One statement, so the owner has no CFG edge and takes the capped fallback.
fn source(reads: usize) -> String {
    format!(
        "package m\n\nfunc get(p T, q int) {{\n\tuse(p.Name,\n{}\t)\n}}\n",
        "\t\tq,\n".repeat(reads)
    )
}

fn base_path() -> String {
    format!("{BASE_GRAPH}m.go")
}

#[test]
fn an_owner_at_the_pair_limit_keeps_its_edges() {
    // Small: the formal is projected, so at a cap of its base pairs one pair more drops all.
    let small = source(3);
    let pairs = refs(&base_path(), &small, None).edges.len();
    assert!(pairs > 0);
    assert_eq!(refs("m.go", &small, None).edges.len(), pairs + 1);
    let at_limit = refs("m.go", &small, Some(pairs));
    assert_eq!(at_limit.rd_function_stats.fallback_functions_capped, 1);
    assert!(at_limit.edges.is_empty());

    // Over the identifier limit: the same pairs, labels and bytes as today, at the limit too.
    let large = source(1_001);
    let pairs = refs(&base_path(), &large, None).edges.len();
    assert!(pairs > 1_000);
    for cap in [None, Some(pairs), Some(pairs - 1)] {
        assert_eq!(
            bytes(refs("m.go", &large, cap)),
            bytes(refs(&base_path(), &large, cap)),
            "{cap:?}"
        );
    }
}
