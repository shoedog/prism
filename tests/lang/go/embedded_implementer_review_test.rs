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
fn concrete_forwarding_manifest_includes_promotions() {
    check_dispatch(
        "Forward",
        "embedded_interface_dispatch",
        &["Base", "Direct"],
        false,
    );
}

#[test]
fn carried_interface_fallback_and_manifest_include_promotions() {
    check_dispatch("Carried", "interface_dispatch", &["Base", "Direct"], true);
}

#[test]
fn concrete_forwarding_fallback_and_manifest_include_promotions() {
    check_dispatch(
        "ForwardFallback",
        "embedded_interface_dispatch",
        &["Base", "Direct"],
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

/// Check the declaring file and line as well as the owner and confidence checked by `check`.
fn check_marked_array_target(
    graph: &CallGraph,
    root: &Path,
    caller: &str,
    method: &str,
    owner: &str,
    file: &str,
) {
    let marker = format!("// target of {caller}");
    let source = std::fs::read_to_string(root.join(file)).unwrap();
    let lines: Vec<_> = source
        .lines()
        .enumerate()
        .filter_map(|(line, text)| text.trim_end().ends_with(&marker).then_some(line + 1))
        .collect();
    assert_eq!(lines.len(), 1, "{caller} target marker");
    let (_, targets) = check(graph, caller, method, &[owner]);
    assert_eq!(
        (targets[0].file.as_str(), targets[0].start_line),
        (file, lines[0])
    );
}

#[test]
fn patch_1177_array_constants_use_the_declaration_namespace() {
    let root = fixture("array_rules");
    let graph = load_graph(&root);
    check_marked_array_target(
        &graph,
        &root,
        "UseCompound",
        "Compound",
        "LocalCompound",
        "suppliers.go",
    );
    check_marked_array_target(
        &graph,
        &root,
        "UseImported",
        "Imported",
        "Qualified",
        "suppliers.go",
    );
    check(&graph, "UseOffset", "Offset", &[]);
}

#[test]
fn patch_1177_external_constants_require_explicit_import_names() {
    let root = fixture("array_rules");
    let graph = load_graph(&root);
    check(&graph, "UsePlainExternal", "PlainExternal", &[]);
    check_marked_array_target(
        &graph,
        &root,
        "UseNamedExternal",
        "NamedExternal",
        "External",
        "suppliers.go",
    );
}

#[test]
fn patch_1177_array_constant_needs_one_import_binding() {
    let root = fixture("array_import_names");
    let graph = load_graph(&root);
    check_marked_array_target(
        &graph,
        &root,
        "UseImportNames",
        "Size",
        "Good",
        "requirements.go",
    );
    check_marked_array_target(
        &graph,
        &root,
        "UseDotConflict",
        "Width",
        "NoDot",
        "requirements.go",
    );
    check_marked_array_target(
        &graph,
        &root,
        "UseDefaultSet",
        "Imported",
        "KnownDefault",
        "default.go",
    );
}

#[test]
fn patch_1177_invalid_receiver_declarations_do_not_supply_promoted_methods() {
    let root = fixture("array_import_names");
    let graph = load_graph(&root);
    check_marked_array_target(
        &graph,
        &root,
        "UseMethodPair",
        "Select",
        "Clean",
        "invalid_selectors.go",
    );
    check(&graph, "UseConflictingSelector", "Select", &[]);
    check_marked_array_target(
        &graph,
        &root,
        "UseAliasedMethod",
        "WithAlias",
        "KnownSignature",
        "invalid_selectors.go",
    );
}

#[test]
fn patch_1177_external_test_package_has_its_own_constants() {
    let root = fixture("array_rules");
    let graph = load_graph(&root);
    check_marked_array_target(
        &graph,
        &root,
        "UseExternalTest",
        "Width",
        "TestBase",
        "external_test.go",
    );
}

#[test]
fn patch_1177_array_literals_match_inside_composite_types() {
    let root = fixture("array_rules");
    let graph = load_graph(&root);
    check_marked_array_target(
        &graph,
        &root,
        "UseLiteralShapes",
        "Shapes",
        "Literals",
        "literals.go",
    );
}

#[test]
fn patch_1177_alias_array_provenance_accounts_for_every_build_variant() {
    let root = fixture("array_rules");
    let graph = load_graph(&root);
    check_marked_array_target(
        &graph,
        &root,
        "UseStableAlias",
        "Stable",
        "StableAlias",
        "aliases.go",
    );
    check(&graph, "UseVariantAlias", "Variant", &[]);
}
