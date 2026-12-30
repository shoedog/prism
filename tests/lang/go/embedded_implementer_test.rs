//! Implementers that have methods of the interface by embedding, or whose type is declared once
//! per platform (#1155). `tests/fixtures/go_embedded_implementers` compiles for linux and for
//! windows. Its packages declare one interface each, all alike, so an implementer in one is an
//! implementer for all. A method marked `// target` is one that go/types reaches from their
//! calls in one of the two builds; `// target of dep` marks those of `dep.Sealed`.

use super::test_support::load_graph;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// Method lines by the called name: `file:line`.
type Targets = BTreeMap<String, BTreeSet<String>>;

fn root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/go_embedded_implementers")
}

/// Load only these cases, preserving their package paths.
fn load_cases(keep: impl Fn(&str) -> bool) -> prism::call_graph::CallGraph {
    fn copy_tree(from: &Path, into: &Path) {
        std::fs::create_dir_all(into).unwrap();
        for entry in std::fs::read_dir(from).unwrap().map(|entry| entry.unwrap()) {
            let target = into.join(entry.file_name());
            if entry.path().is_dir() {
                copy_tree(&entry.path(), &target);
            } else {
                std::fs::copy(entry.path(), target).unwrap();
            }
        }
    }
    let source = root();
    let fixture = tempfile::tempdir().unwrap();
    std::fs::copy(source.join("go.mod"), fixture.path().join("go.mod")).unwrap();
    for entry in std::fs::read_dir(source)
        .unwrap()
        .map(|entry| entry.unwrap())
    {
        if entry.path().is_dir() && keep(entry.file_name().to_str().unwrap()) {
            copy_tree(&entry.path(), &fixture.path().join(entry.file_name()));
        }
    }
    load_graph(fixture.path())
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
fn assert_cases(kept: impl Fn(&str) -> bool, marks: usize, calls_expected: usize) {
    let (plain, sealed) = (marked(&kept, false), marked(&kept, true));
    let count: usize = plain
        .values()
        .chain(sealed.values())
        .map(BTreeSet::len)
        .sum();
    assert_eq!(count, marks);
    let graph = load_cases(|case| kept(case) || case == "dep");
    let (mut calls, mut wrong) = (0, BTreeSet::new());
    for site in graph.calls.values().flatten() {
        if site.caller.name != "Use" || site.caller.file.starts_with("r2_") {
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
    assert_eq!(calls, calls_expected);
    let wrong: Vec<String> = wrong.into_iter().collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_type_implements_with_the_methods_it_embeds() {
    assert_cases(
        |case| {
            !case.starts_with("r1_")
                && !case.starts_with("r2_")
                && !case.starts_with("no_")
                && !case.contains("platform")
                && case != "unread"
        },
        21,
        21,
    );
}

/// An ambiguous or hidden method is not promoted, and an unexported name of one package is not
/// the same name in another. A type of a test file implements only for a test.
#[test]
fn an_embed_that_does_not_supply_the_method_makes_no_implementer() {
    assert_cases(
        |case| case.starts_with("no_") && case != "no_platform_mix",
        16,
        17,
    );
}

#[test]
fn a_shallower_method_is_proved_beside_an_unread_embed() {
    assert_cases(|case| case == "unread", 4, 3);
}

#[test]
fn a_type_declared_per_platform_implements_where_one_build_has_every_method() {
    assert_cases(|case| case.starts_with("platform"), 5, 5);
}

/// linux has `Do` and windows has `Name`: no build has both.
#[test]
fn two_platforms_together_make_no_implementer() {
    assert_cases(|case| case == "no_platform_mix", 2, 3);
}

fn assert_review_targets(
    graph: &prism::call_graph::CallGraph,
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
    let graph = load_cases(|case| case == "r1_defined");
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
    let graph = load_cases(|case| matches!(case, "r1_build" | "r1_build_call"));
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
fn an_optional_embedded_method_prevents_all_embedded_supply() {
    let graph = load_cases(|case| case == "r1_vary");
    let package = ["r1_vary"];
    for method in ["Do", "Name"] {
        assert_review_targets(&graph, "r1_vary/a.go", "Call", method, &package, &[]);
    }
    for method in ["Do", "Fuzz"] {
        assert_review_targets(
            &graph,
            "r1_vary/fuzz.go",
            "CallOptional",
            method,
            &package,
            &[],
        );
    }
    assert_review_targets(
        &graph,
        "r1_vary/a.go",
        "CallDeclared",
        "Do",
        &package,
        &["Wrapper"],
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
    use prism::{ast::ParsedFile, call_graph::CallGraph, languages::Language};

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
fn concrete_fixture_calls_match_main_with_the_embedded_interface_delta() {
    let graph = load_graph(&root());
    let mut rows = Vec::new();
    for site in graph.calls.values().flatten().filter(|site| {
        site.caller.name.starts_with("Concrete") || site.caller.file == "r1_variant_call/a.go"
    }) {
        let out = graph.resolve_call_site_full(site);
        let targets = out
            .resolved
            .iter()
            .map(|hit| {
                format!(
                    "{:?} {}:{}",
                    hit.confidence, hit.target.file, hit.target.start_line
                )
            })
            .collect::<Vec<_>>();
        rows.push(format!(
            "{} {}.{} {:?} {:?}",
            site.caller.file, site.caller.name, site.callee_name, out.drop, targets
        ));
    }
    rows.sort();
    // Recorded on 2e9272c0a with the same fixture tree and ordinary resolver.
    let main = std::fs::read_to_string(root().join("concrete-main.txt")).unwrap();
    // Holder's Forwarded value can be a Promoted, whose Ping body comes from Base.
    let expected = main.replacen(
        "r2_sonnet/lib/a.go ConcreteEmbedded.Ping Some(ExternalReceiver) []",
        "r2_sonnet/lib/a.go ConcreteEmbedded.Ping None [\"Exact r2_sonnet/lib/a.go:5\"]",
        1,
    );
    assert_ne!(
        expected, main,
        "the historical embedded-interface row is required"
    );
    let differences: Vec<_> = rows
        .iter()
        .map(String::as_str)
        .zip(expected.lines())
        .filter(|(actual, expected)| actual != expected)
        .collect();
    assert_eq!(rows.len(), main.lines().count());
    assert!(
        differences.is_empty(),
        "concrete dispatch differs from main (actual, expected): {differences:#?}"
    );
}

#[test]
fn absent_interface_parts_prevent_sibling_promotions() {
    let graph = load_cases(|case| case == "r2_world");
    for method in ["Do", "Name"] {
        assert_review_targets(
            &graph,
            "r2_world/app/call_windows.go",
            "Use",
            method,
            &["r2_world"],
            &[],
        );
    }
}

#[test]
fn absent_interface_parts_prevent_supply_by_the_interface_itself() {
    let graph = load_graph(&root());
    assert_review_targets(
        &graph,
        "r2_world_iface/app/use_windows.go",
        "Use",
        "Do",
        &["r2_world_iface"],
        &[],
    );
}

#[test]
fn build_varying_promotion_cannot_complete_a_mixed_build_method_set() {
    let graph = load_graph(&root());
    for method in ["Do", "Name", "Extra"] {
        assert_review_targets(
            &graph,
            "r2_mixed/app/a.go",
            "Use",
            method,
            &["r2_mixed"],
            &[],
        );
    }
}

#[test]
fn a_named_scalar_chain_can_be_a_sibling_of_a_promotion() {
    let graph = load_graph(&root());
    for (method, target) in [("Check", "Scalar"), ("Ping", "Base")] {
        assert_review_targets(
            &graph,
            "r2_sonnet/lib/a.go",
            "UseScalar",
            method,
            &["r2_sonnet"],
            &[target],
        );
    }
}

#[test]
fn a_caller_path_over_the_build_tag_budget_supplies_nothing() {
    let graph = load_graph(&root());
    for (method, target) in [("Do", "W"), ("Name", "Base")] {
        assert_review_targets(
            &graph,
            "r2_budget/app/control_linux.go",
            "UseControl",
            method,
            &["r2_budget"],
            &[target],
        );
        assert_review_targets(
            &graph,
            "r2_budget/app/use_linux.go",
            "Use",
            method,
            &["r2_budget"],
            &[],
        );
    }
}

#[test]
fn an_owner_snapshot_over_the_build_tag_budget_supplies_nothing() {
    let graph = load_graph(&root());
    for method in ["Do", "Name"] {
        assert_review_targets(
            &graph,
            "r2_world_budget/w_linux.go",
            "Use",
            method,
            &["r2_world_budget"],
            &[],
        );
    }
}
