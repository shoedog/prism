//! The element-recall ledger: owner accounting, merge units and the JSON/binary forms. The unit
//! expectations come from DESIGN section 5's table; the end-to-end counters are pinned in
//! `tests/ast/element_recall_publish_test.rs`.
use super::limits::{Rd, RdExit, Work};
use super::preview::{Attrition, OwnerPreview};
use super::stats::ElementLedger;
use crate::cpg::{DfgLabelStats, RdFileStats};
use serde_json::{json, Value};

fn owner(exit: RdExit, early: bool, admitted: usize) -> OwnerPreview {
    OwnerPreview {
        rd: Rd { exit, early },
        work: None,
        raw_capped: false,
        pairs: Vec::new(),
        omitted_pairs: 0,
        attrition: Attrition {
            admitted,
            ..Attrition::default()
        },
        fanin_reads: 0,
        fanin_pairs: 0,
        over_edge_cap: false,
        cap_pairs: 0,
    }
}

fn available(total: u64, admitted: usize) -> OwnerPreview {
    let mut pv = owner(RdExit::Available, false, admitted);
    pv.work = Some(Work {
        total,
        overflow: false,
    });
    pv
}

fn recorded(pv: &OwnerPreview) -> ElementLedger {
    let mut ledger = ElementLedger::default();
    ledger.record_owner(pv);
    ledger
}

#[test]
fn an_owner_without_an_admitted_pair_contributes_nothing() {
    for exit in [RdExit::Available, RdExit::DefCap, RdExit::NoCfg] {
        let mut pv = owner(exit, false, 0);
        pv.work = Some(Work {
            total: 5,
            overflow: false,
        });
        assert!(recorded(&pv).is_zero(), "{exit:?}");
    }
}

#[test]
fn rd_unavailable_owners_count_once_for_their_reason_early_or_not() {
    for early in [false, true] {
        let cap = recorded(&owner(RdExit::DefCap, early, 3));
        let lines = recorded(&owner(RdExit::LineCap, early, 3));
        let cfg = recorded(&owner(RdExit::NoCfg, early, 3));
        let only = |l: ElementLedger| (l.functions_over_rd_cap, l.functions_without_cfg);
        assert_eq!(
            (only(cap), only(lines), only(cfg)),
            ((1, 0), (1, 0), (0, 1)),
            "early {early}"
        );
        for l in [cap, lines, cfg] {
            assert_eq!((l.candidates, l.edges), (0, 0), "P is unknown for them");
        }
    }
    assert!(recorded(&owner(RdExit::Unseen, false, 3)).is_zero());
}

#[test]
fn available_owners_count_work_including_the_capped_one() {
    let mut capped = available(2_000_000, 4);
    capped.raw_capped = true;
    let l = recorded(&capped);
    assert_eq!(
        (
            l.candidates,
            l.max_candidates,
            l.functions_capped,
            l.candidates_capped
        ),
        (2_000_000, 2_000_000, 1, 2_000_000)
    );
    let mut refused = available(9, 9);
    refused.fanin_reads = 2;
    refused.over_edge_cap = true;
    let l = recorded(&refused);
    assert_eq!(
        (
            l.reads_over_fanin,
            l.functions_over_edge_cap,
            l.functions_capped
        ),
        (2, 1, 0)
    );
    let mut saturated = available(u64::MAX, 1);
    saturated.raw_capped = true;
    let mut twice = recorded(&saturated);
    twice.record_owner(&saturated);
    assert_eq!(twice.candidates, u64::MAX, "sums saturate, never wrap");
}

#[test]
fn merge_takes_the_maximum_of_max_candidates_and_sums_the_rest() {
    let a = ElementLedger {
        candidates: 9,
        max_candidates: 6,
        edges: 9,
        functions_without_cfg: 1,
        ..ElementLedger::default()
    };
    let b = ElementLedger {
        candidates: 2,
        max_candidates: 2,
        edges: 2,
        ..ElementLedger::default()
    };
    let mut both = a;
    both.merge(&b);
    assert_eq!(
        (
            both.candidates,
            both.max_candidates,
            both.edges,
            both.functions_without_cfg
        ),
        (11, 6, 11, 1)
    );
    let mut other_way = b;
    other_way.merge(&a);
    assert_eq!(both, other_way, "merge order does not matter");
}

fn nonzero() -> ElementLedger {
    ElementLedger {
        candidates: 4,
        max_candidates: 3,
        edges: 1,
        ..ElementLedger::default()
    }
}

#[test]
fn json_omits_a_zero_ledger_and_flattens_a_non_zero_one() {
    let zero = serde_json::to_value(DfgLabelStats::default()).unwrap();
    assert!(!zero.to_string().contains("element_recall"));
    let stats = DfgLabelStats {
        dfg_element_recall: nonzero(),
        ..DfgLabelStats::default()
    };
    let value = serde_json::to_value(&stats).unwrap();
    assert_eq!(value["dfg_element_recall_candidates"], json!(4));
    assert_eq!(value["dfg_element_recall_functions_capped"], json!(0));
    assert!(value.get("dfg_element_recall").is_none(), "no nested block");
    let back: DfgLabelStats = serde_json::from_value(value).unwrap();
    assert_eq!(back, stats, "JSON round trip");
    let bare: DfgLabelStats = serde_json::from_value(zero).unwrap();
    assert_eq!(bare, DfgLabelStats::default(), "an object without the keys");
}

#[test]
fn binary_form_keeps_the_ledger_even_when_zero_is_omitted_in_json() {
    let mut file = RdFileStats::default();
    let plain = serde_json::to_value(&file).unwrap();
    assert!(
        plain.get("element_recall").is_none(),
        "zero omitted in JSON"
    );
    let zero_bytes = bincode::serialize(&file).unwrap();
    file.element_recall = nonzero();
    let loaded: RdFileStats = bincode::deserialize(&bincode::serialize(&file).unwrap()).unwrap();
    assert_eq!(loaded.element_recall, nonzero(), "binary round trip");
    assert_eq!(
        bincode::serialize(&file).unwrap().len(),
        zero_bytes.len(),
        "fixed layout: the ledger is always present in the binary form"
    );
    let Value::Object(shown) = serde_json::to_value(&file).unwrap() else {
        panic!("object")
    };
    assert_eq!(shown["element_recall"]["candidates"], json!(4));
    let back: RdFileStats = serde_json::from_value(Value::Object(shown)).unwrap();
    assert_eq!(back, file, "JSON round trip of a non-zero file");
    let old: RdFileStats = serde_json::from_value(plain).unwrap();
    assert_eq!(old, RdFileStats::default(), "JSON without the key");
}
