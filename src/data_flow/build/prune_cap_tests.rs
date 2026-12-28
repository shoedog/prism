//! U/D decisions and telemetry across R's counting, replay and capped exits.
use super::go_signature_names::with_rule_disabled;
use super::{FileRefs, Producer};
use crate::ast::ParsedFile;
use crate::cpg::RdFileStats;
use crate::languages::Language;

fn prune_counts(s: &RdFileStats) -> [usize; 4] {
    [
        s.dfg_pruned_write_only,
        s.dfg_pruned_scope,
        s.dfg_pruned_dominated,
        s.dfg_pruned_order,
    ]
}

fn bytes(parts: FileRefs) -> Vec<u8> {
    bincode::serialize(
        &crate::data_flow::compact::CompactDfg::from_parts(parts.into_parts()).unwrap(),
    )
    .unwrap()
}

#[test]
fn prune_cap_count_and_replay_preserve_uses_and_count_prunes_once() {
    // The alias-twin policy removes twin edges the frozen reference has; it is off here so this
    // differential isolates the pruning rules (the policy has its own tests).
    super::alias_occurrence::without_policy(|| {
        // Parameter/raw-def and alias-resolved-def paths, including real-span and
        // line-anchor uses. Padding forces RD refusal without adding edge candidates.
        for body in [
        "func f(x int) {\nx = 1\nconsume(x)\nx = 2\nconsume(x)\n",
        "type S struct { f int }\nfunc f(s *S, x int) {\nptr := s\ns.f = 1\nptr.f = 2\nuse(s.f)\nx = 1\nx = 2\nconsume(x)\n",
    ] {
        let source = format!("package p\n{body}{}}}\n", "g()\n".repeat(4100));
        let parsed = ParsedFile::parse("a.go", &source, Language::Go).unwrap();
        let file = parsed.path.clone();
        let before = Producer::file_refs_frozen_with_cap(&file, &parsed, None);
        let single = Producer::file_refs_with_cap(&file, &parsed, None);
        let expected_prunes = prune_counts(&single.rd_function_stats);
        assert_eq!(single.rd_function_stats.functions_over_cap, 1);
        assert!(expected_prunes[0] > 0 && expected_prunes[2] > 0, "{body}: {expected_prunes:?}");
        let count = single.edges.len();
        assert!(count > 0 && count < before.edges.len());
        assert_eq!(
            before.edges.len() - count,
            expected_prunes.iter().sum::<usize>()
        );
        // #1310: the cap counts the pairs of the owner without that rule.
        let counted = with_rule_disabled(|| Producer::file_refs_with_cap(&file, &parsed, None))
            .edges
            .len();
        assert!(counted > count);
        println!("prune-cap: raw={} surviving={count} pruned={expected_prunes:?}", before.edges.len());
        // Pruned candidates must not push an owner over the cap. Exactly at
        // the surviving raw count and above it, replay is byte-identical.
        for cap in [counted, counted + 1] {
            let replay = Producer::file_refs_with_cap(&file, &parsed, Some(cap));
            assert_eq!(replay.defs, single.defs);
            assert_eq!(replay.uses, single.uses);
            assert_eq!(replay.edges, single.edges);
            assert_eq!(replay.labels, single.labels);
            assert_eq!(replay.exact_labels, single.exact_labels);
            assert_eq!(replay.rd_function_stats, single.rd_function_stats);
            assert_eq!(
                bytes(replay),
                bytes(Producer::file_refs_with_cap(&file, &parsed, None))
            );
        }
        // Capped owners retain the counting pass's U/D telemetry once; the cap
        // counter contains only surviving candidates, including duplicates.
        let capped = Producer::file_refs_with_cap(&file, &parsed, Some(counted - 1));
        assert!(capped.edges.is_empty());
        assert!(capped.labels.is_empty() && capped.exact_labels.is_empty());
        assert_eq!(capped.defs, single.defs);
        assert_eq!(capped.uses, single.uses);
        assert_eq!(prune_counts(&capped.rd_function_stats), expected_prunes);
        assert_eq!(capped.rd_function_stats.fallback_functions_capped, 1);
        assert_eq!(capped.rd_function_stats.fallback_edges_capped, counted);
        let decoded: crate::data_flow::compact::CompactDfg =
            bincode::deserialize(&bytes(capped)).unwrap();
        let stats = &decoded.rd_function_stats()[&file];
        assert_eq!(prune_counts(stats), expected_prunes);
        assert_eq!(stats.fallback_edges_capped, counted);
        let json = serde_json::to_value(stats).unwrap();
        let restored: RdFileStats = serde_json::from_value(json).unwrap();
        assert_eq!(&restored, stats);
    }
    });
}

#[test]
fn prune_cap_available_owner_counts_once_and_ignores_zero_cap() {
    let parsed = ParsedFile::parse(
        "a.go",
        "package p\nfunc f(x int) int {\nx = 1\nx = 2\nreturn x\n}\n",
        Language::Go,
    )
    .unwrap();
    let single = Producer::file_refs_with_cap(&parsed.path, &parsed, None);
    assert_eq!(single.rd_function_stats.functions_over_cap, 0);
    assert_eq!(single.rd_function_stats.functions_without_cfg, 0);
    assert!(single.rd_function_stats.dfg_pruned_write_only > 0);
    assert!(single.rd_function_stats.dfg_pruned_dominated > 0);
    let actual = Producer::file_refs_with_cap(&parsed.path, &parsed, Some(0));
    assert_eq!(bytes(actual), bytes(single));
}

#[test]
fn prune_cap_alias_twin_write_only_and_dominated_pairs_are_pruned_in_both_passes() {
    let source = format!(
        "package p\ntype S struct {{ f int }}\nfunc f(s *S) {{\nptr := s\nptr.f = 1\ns.f = 2\nuse(s.f)\n{}}}\n",
        "g()\n".repeat(4100)
    );
    let parsed = ParsedFile::parse("alias.go", &source, Language::Go).unwrap();
    let before = Producer::file_refs_frozen_with_cap(&parsed.path, &parsed, None);
    let has_twin = |parts: &FileRefs, use_line| {
        parts
            .edges
            .iter()
            .any(|e| e.from.path.to_string() == "s.f" && e.from.line == 5 && e.to.line == use_line)
    };
    assert!(has_twin(&before, 6), "baseline alias twin to plain write");
    assert!(has_twin(&before, 7), "baseline alias twin to later read");
    let single = Producer::file_refs_with_cap(&parsed.path, &parsed, None);
    assert_eq!(single.rd_function_stats.functions_over_cap, 1);
    let count = single.edges.len();
    assert!(count > 0);
    for cap in [None, Some(count)] {
        let actual = Producer::file_refs_with_cap(&parsed.path, &parsed, cap);
        assert!(
            !has_twin(&actual, 6),
            "U must prune the resolved-path write anchor"
        );
        assert!(
            !has_twin(&actual, 7),
            "D must prune the overwritten alias twin"
        );
        assert_eq!(actual.defs, single.defs);
        assert_eq!(actual.uses, single.uses);
        assert_eq!(actual.rd_function_stats, single.rd_function_stats);
        assert_eq!(
            bytes(actual),
            bytes(Producer::file_refs_with_cap(&parsed.path, &parsed, None))
        );
    }
}

#[test]
fn prune_cap_frozen_and_current_same_cap_transition_matrix() {
    for (name, body) in [
        (
            "survivors",
            "func f(x int) {\nx = 1\nconsume(x)\nx = 2\nconsume(x)\n",
        ),
        ("zero", "func f() {\nx := 1\nx = 2\n"),
    ] {
        // No additional def/ref candidates: force RD refusal on the statement cap.
        let source = format!("package p\n{body}{}}}\n", "g()\n".repeat(4100));
        let parsed = ParsedFile::parse("transition.go", &source, Language::Go).unwrap();
        let frozen = Producer::file_refs_frozen_with_cap(&parsed.path, &parsed, None);
        let current = Producer::file_refs_with_cap(&parsed.path, &parsed, None);
        let raw = frozen.edges.len();
        let survivors = current.edges.len();
        let counted =
            with_rule_disabled(|| Producer::file_refs_with_cap(&parsed.path, &parsed, None))
                .edges
                .len();
        assert_eq!(frozen.rd_function_stats.functions_over_cap, 1);
        assert_eq!(current.rd_function_stats.functions_over_cap, 1);
        assert!(raw > survivors);
        if name == "zero" {
            assert_eq!(survivors, 0);
            assert!(raw > 1);
        } else {
            assert!(survivors > 1);
        }
        // Label and expanded-edge subset is relative to uncapped frozen output.
        // At the same finite cap the frozen owner may have no edges at all.
        for edge in &current.edges {
            assert!(frozen.edges.contains(edge));
        }
        for (key, label) in &current.labels {
            assert_eq!(frozen.labels.get(key), Some(label));
        }
        for (key, label) in &current.exact_labels {
            assert_eq!(frozen.exact_labels.get(key), Some(label));
        }
        let caps = if survivors == 0 {
            vec![raw, 1]
        } else {
            vec![raw, counted, counted - 1]
        };
        for cap in caps {
            let old = Producer::file_refs_frozen_with_cap(&parsed.path, &parsed, Some(cap));
            let new = Producer::file_refs_with_cap(&parsed.path, &parsed, Some(cap));
            let old_capped = raw > cap;
            let new_capped = counted > cap;
            println!("transition {name}: raw={raw} survivors={survivors} cap={cap} frozen_capped={old_capped} current_capped={new_capped}");
            assert_eq!(
                old.rd_function_stats.fallback_functions_capped,
                usize::from(old_capped)
            );
            assert_eq!(
                old.rd_function_stats.fallback_edges_capped,
                if old_capped { raw } else { 0 }
            );
            assert_eq!(
                new.rd_function_stats.fallback_functions_capped,
                usize::from(new_capped)
            );
            assert_eq!(
                new.rd_function_stats.fallback_edges_capped,
                if new_capped { counted } else { 0 }
            );
            assert_eq!(
                prune_counts(&new.rd_function_stats),
                prune_counts(&current.rd_function_stats)
            );
            assert_eq!(old.defs, frozen.defs);
            assert_eq!(old.uses, frozen.uses);
            assert_eq!(new.defs, current.defs);
            assert_eq!(new.uses, current.uses);
            if old_capped {
                assert!(
                    old.edges.is_empty() && old.labels.is_empty() && old.exact_labels.is_empty()
                );
            } else {
                assert_eq!(
                    bytes(old),
                    bytes(Producer::file_refs_frozen_with_cap(
                        &parsed.path,
                        &parsed,
                        None
                    ))
                );
            }
            if new_capped {
                assert!(
                    new.edges.is_empty() && new.labels.is_empty() && new.exact_labels.is_empty()
                );
            } else {
                assert_eq!(
                    bytes(new),
                    bytes(Producer::file_refs_with_cap(&parsed.path, &parsed, None))
                );
            }
        }
    }
}

#[test]
fn python_prune_cap_count_and_replay_count_prunes_once() {
    // Padding forces RD refusal (fallback producer) without adding edge candidates.
    let source = format!(
        "def f(x):\n    x = 1\n    consume(x)\n    x = 2\n    consume(x)\n{}",
        "    g()\n".repeat(4100)
    );
    let parsed = ParsedFile::parse("a.py", &source, Language::Python).unwrap();
    let file = parsed.path.clone();
    let before = Producer::file_refs_frozen_with_cap(&file, &parsed, None);
    let single = Producer::file_refs_with_cap(&file, &parsed, None);
    let expected = prune_counts(&single.rd_function_stats);
    assert_eq!(single.rd_function_stats.functions_over_cap, 1);
    assert!(expected[0] > 0 && expected[2] > 0, "{expected:?}");
    let count = single.edges.len();
    assert!(count > 0 && count < before.edges.len());
    assert_eq!(before.edges.len() - count, expected.iter().sum::<usize>());
    for cap in [count, count + 1] {
        let replay = Producer::file_refs_with_cap(&file, &parsed, Some(cap));
        assert_eq!(replay.edges, single.edges);
        assert_eq!(replay.uses, single.uses);
        assert_eq!(replay.rd_function_stats, single.rd_function_stats);
    }
    let capped = Producer::file_refs_with_cap(&file, &parsed, Some(count - 1));
    assert!(capped.edges.is_empty());
    assert_eq!(capped.uses, single.uses);
    assert_eq!(prune_counts(&capped.rd_function_stats), expected);
    assert_eq!(capped.rd_function_stats.fallback_functions_capped, 1);
    assert_eq!(capped.rd_function_stats.fallback_edges_capped, count);
}

#[test]
fn pattern_formal_edges_count_toward_the_js_fallback_cap() {
    let source = format!(
        "function C({{x}}) {{\n  use(x);\n{}}}\n",
        "  noop();\n".repeat(4100)
    );
    let parsed = ParsedFile::parse("cap.js", &source, Language::JavaScript).unwrap();
    let file = &parsed.path;
    let baseline = Producer::file_refs_frozen_with_cap(file, &parsed, Some(0));
    assert_eq!(baseline.rd_function_stats.functions_over_cap, 1);
    assert_eq!(baseline.rd_function_stats.fallback_functions_capped, 0);
    let uncapped = Producer::file_refs_with_cap(file, &parsed, None);
    assert_eq!(uncapped.edges.len(), 1);
    assert_eq!(uncapped.edges[0].from.var_name(), "x");
    assert_eq!(uncapped.edges[0].from.start_byte, 12);
    let at_cap = Producer::file_refs_with_cap(file, &parsed, Some(1));
    assert_eq!(at_cap.rd_function_stats.functions_over_cap, 1);
    assert_eq!(at_cap.rd_function_stats.fallback_functions_capped, 0);
    assert_eq!(bytes(at_cap), bytes(uncapped));
    let capped = Producer::file_refs_with_cap(file, &parsed, Some(0));
    assert!(
        bytes(capped) == bytes(baseline),
        "whole legacy output differs"
    );
}

#[test]
fn p35_pair_cap_replays_the_owner_with_distinct_legacy_bases() {
    let source = "function C({ p }, safe) {\n  return report(++p, safe, p);\n}\nfunction unrelated(x) {\n  return use(x);\n}\n";
    let parsed = ParsedFile::parse("p35.js", source, Language::JavaScript).unwrap();
    let file = &parsed.path;
    let legacy = Producer::file_refs_frozen_with_cap(file, &parsed, Some(0));
    let augmented = Producer::file_refs_with_cap(file, &parsed, None);
    let pairs = augmented
        .edges
        .iter()
        .filter(|edge| edge.from.function == "C")
        .count();
    assert!(pairs > 1);
    let safe_label = |parts: &FileRefs| {
        parts
            .labels
            .iter()
            .find_map(|((from, to), label)| {
                (from.function == "C" && from.var_name() == "safe" && to.var_name() == "safe")
                    .then_some(*label)
            })
            .unwrap()
    };
    assert_eq!(safe_label(&legacy), crate::cpg::FlowConfidence::Exact);
    assert_eq!(
        safe_label(&augmented),
        crate::cpg::FlowConfidence::NameOnly(crate::cpg::FlowDoubt::CfgIncomplete)
    );
    for cap in [pairs, pairs + 1] {
        assert_eq!(
            bytes(Producer::file_refs_with_cap(file, &parsed, Some(cap))),
            bytes(Producer::file_refs_with_cap(file, &parsed, None))
        );
    }
    let capped = Producer::file_refs_with_cap(file, &parsed, Some(pairs - 1));
    let evidence = cap_evidence(&parsed, pairs - 1);
    let [event] = &evidence.files[file].cap_withholdings[..] else {
        panic!("one p35 withholding")
    };
    assert_eq!(evidence.counters()["refused_s1_pair_cap"], 1);
    assert_eq!(event.definitions.len(), 1);
    assert_eq!(event.definitions[0].bytes, [13, 14]);
    assert_eq!(event.definitions[0].path.base, "p");
    assert_eq!(event.pairs.len(), 1);
    assert_eq!(event.pairs[0].source, event.definitions[0]);
    let operand = source.find("++p").unwrap() + 2;
    assert_eq!(event.pairs[0].target.bytes, [operand, operand + 1]);
    assert_eq!(event.pairs[0].target.path.base, "p");
    eprintln!(
        "p35 prospective pairs={pairs}, cap={}, event={event:?}",
        pairs - 1
    );
    assert_eq!(safe_label(&capped), safe_label(&legacy));
    assert!(
        bytes(capped) == bytes(legacy),
        "whole legacy output differs"
    );
}

#[test]
fn pattern_increment_isolated_at_the_real_rd_definition_limit() {
    for definitions in [2047, 2048, 2049] {
        let mut source = String::from("function C({x}, safe) {\n");
        for index in 0..definitions - 2 {
            source.push_str(&format!("  let local{index} = 0;\n"));
        }
        source.push_str("  return use(x, safe);\n}\n");
        let parsed = ParsedFile::parse("cap.js", &source, Language::JavaScript).unwrap();
        let file = &parsed.path;
        let actual = Producer::file_refs(file, &parsed);
        assert_eq!(
            actual.rd_function_stats.functions_over_cap, 0,
            "{definitions}"
        );
        assert_eq!(
            actual.edges.iter().any(|edge| edge.from.var_name() == "x"),
            definitions <= 2048,
            "{definitions}"
        );
        if definitions > 2048 {
            assert!(
                bytes(actual) == bytes(Producer::file_refs_frozen(file, &parsed)),
                "whole legacy output differs"
            );
            let evidence = cap_evidence(&parsed, super::fallback_cap::FALLBACK_EDGE_CAP);
            let [event] = &evidence.files[file].cap_withholdings[..] else {
                panic!("one RD withholding")
            };
            assert_eq!(evidence.counters()["refused_s1_rd_cap"], 1);
            assert_eq!(event.definitions.len(), 1);
            assert_eq!(event.definitions[0].bytes, [12, 13]);
            assert_eq!(event.pairs.len(), 1);
            assert_eq!(event.pairs[0].source, event.definitions[0]);
            let operand = source.find("use(x").unwrap() + 4;
            assert_eq!(event.pairs[0].target.bytes, [operand, operand + 1]);
            eprintln!("RD definitions={definitions}, event={event:?}");
        }
    }
}

fn cap_evidence(parsed: &ParsedFile, cap: usize) -> crate::data_flow::s1_evidence::Evidence {
    let census = crate::call_graph::rust::macro_args::RustMacroCensus::of_file(parsed);
    let c_census = crate::call_graph::c::macro_census::CMacroCensus::of_file(parsed);
    let evidence = Producer::file_s1_evidence(&parsed.path, parsed, &census, &c_census, cap);
    crate::data_flow::s1_evidence::Evidence {
        source_revision: "cap-fixture".to_owned(),
        files: std::collections::BTreeMap::from([(parsed.path.clone(), evidence)]),
    }
}

#[test]
fn fallback_counting_crosses_the_real_pair_limit_only_above_one_million() {
    let cap = super::fallback_cap::FALLBACK_EDGE_CAP;
    assert_eq!(cap, 1_000_000);
    let mut edges = Vec::new();
    let mut counter = super::fallback_cap::Emission::new(&mut edges, true);
    for _ in 0..cap - 1 {
        counter.push(|| panic!("count should not materialize a pair"));
    }
    assert_eq!(counter.count(), 999_999);
    assert!(!counter.exceeds_cap(cap));
    counter.push(|| panic!("count should not materialize a pair"));
    assert_eq!(counter.count(), 1_000_000);
    assert!(!counter.exceeds_cap(cap));
    counter.push(|| panic!("count should not materialize a pair"));
    assert_eq!(counter.count(), 1_000_001);
    assert!(counter.exceeds_cap(cap));
    assert!(edges.is_empty());
}
