use super::test_support::load_graph;
use prism::call_graph::CallGraph;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/go_embedded_review")
        .join(name)
}

fn check<'a>(
    graph: &'a CallGraph,
    caller: &str,
    method: &str,
    expected: &[&str],
) -> (
    &'a prism::call_graph::CallSite,
    Vec<&'a prism::call_graph::FunctionId>,
) {
    let sites: Vec<_> = graph
        .calls
        .values()
        .flatten()
        .filter(|site| site.caller.name == caller && site.callee_name == method)
        .collect();
    assert_eq!(sites.len(), 1, "{caller}.{method} sites");
    let resolved = graph.resolve_call_site_full(sites[0]).resolved;
    let actual: BTreeSet<_> = resolved
        .iter()
        .map(|edge| {
            assert_eq!(format!("{:?}", edge.confidence), "Exact");
            graph.method_owners[edge.target].as_str()
        })
        .collect();
    assert_eq!(
        actual.len(),
        resolved.len(),
        "duplicate {caller}.{method} targets"
    );
    assert_eq!(
        actual,
        expected.iter().copied().collect(),
        "{caller}.{method}: {:#?}",
        sites[0]
    );
    (
        sites[0],
        resolved.into_iter().map(|edge| edge.target).collect(),
    )
}

#[test]
fn asserted_promotion_needs_one_owner_for_both_interfaces() {
    let graph = load_graph(&fixture("assert_split"));
    check(&graph, "Assert", "Name", &["Direct"]);
}

#[test]
fn asserted_promotion_preserves_valid_and_unread_operands() {
    for (case, expected) in [
        ("assert_no_other", &["Direct"][..]),
        ("assert_both", &["Base", "Direct"][..]),
    ] {
        let graph = load_graph(&fixture(case));
        check(&graph, "Assert", "Name", expected);
        check(&graph, "AssertUnread", "Name", &["Base", "Direct"]);
    }
}

#[test]
fn foreign_array_constant_cannot_supply_a_promoted_method() {
    check(
        &load_graph(&fixture("array_foreign")),
        "Use",
        "Sum",
        &["Direct"],
    );
}

#[test]
fn foreign_array_constant_cannot_complete_the_owner_method_set() {
    let graph = load_graph(&fixture("array_foreign"));
    check(&graph, "Use", "Do", &["Direct"]);
    check(&graph, "UseLabel", "Label", &[]);
}

#[test]
fn local_constant_and_literal_lengths_still_match() {
    for case in ["array_local", "array_literal"] {
        let graph = load_graph(&fixture(case));
        check(&graph, "Use", "Sum", &["Base", "Direct"]);
        check(&graph, "Use", "Do", &["Direct", "W"]);
    }
    check(
        &load_graph(&fixture("array_literal")),
        "UseNested",
        "Transform",
        &["Base"],
    );
}

#[test]
fn one_imported_array_constant_can_supply_a_promoted_method() {
    let graph = load_graph(&fixture("array_imported"));
    check(&graph, "Use", "Sum", &["Base"]);
    check(&graph, "Use", "Do", &["W"]);
    check(&graph, "UseLabel", "Label", &["LabeledWrapper"]);
}

fn check_alias_array_promotion(caller: &str, method: &str, matches: bool) {
    let graph = load_graph(&fixture("array_alias"));
    check(
        &graph,
        caller,
        method,
        if matches { &["Base"] } else { &[] },
    );
    check(&graph, caller, "Do", if matches { &["W"] } else { &[] });
}

#[test]
fn alias_array_promotion_foreign() {
    check_alias_array_promotion("UseForeign", "Sum", false);
}

#[test]
fn alias_array_promotion_foreign_method_set() {
    check(
        &load_graph(&fixture("array_alias")),
        "UseForeign",
        "Do",
        &[],
    );
}

#[test]
fn alias_array_promotion_local() {
    check_alias_array_promotion("UseLocal", "Local", false);
}

#[test]
fn alias_array_promotion_chain() {
    check_alias_array_promotion("UseChain", "Chain", false);
}

#[test]
fn alias_array_promotion_slice_parameter() {
    check_alias_array_promotion("UseSlice", "Slice", false);
}

#[test]
fn alias_array_promotion_map_parameter() {
    check_alias_array_promotion("UseMap", "Map", false);
}

#[test]
fn alias_array_promotion_literal() {
    check_alias_array_promotion("UseLiteral", "Literal", true);
}

#[test]
fn alias_array_promotion_same_alias() {
    check_alias_array_promotion("UseSame", "Sum", false);
}

#[test]
fn alias_array_promotion_required_alias() {
    let graph = load_graph(&fixture("array_alias"));
    check(&graph, "UseRequiredAlias", "Written", &[]);
    check(&graph, "UseRequiredAlias", "Do", &[]);
}

#[test]
fn alias_array_promotion_written_length() {
    let graph = load_graph(&fixture("array_alias"));
    check(&graph, "UseWritten", "Written", &["WrittenBase"]);
    check(&graph, "UseWritten", "Do", &["WrittenWrapper"]);
}

#[test]
fn alias_array_promotion_declared_method_still_matches() {
    let graph = load_graph(&fixture("array_alias"));
    check(&graph, "UseDeclared", "Same", &["Declared"]);
}

#[test]
fn alias_array_promotion_embedded_interface() {
    let graph = load_graph(&fixture("array_alias"));
    check(&graph, "UsePeer", "PeerTag", &[]);
}

fn check_dispatch(caller: &str, route: &str, expected: &[&str], shadowed: bool) {
    let graph = load_graph(&fixture("dispatch"));
    let (site, targets) = check(&graph, caller, "Name", expected);
    assert_eq!(site.receiver_local_type_shadowed, shadowed, "{caller}");
    assert!(site.receiver_owner_identity.is_some(), "{site:?}");
    let manifest = prism::navigation::queries::interface_dispatch_manifest(&graph);
    let row = manifest["sites"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| {
            row["file"] == site.caller.file && row["line"] == site.line && row["method"] == "Name"
        })
        .unwrap_or_else(|| panic!("{caller} manifest row missing"));
    assert_eq!(row["dispatch_route"], route, "{caller}");
    let actual: BTreeSet<_> = row["implementer_identities"]
        .as_array()
        .unwrap()
        .iter()
        .map(|id| {
            (
                id["file"].as_str().unwrap(),
                id["span"][0].as_u64().unwrap() as usize,
            )
        })
        .collect();
    let expected: BTreeSet<_> = targets
        .iter()
        .map(|target| (target.file.as_str(), target.start_line))
        .collect();
    assert_eq!(row["fanout"], expected.len(), "{caller} manifest fanout");
    assert_eq!(actual, expected, "{caller} manifest targets");
}

#[test]
fn direct_interface_manifest_includes_promotions() {
    check_dispatch(
        "Interface",
        "interface_dispatch",
        &["Base", "Direct"],
        false,
    );
}

#[test]
fn concrete_forwarding_manifest_keeps_declared_targets() {
    check_dispatch("Forward", "embedded_interface_dispatch", &["Direct"], false);
}

#[test]
fn carried_interface_fallback_and_manifest_include_promotions() {
    check_dispatch("Carried", "interface_dispatch", &["Base", "Direct"], true);
}

#[test]
fn concrete_forwarding_fallback_and_manifest_keep_declared_targets() {
    check_dispatch(
        "ForwardFallback",
        "embedded_interface_dispatch",
        &["Direct"],
        true,
    );
}

#[test]
fn inherited_interface_method_competes_at_the_embed_depth() {
    let graph = load_graph(&fixture("selector"));
    check(&graph, "EqualDepth", "Do", &[]);
    check(&graph, "EqualDepth", "Clash", &[]);
}

#[test]
fn ambiguous_paths_to_one_body_leave_a_sibling_promotion() {
    let graph = load_graph(&fixture("selector"));
    check(&graph, "Diamond", "Stable", &["StableBody"]);
    check(&graph, "Diamond", "DiamondTag", &["DiamondOwner"]);
}

#[test]
fn varying_body_suppresses_a_stable_sibling_promotion() {
    let graph = load_graph(&fixture("selector"));
    check(&graph, "Varying", "Always", &[]);
    check(&graph, "VaryingControl", "Always", &["AlwaysBody"]);
}
