use super::*;
use crate::ast::ParsedFile;
use crate::languages::Language;

fn graph(files: &[(&str, &str)]) -> CallGraph {
    CallGraph::build(
        &files
            .iter()
            .map(|&(path, source)| {
                (
                    path.to_owned(),
                    ParsedFile::parse(path, source, Language::Go).unwrap(),
                )
            })
            .collect(),
    )
}

fn owner(name: &str) -> GoOwnerIdentity {
    GoOwnerIdentity {
        package_dir: "p".to_owned(),
        package_clause: "p".to_owned(),
        name: name.to_owned(),
    }
}

#[test]
fn an_unread_body_differs_from_a_disproved_signature_or_private_name() {
    let mut graph = graph(&[(
        "p/use.go",
        "package p\ntype A struct{}\nfunc (A) m(int) {}\n",
    )]);
    let declaring = owner("A");
    let target = graph.go_method_declarations[&declaring]
        .first()
        .unwrap()
        .function_id
        .clone();
    let required = Requirement {
        owner: owner("Interface"),
        file: "p/use.go".to_owned(),
        name: "m".to_owned(),
        signature: "(int)()".to_owned(),
        alias_array_length: false,
    };
    let wrong = Requirement {
        signature: "(string)()".to_owned(),
        ..required.clone()
    };
    let foreign = GoOwnerIdentity {
        package_dir: "q".to_owned(),
        ..owner("Interface")
    };
    let check = |graph: &CallGraph, namespace: &GoOwnerIdentity, requirement: &Requirement| {
        graph.go_assertion_admits(
            &AssertionSearch {
                graph,
                caller: "p/use.go",
                namespace,
                name: "m",
                required: &[requirement],
            },
            &declaring,
            &target,
        )
    };
    assert_eq!(
        check(&graph, &required.owner, &required),
        AssertionVerdict::Proven
    );
    assert_eq!(
        check(&graph, &foreign, &required),
        AssertionVerdict::Disproven
    );
    assert_eq!(
        check(&graph, &required.owner, &wrong),
        AssertionVerdict::Disproven
    );
    graph.go_method_declarations.remove(&declaring);
    assert_eq!(
        check(&graph, &required.owner, &required),
        AssertionVerdict::Unknown
    );
}

#[test]
fn shape_and_build_limits_leave_the_body_unknown() {
    let mut source = "package p\ntype T0 struct{}\nfunc (T0) M() {}\n".to_owned();
    for depth in 1..=257 {
        source.push_str(&format!("type T{depth} struct {{ T{} }}\n", depth - 1));
    }
    let graph = graph(&[
        ("p/base.go", &source),
        (
            "p/tagged.go",
            "//go:build a && b && c && d && e && f && g && h && i\n\npackage p\ntype Tagged struct{}\nfunc (Tagged) M() {}\n",
        ),
    ]);
    let root = owner("T0");
    let too_deep = owner("T257");
    let tagged = owner("Tagged");
    let target = |declaring: &GoOwnerIdentity| {
        &graph.go_method_declarations[declaring]
            .first()
            .unwrap()
            .function_id
    };
    let search = AssertionSearch {
        graph: &graph,
        caller: "p/base.go",
        namespace: &root,
        name: "M",
        required: &[],
    };
    assert_eq!(search.prove(&root, target(&root)), AssertionVerdict::Proven);
    assert_eq!(
        search.prove(&too_deep, target(&root)),
        AssertionVerdict::Unknown
    );
    assert_eq!(
        search.prove(&tagged, target(&tagged)),
        AssertionVerdict::Unknown
    );
    let selector = Selector {
        graph: &graph,
        caller: "p/base.go",
        build: None,
    };
    assert!(matches!(
        selector.select(&too_deep, &root, "M", true, false),
        Selection::Unread(None)
    ));
}

#[test]
fn a_selector_keeps_uncertainty_at_an_unread_depth() {
    let mut graph = graph(&[
        (
            "p/base.go",
            "package p\nimport \"io\"\ntype A struct{}\nfunc (A) M() {}\ntype B struct{}\nfunc (B) M() {}\ntype Unread interface { io.Closer }\ntype Outer struct { A; B; Unread }\ntype Carrier struct{}",
        ),
        ("p/variant_linux.go", "package p\ntype Variant struct{ A }\ntype Linux struct { A }"),
        ("p/variant_windows.go", "package p\ntype Variant struct{ B }"),
    ]);
    fn choose<'a>(graph: &'a CallGraph, name: &str) -> Selection<'a> {
        Selector {
            graph,
            caller: "p/base.go",
            build: None,
        }
        .select(&owner(name), &owner("A"), "M", true, false)
    }
    assert!(matches!(choose(&graph, "A"), Selection::Method(_)));
    assert!(matches!(choose(&graph, "Missing"), Selection::Unread(None)));
    assert!(matches!(choose(&graph, "Outer"), Selection::Unread(None)));
    assert!(matches!(choose(&graph, "Variant"), Selection::Unread(None)));
    assert!(matches!(choose(&graph, "Linux"), Selection::Unread(None)));

    // A partial shape is insufficient even when the receiving type is present.
    let carrier = owner("Carrier");
    for shape in [owner("Variant"), owner("Linux")] {
        graph
            .go_declaration_kind_index
            .get_mut(&carrier)
            .unwrap()
            .underlying_struct = Some(shape);
        assert!(matches!(choose(&graph, "Carrier"), Selection::Unread(None)));
    }
}

#[test]
fn an_array_alias_without_bound_identity_cannot_supply_a_requirement() {
    let graph = graph(&[(
        "p/base.go",
        "package p\nconst Length = 2\ntype A struct{}\nfunc (A) M([Length]int) {}",
    )]);
    let declaring = owner("A");
    let method = graph.go_method_declarations[&declaring].first().unwrap();
    let requirement = Requirement {
        owner: declaring,
        file: "p/base.go".to_owned(),
        name: "M".to_owned(),
        signature: method.signature.clone().unwrap(),
        alias_array_length: true,
    };
    let read = Requirement {
        alias_array_length: false,
        ..requirement.clone()
    };
    assert_eq!(
        graph.go_assertion_method_supplies(method, &read),
        Some(true)
    );
    assert_eq!(
        graph.go_assertion_method_supplies(method, &requirement),
        None
    );
    assert_eq!(
        graph.go_assertion_interface_supplies(&requirement, &read),
        None
    );
}
