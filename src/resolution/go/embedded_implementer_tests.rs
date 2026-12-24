//! Implementers that have methods of the interface by embedding, or whose type is declared once
//! per platform (#1155). `tests/fixtures/go_embedded_implementers` compiles for linux and for
//! windows. Its packages declare one interface each, all alike, so an implementer in one is an
//! implementer for all. A method marked `// target` is one that go/types reaches from their
//! calls in one of the two builds; `// target of dep` marks those of `dep.Sealed`.

use super::tests::load_graph;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// Method lines by the called name: `file:line`.
type Targets = BTreeMap<String, BTreeSet<String>>;

fn root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/go_embedded_implementers")
}

/// The marked methods in the directories that `kept` names, for `I` or for `dep.Sealed`.
fn marked(kept: &dyn Fn(&str) -> bool, sealed: bool) -> Targets {
    let mut out = Targets::new();
    for dir in std::fs::read_dir(root()).unwrap().map(|e| e.unwrap()) {
        let case = dir.file_name().into_string().unwrap();
        if !dir.path().is_dir() || !kept(&case) {
            continue;
        }
        for file in std::fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap()) {
            let name = file.file_name().into_string().unwrap();
            let text = std::fs::read_to_string(file.path()).unwrap();
            for (line, source) in (1..).zip(text.lines()) {
                let Some((code, marker)) = source.split_once(" // target") else {
                    continue;
                };
                if (marker == " of dep") == sealed {
                    let method = if code.contains(") Do()") {
                        "Do"
                    } else {
                        "Name"
                    };
                    let edge = format!("{case}/{name}:{line}");
                    out.entry(method.to_string()).or_default().insert(edge);
                }
            }
        }
    }
    out
}

/// Every interface call against the marks: a target it misses, and one it should not have.
fn assert_cases(kept: impl Fn(&str) -> bool, marks: usize) {
    let (plain, sealed) = (marked(&kept, false), marked(&kept, true));
    let count: usize = plain
        .values()
        .chain(sealed.values())
        .map(BTreeSet::len)
        .sum();
    assert_eq!(count, marks);
    let graph = load_graph(&root());
    let (mut calls, mut wrong) = (0, BTreeSet::new());
    for site in graph.calls.values().flatten() {
        if site.caller.name != "Use" {
            continue;
        }
        calls += 1;
        let of_dep = site.caller.file == "dep/dep.go";
        let want = if of_dep { &sealed } else { &plain };
        let want = want.get(&site.callee_name).cloned().unwrap_or_default();
        let mut got = BTreeSet::new();
        for hit in graph.resolve_call_site_full(site).resolved {
            assert_eq!(format!("{:?}", hit.confidence), "Exact");
            if kept(hit.target.file.split('/').next().unwrap()) {
                got.insert(format!("{}:{}", hit.target.file, hit.target.start_line));
            }
        }
        let interface = if of_dep { "Sealed" } else { "I" };
        for edge in want.difference(&got) {
            wrong.insert(format!("missing {interface} {edge}"));
        }
        for edge in got.difference(&want) {
            wrong.insert(format!("extra {interface} {edge}"));
        }
    }
    assert_eq!(calls, 45);
    let wrong: Vec<String> = wrong.into_iter().collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_type_implements_with_the_methods_it_embeds() {
    assert_cases(
        |case| {
            !case.starts_with("r1_")
                && !case.starts_with("no_")
                && !case.contains("platform")
                && case != "unread"
        },
        20,
    );
}

/// An ambiguous or hidden method is not promoted, and an unexported name of one package is not
/// the same name in another. A type of a test file implements only for a test.
#[test]
fn an_embed_that_does_not_supply_the_method_makes_no_implementer() {
    assert_cases(
        |case| case.starts_with("no_") && case != "no_platform_mix",
        16,
    );
}

#[test]
fn a_shallower_method_is_proved_beside_an_unread_embed() {
    assert_cases(|case| case == "unread", 4);
}

#[test]
#[ignore = "slice 2: per platform"]
fn a_type_declared_per_platform_implements_where_one_build_has_every_method() {
    assert_cases(|case| case.starts_with("platform"), 5);
}

/// linux has `Do` and windows has `Name`: no build has both.
#[test]
#[ignore = "slice 2: per platform"]
fn two_platforms_together_make_no_implementer() {
    assert_cases(|case| case == "no_platform_mix", 2);
}

fn assert_review_targets(
    graph: &crate::call_graph::CallGraph,
    file: &str,
    caller: &str,
    method: &str,
    packages: &[&str],
    expected: &[&str],
) {
    let sites: Vec<_> = graph
        .calls
        .values()
        .flatten()
        .filter(|site| {
            site.caller.file == file && site.caller.name == caller && site.callee_name == method
        })
        .collect();
    assert_eq!(sites.len(), 1, "{file} {caller}.{method}");
    let got: BTreeSet<_> = graph
        .resolve_call_site_full(sites[0])
        .resolved
        .iter()
        .filter(|hit| packages.contains(&hit.target.file.split('/').next().unwrap()))
        .map(|hit| {
            assert_eq!(format!("{:?}", hit.confidence), "Exact");
            graph.method_owners[&hit.target].as_str()
        })
        .collect();
    assert_eq!(
        got,
        expected.iter().copied().collect(),
        "{file} {caller}.{method}"
    );
}

#[test]
fn defined_embeds_only_limit_the_proof_when_their_shape_is_unread() {
    let graph = load_graph(&root());
    let package = ["r1_defined"];
    assert_review_targets(
        &graph,
        "r1_defined/a.go",
        "Call",
        "Do",
        &package,
        &["Fieldless"],
    );
    assert_review_targets(
        &graph,
        "r1_defined/a.go",
        "Call",
        "Name",
        &package,
        &["Tag"],
    );
}

#[test]
fn promotion_chain_must_share_a_build_with_the_caller() {
    let graph = load_graph(&root());
    let package = ["r1_build"];
    for (method, linux) in [
        ("Do", &["ByInterface", "ByMethod", "ByMid", "Stable"][..]),
        ("Name", &["Leaf", "Platform", "Special"][..]),
    ] {
        assert_review_targets(
            &graph,
            "r1_build_call/call_linux.go",
            "CallLinux",
            method,
            &package,
            linux,
        );
        assert_review_targets(
            &graph,
            "r1_build_call/call_windows.go",
            "CallWindows",
            method,
            &package,
            &[],
        );
    }
}

#[test]
fn an_optional_embedded_method_does_not_hide_other_promotions() {
    let graph = load_graph(&root());
    let package = ["r1_vary"];
    assert_review_targets(&graph, "r1_vary/a.go", "Call", "Name", &package, &["Base"]);
    assert_review_targets(&graph, "r1_vary/a.go", "Call", "Do", &package, &["Wrapper"]);
    assert_review_targets(
        &graph,
        "r1_vary/a.go",
        "CallOptional",
        "Fuzz",
        &package,
        &[],
    );
}

#[test]
fn an_embedded_interface_is_walked_in_each_build_variant() {
    let graph = load_graph(&root());
    assert_review_targets(
        &graph,
        "r1_variant_call/a.go",
        "Call",
        "Name",
        &["r1_variants"],
        &["Base"],
    );
}

#[test]
fn a_partial_method_set_is_not_consulted_for_a_concrete_call() {
    use crate::resolution::go::promoted_snapshot::{
        consult_promoted_snapshot, GoPromotedSnapshotConsult,
    };
    let graph = load_graph(&root());
    let snapshot = graph.go_promoted_selector_snapshot();
    let owner = snapshot
        .owners
        .keys()
        .find(|owner| owner.package_dir == "unread" && owner.name == "Shallow")
        .unwrap();
    assert_eq!(
        consult_promoted_snapshot(snapshot, &graph.go_method_declarations, owner, "Name"),
        GoPromotedSnapshotConsult::ConflictDrop
    );
}

#[test]
fn a_private_embedded_interface_method_has_its_declaring_package() {
    let graph = load_graph(&root());
    assert_review_targets(
        &graph,
        "r1_supply/a.go",
        "CallPrivate",
        "Do",
        &["r1_supply", "r1_foreign"],
        &["GoodPrivate"],
    );
}

#[test]
fn embedded_interface_signatures_can_name_distinct_types() {
    use crate::{ast::ParsedFile, call_graph::CallGraph, languages::Language};

    // Without module identity in the analysis inputs, both Token names have the same
    // canonical spelling. The declarations still prove they belong to different packages.
    let files = ["r1_supply/a.go", "r1_foreign/a.go"]
        .into_iter()
        .map(|file| {
            let source = std::fs::read_to_string(root().join(file)).unwrap();
            (
                file.to_string(),
                ParsedFile::parse(file, &source, Language::Go).unwrap(),
            )
        })
        .collect();
    let graph = CallGraph::build(&files);
    assert_review_targets(
        &graph,
        "r1_supply/a.go",
        "CallPublic",
        "Do",
        &["r1_supply", "r1_foreign"],
        &["GoodPublic"],
    );
}

#[test]
fn unread_embeds_are_part_of_profile_comparison() {
    use crate::resolution::go::promoted_snapshot::GoPromotedSnapshotVerdict;
    let graph = load_graph(&root());
    let snapshot = graph.go_promoted_selector_snapshot();
    let branch = snapshot
        .owners
        .iter()
        .find(|(owner, _)| owner.package_dir == "r1_profiles" && owner.name == "Branch")
        .unwrap()
        .1;
    assert_eq!(branch.verdict, GoPromotedSnapshotVerdict::ProfileConflict);
    assert!(
        !branch.partial_method_set,
        "different unread embeds must conflict"
    );
}
