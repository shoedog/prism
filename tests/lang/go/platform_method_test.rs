use super::test_support::load_graph;
use prism::resolution::{ResolutionConfidence, ResolutionKind};
use std::collections::BTreeSet;
use std::path::Path;

#[test]
fn platform_method_sets() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/go_platform_methods");
    let mut failures = Vec::new();
    for row in include_str!("../../fixtures/go_platform_methods/expected.tsv").lines() {
        if row.starts_with('#') {
            continue;
        }
        let (package, rows) = row.split_once('\t').unwrap();
        let graph = load_graph(&root.join(package));
        for spec in rows.split("; ") {
            let (call, targets) = spec.split_once(" = ").unwrap();
            let (file, call) = call.split_once(':').unwrap();
            let (line, name) = call.split_once(' ').unwrap();
            let line = line.parse::<usize>().unwrap();
            let sites: Vec<_> = graph
                .calls
                .values()
                .flatten()
                .filter(|site| {
                    site.caller.file == file && site.line == line && site.callee_name == name
                })
                .collect();
            assert_eq!(sites.len(), 1, "{package}/{file}:{line} {name}");
            let outcome = graph.resolve_call_site_full(sites[0]);
            let mut actual = BTreeSet::new();
            for hit in outcome.resolved {
                if hit.confidence != ResolutionConfidence::Exact
                    || hit.kind != ResolutionKind::InterfaceDispatch
                {
                    failures.push(format!("{package}/{file}:{line} unexpected grade: {hit:?}"));
                }
                actual.insert(format!("{}:{}", hit.target.file, hit.target.start_line));
            }
            let expected = targets
                .split_whitespace()
                .filter(|target| *target != "-")
                .map(str::to_owned)
                .collect();
            if actual != expected {
                failures.push(format!(
                    "{package}/{file}:{line} {name}: expected {expected:?}, got {actual:?}"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn call_targets(rows: &[(&str, &str)], caller: &str, name: &str) -> BTreeSet<(String, usize)> {
    let graph = super::test_support::build_go(rows);
    let site = graph
        .calls
        .values()
        .flatten()
        .find(|site| site.caller.name == caller && site.callee_name == name)
        .unwrap();
    graph
        .resolve_call_site_full(site)
        .resolved
        .into_iter()
        .map(|hit| {
            assert_eq!(hit.confidence, ResolutionConfidence::Exact);
            assert_eq!(hit.kind, ResolutionKind::InterfaceDispatch);
            (hit.target.file.clone(), hit.target.start_line)
        })
        .collect()
}

#[test]
fn platform_tag_overflow_uses_only_previous_suppliers() {
    let rows = [
        ("a.go", "package p\ntype I interface{ Do(); Name() string }\ntype T struct{}\ntype Q struct{}\nfunc Call(i I) { i.Do() }"),
        ("one.go", "//go:build !t1 && !t2 && !t3 && !t4 && !t5\n\npackage p\nfunc (T) Do() {}\nfunc (Q) Do() {}"),
        ("two.go", "//go:build !t6 && !t7 && !t8 && !t9\n\npackage p\nfunc (T) Name() string { return \"\" }"),
        ("q_linux.go", "//go:build !t6 && !t7 && !t8 && !t9\n\npackage p\nfunc (Q) Name() string { return \"\" }"),
        ("q_windows.go", "//go:build !t6 && !t7 && !t8 && !t9\n\npackage p\nfunc (Q) Name() string { return \"\" }"),
    ];
    assert_eq!(
        call_targets(&rows, "Call", "Do"),
        BTreeSet::from([("one.go".into(), 4)])
    );
}

#[test]
fn platform_caller_file_method_shadows_promotion_before_build_join() {
    let rows = [
        ("a.go", "package p\ntype I interface{ M(); N() }\ntype E struct{}"),
        ("t.go", "//go:build !t1 && !t2 && !t3 && !t4 && !t5 && !t6 && !t7\n\npackage p\ntype T struct{ E }"),
        ("e_m.go", "//go:build !t1 && !t2 && !t3 && !t4 && !t5 && !t6 && !t7\n\npackage p\nfunc (E) M() {}"),
        ("n_linux.go", "//go:build !t8\n\npackage p\nfunc (T) N() {}"),
        ("n_windows.go", "//go:build !t8\n\npackage p\nfunc (T) N() {}"),
        ("caller_test.go", "//go:build !t0\n\npackage p\nfunc (T) M() {}\nfunc Call(i I) { i.M() }"),
    ];
    assert_eq!(
        call_targets(&rows, "Call", "M"),
        BTreeSet::from([("caller_test.go".into(), 4)])
    );
}

#[test]
fn platform_asserted_operand_must_exist_with_the_target_body() {
    let source = "package p\ntype Operand interface{ Ready() }\ntype Asserted interface{ Do() string }\ntype G struct{}\nfunc (G) Ready() {}\nfunc (G) Do() string { return \"shared\" }\ntype T struct{}\nvar _ Asserted = T{}\nfunc Call(o Operand) string { return o.(Asserted).Do() }\nfunc Live() string { return Call(G{}) }";
    let linux = "package p\nfunc (T) Do() string { return \"linux\" }";
    let windows = "package p\nfunc (T) Do() string { return \"windows\" }\nfunc (T) Ready() {}\nfunc OnWindows() string { return Call(T{}) }";
    let other =
        "//go:build !linux && !windows\n\npackage p\nfunc (T) Do() string { return \"other\" }";
    let ready_everywhere = format!("{source}\nfunc (T) Ready() {{}}");
    let unconstrained = format!(
        "{ready_everywhere}\n{linux_body}",
        linux_body = linux.lines().nth(1).unwrap()
    );
    let shared = ("a.go".into(), 6);
    let win = ("t_windows.go".into(), 2);
    let control = call_targets(&[("a.go", &unconstrained)], "Call", "Do");
    assert_eq!(
        control,
        BTreeSet::from([shared.clone(), ("a.go".into(), 12)])
    );
    let all = call_targets(
        &[
            ("a.go", &ready_everywhere),
            ("t_linux.go", linux),
            (
                "t_windows.go",
                "package p\nfunc (T) Do() string { return \"windows\" }",
            ),
            ("t_other.go", other),
        ],
        "Call",
        "Do",
    );
    assert_eq!(
        all,
        BTreeSet::from([
            shared.clone(),
            win.clone(),
            ("t_linux.go".into(), 2),
            ("t_other.go".into(), 4)
        ])
    );
    let restricted = call_targets(
        &[
            ("a.go", source),
            ("t_linux.go", linux),
            ("t_windows.go", windows),
            ("t_other.go", other),
        ],
        "Call",
        "Do",
    );
    assert_eq!(restricted, BTreeSet::from([shared, win]));
}

#[test]
fn platform_asserted_operand_keeps_sonnet_promoted_supplier() {
    let rows = [
        ("a.go", "package p\ntype Op interface{ Ready() }\ntype Asserted interface{ Do() }\nfunc Call(o Op) { o.(Asserted).Do() }"),
        ("g.go", "package p\ntype Helper struct{}\nfunc (Helper) Ready() {}\ntype G struct{ Helper }"),
        ("do_linux.go", "package p\nfunc (G) Do() {}\nvar _ interface{ Op; Asserted } = G{}"),
        ("ready_windows.go", "package p\nfunc (G) Ready() {}"),
    ];
    assert_eq!(
        call_targets(&rows, "Call", "Do"),
        BTreeSet::from([("do_linux.go".into(), 2)])
    );
}

#[test]
fn platform_asserted_operand_keeps_embedded_interface_supplier() {
    let rows = [
        ("a.go", "package p\ntype Op interface{ Ready() }\ntype Asserted interface{ Do() }\nfunc Call(o Op) { o.(Asserted).Do() }"),
        ("g.go", "package p\ntype G struct{ Op }"),
        ("do_linux.go", "package p\nfunc (G) Do() {}\nvar _ interface{ Op; Asserted } = G{}"),
        ("ready_windows.go", "package p\nfunc (G) Ready() {}"),
    ];
    assert_eq!(
        call_targets(&rows, "Call", "Do"),
        BTreeSet::from([("do_linux.go".into(), 2)])
    );
}

#[test]
fn platform_asserted_operand_keeps_helium_promoted_supplier() {
    let rows = [
        ("p/iface.go", "package p\ntype Op interface{ F() }\ntype T interface{ M() }\ntype E struct{}\nfunc (E) F() {}"),
        ("p/d.go", "package p\ntype D struct{ E }"),
        ("p/d_linux.go", "//go:build linux\n\npackage p\nfunc (D) M() {}\nvar _ interface{ Op; T } = D{}"),
        ("p/d_windows.go", "//go:build windows\n\npackage p\nfunc (D) F() {}"),
        ("p/caller.go", "package p\nfunc use(x Op) { x.(T).M() }"),
    ];
    assert_eq!(
        call_targets(&rows, "use", "M"),
        BTreeSet::from([("p/d_linux.go".into(), 4)])
    );
}

#[test]
fn platform_asserted_operand_keeps_helium_private_supplier() {
    let rows = [
        ("p/iface.go", "package p\ntype Op interface{ m() }\ntype T interface{ M() }\ntype Base struct{}\nfunc (Base) m() {}"),
        ("q/d.go", "package q\nimport \"example/p\"\ntype D struct{ p.Base }"),
        ("q/d_linux.go", "//go:build linux\n\npackage q\nimport \"example/p\"\nfunc (D) M() {}\nvar _ interface{ p.Op; p.T } = D{}"),
        ("q/d_windows.go", "//go:build windows\n\npackage q\nfunc (D) m() {}"),
        ("p/caller.go", "package p\nfunc use(x Op) { x.(T).M() }"),
    ];
    assert_eq!(
        call_targets(&rows, "use", "M"),
        BTreeSet::from([("q/d_linux.go".into(), 5)])
    );
}

fn assert_platform_private_operand(receiver: &str, shared_embed: &str, value: &str) {
    let caller = format!("package demo\nimport \"example/token\"\ntype Asserted interface{{ Do() string }}\ntype G struct{{ {shared_embed}token.Token }}\nfunc (G) Do() string {{ return \"shared\" }}\ntype T struct{{ token.Token }}\nfunc Call(o token.Operand) string {{ return o.(Asserted).Do() }}\nfunc Live() string {{ return Call(G{{}}) }}");
    let token = format!("package token\ntype Operand interface{{ ready() }}\ntype Token struct{{}}\nfunc ({receiver}Token) ready() {{}}");
    let linux = format!("package demo\nimport \"example/token\"\nfunc ({receiver}T) ready() {{}}\nvar _ token.Operand = {value}\nvar _ interface{{ ready() }} = {value}");
    let windows = format!("package demo\nimport \"example/token\"\nfunc ({receiver}T) Do() string {{ return \"windows\" }}\nvar _ Asserted = {value}\nvar _ token.Operand = {value}\nfunc OnWindows() string {{ return Call({value}) }}");
    let rows = [
        ("a.go", caller.as_str()),
        ("token/token.go", token.as_str()),
        ("method_linux.go", linux.as_str()),
        ("body_windows.go", windows.as_str()),
    ];
    assert_eq!(
        call_targets(&rows, "Call", "Do"),
        BTreeSet::from([("a.go".into(), 5), ("body_windows.go".into(), 3)])
    );
}

#[test]
fn platform_asserted_operand_keeps_sol_private_value_supplier() {
    assert_platform_private_operand("", "", "T{}");
}

#[test]
fn platform_asserted_operand_keeps_sol_private_pointer_supplier() {
    assert_platform_private_operand("*", "*", "&T{}");
}

#[test]
fn platform_asserted_operand_keeps_shadowed_predeclared_type_supplier() {
    let rows = [
        ("a.go", "package p\ntype Op interface{ Ready() }\ntype Asserted interface{ Do() }\nfunc Call(o Op) { o.(Asserted).Do() }"),
        ("g.go", "package p\ntype Helper struct{}\nfunc (Helper) Ready() {}\ntype int struct{ Helper }\ntype G int"),
        ("do_linux.go", "package p\nfunc (G) Do() {}\nvar _ interface{ Op; Asserted } = G{}\nfunc Live() { Call(G{}) }"),
        ("ready_windows.go", "package p\nfunc (G) Ready() {}"),
    ];
    assert_eq!(
        call_targets(&rows, "Call", "Do"),
        BTreeSet::from([("do_linux.go".into(), 2)])
    );
}

#[test]
fn platform_asserted_operand_keeps_dot_imported_type_supplier() {
    let rows = [
        ("foreign/types.go", "package foreign\n\ntype Helper struct{}\nfunc (Helper) Ready() {}\ntype Scalar struct{ Helper }"),
        ("p/a.go", "package p\n\ntype Op interface{ Ready() }\ntype Asserted interface{ Do() }\nfunc Call(o Op) { o.(Asserted).Do() }"),
        ("p/g.go", "//go:build !local\n\npackage p\n\nimport . \"example/foreign\"\n\ntype G Scalar"),
        ("p/scalar.go", "//go:build local\n\npackage p\n\ntype Scalar int"),
        ("p/do_linux.go", "//go:build !local\n\npackage p\n\nfunc (G) Do() {}\nvar _ interface{ Op; Asserted } = G{}\nfunc Live() { Call(G{}) }"),
        ("p/ready_windows.go", "//go:build !local\n\npackage p\n\nfunc (G) Ready() {}"),
    ];
    assert_eq!(
        call_targets(&rows, "Call", "Do"),
        BTreeSet::from([("p/do_linux.go".into(), 5)])
    );
}

#[test]
fn platform_asserted_operand_uses_names_for_defined_scalar() {
    let rows = [
        ("a.go", "package p\ntype Op interface{ Ready() }\ntype Asserted interface{ Do() }\ntype G struct{}\nfunc (G) Ready() {}\nfunc (G) Do() {}\ntype T int\nfunc Call(o Op) { o.(Asserted).Do() }\nfunc Live() { Call(G{}) }"),
        ("do_linux.go", "package p\nfunc (T) Do() {}"),
        ("do_windows.go", "package p\nfunc (T) Do() {}\nfunc (T) Ready() {}\nfunc OnWindows() { Call(T(0)) }"),
    ];
    assert_eq!(
        call_targets(&rows, "Call", "Do"),
        BTreeSet::from([
            ("a.go".into(), 6),
            ("do_linux.go".into(), 2),
            ("do_windows.go".into(), 2),
        ])
    );
}
