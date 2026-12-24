use prism::call_graph::{CallGraph, CallSite};
use prism::resolution::{DropReason, ResolutionKind};
use std::collections::BTreeSet;

fn build_go(sources: &[(&str, &str)]) -> CallGraph {
    super::test_support::build_go(sources)
}

fn fixture() -> CallGraph {
    build_go(&[
        (
            "p/types.go",
            "package p\n\
             type C interface{ M() }\n\
             type Wrong struct{}\n\
             func (*Wrong) M() {}\n\
             func retain() { _ = &Wrong{} }\n",
        ),
        (
            "q/types.go",
            "package q\n\
             type C struct{}\n\
             func (*C) M() {}\n\
             type D struct{}\n\
             func (*D) M() {}\n\
             func Reset(x *C) (*C, error) { return x, nil }\n\
             func Different() (*D, error) { return &D{}, nil }\n",
        ),
        (
            "app/use.go",
            "package app\n\
             import (p \"example/p\"; q \"example/q\")\n\
             func sameScope(x *q.C) {\n\
               x, err := q.Reset(x)\n\
               _ = err\n\
               x.M()\n\
             }\n\
             func differentType(x *q.C) {\n\
               x, err := q.Different()\n\
               _ = err\n\
               x.M()\n\
             }\n\
             func nestedShadow(x *q.C) {\n\
               {\n\
                 x := &q.C{}\n\
                 x.M()\n\
               }\n\
             }\n\
             func nestedReuse() {\n\
               {\n\
                 x := &q.C{}\n\
                 x, err := q.Reset(x)\n\
                 _ = err\n\
                 x.M()\n\
               }\n\
             }\n\
             func ifInitializerShadow(x *q.C) {\n\
               if x, err := q.Reset(x); err == nil {\n\
                 x.M()\n\
               }\n\
             }\n\
             func unrelatedSiblingScope() {\n\
               { x := &q.C{}; _ = x }\n\
               f := func(x p.C) { x.M() }\n\
               _ = f\n\
             }\n\
             type LocalI interface{ N() }\n\
             type LocalImpl struct{}\n\
             func (*LocalImpl) N() {}\n\
             func resetInterface(x LocalI) (LocalI, error) { return x, nil }\n\
             func interfaceReuse(x LocalI) {\n\
               x, err := resetInterface(x)\n\
               _ = err\n\
               x.N()\n\
             }\n",
        ),
    ])
}

fn site<'a>(cg: &'a CallGraph, caller: &str) -> &'a CallSite {
    site_named(cg, caller, "M")
}

fn site_named<'a>(cg: &'a CallGraph, caller: &str, callee: &str) -> &'a CallSite {
    cg.calls
        .values()
        .flatten()
        .find(|site| site.caller.name == caller && site.callee_name == callee)
        .unwrap_or_else(|| panic!("missing {caller}->{callee}"))
}

fn manifest_route(cg: &CallGraph, call: &CallSite) -> String {
    prism::navigation::queries::interface_dispatch_manifest(cg)["sites"]
        .as_array()
        .expect("manifest sites")
        .iter()
        .find(|entry| entry["file"] == call.caller.file && entry["line"] == call.line)
        .unwrap_or_else(|| panic!("missing manifest site {}:{}", call.caller.file, call.line))
        ["dispatch_route"]
        .as_str()
        .expect("dispatch route")
        .to_string()
}

fn manifest_has_site(cg: &CallGraph, call: &CallSite) -> bool {
    prism::navigation::queries::interface_dispatch_manifest(cg)["sites"]
        .as_array()
        .expect("manifest sites")
        .iter()
        .any(|entry| entry["file"] == call.caller.file && entry["line"] == call.line)
}

fn resolved_files(cg: &CallGraph, call: &CallSite) -> BTreeSet<String> {
    cg.resolve_call_site_full(call)
        .resolved
        .iter()
        .map(|resolved| resolved.target.file.clone())
        .collect()
}

#[test]
fn same_scope_multi_name_short_declarations_reuse_the_receiver_binding() {
    let cg = fixture();
    for caller in ["sameScope", "nestedReuse"] {
        let call = site(&cg, caller);
        let outcome = cg.resolve_call_site_full(call);
        assert!(!call.receiver_local_type_shadowed, "{caller}: {call:?}");
        assert_eq!(
            resolved_files(&cg, call),
            BTreeSet::from(["q/types.go".into()]),
            "{caller}: {call:?} {outcome:?}"
        );
        assert_eq!(outcome.telemetry.go_concrete_receiver_direct, 1);
        assert_eq!(manifest_route(&cg, call), "concrete_direct");
    }
}

/// `nestedShadow` and `ifInitializerShadow` declare another `x`, which has the type of its own
/// right side. `differentType` assigns to the parameter (Go rejects the type): it keeps `*q.C`.
#[test]
fn a_shadowing_local_has_the_type_of_its_own_declaration() {
    let cg = fixture();
    for caller in ["differentType", "nestedShadow", "ifInitializerShadow"] {
        let call = site(&cg, caller);
        let outcome = cg.resolve_call_site_full(call);
        assert!(!call.receiver_local_type_shadowed, "{caller}: {call:?}");
        let owner = call.receiver_owner_identity.as_ref().expect(caller);
        assert_eq!((&*owner.package_dir, &*owner.name), ("q", "C"), "{caller}");
        let found = outcome.resolved.iter();
        let found = found.map(|edge| (&*edge.target.file, edge.target.start_line));
        assert_eq!(found.collect::<Vec<_>>(), [("q/types.go", 3)], "{caller}");
        assert_eq!(manifest_route(&cg, call), "concrete_direct");
    }
}

#[test]
fn unrelated_sibling_scope_does_not_poison_a_function_literal_parameter() {
    let cg = fixture();
    let call = site(&cg, "unrelatedSiblingScope");
    let outcome = cg.resolve_call_site_full(call);
    assert_eq!(call.receiver_type.as_deref(), Some("p.C"), "{call:?}");
    let owner = call
        .receiver_owner_identity
        .as_ref()
        .unwrap_or_else(|| panic!("missing owner: {call:?}"));
    assert_eq!(
        (
            owner.package_dir.as_str(),
            owner.package_clause.as_str(),
            owner.name.as_str()
        ),
        ("p", "p", "C")
    );
    assert!(!call.receiver_local_type_shadowed, "{call:?}");
    assert_eq!(outcome.telemetry.go_concrete_receiver_direct, 0);
    assert!(
        outcome
            .resolved
            .iter()
            .all(|resolved| resolved.kind == ResolutionKind::InterfaceDispatch),
        "{outcome:?}"
    );
    assert_eq!(
        resolved_files(&cg, call),
        BTreeSet::from(["p/types.go".into(), "q/types.go".into()])
    );
    assert_eq!(manifest_route(&cg, call), "interface_dispatch");
}

#[test]
fn a_reused_interface_parameter_keeps_its_interface() {
    let cg = fixture();
    let call = site_named(&cg, "interfaceReuse", "N");
    let outcome = cg.resolve_call_site_full(call);
    assert!(!call.receiver_local_type_shadowed, "{call:?}");
    assert_eq!(call.receiver_type.as_deref(), Some("LocalI"), "{call:?}");
    assert_eq!(outcome.telemetry.go_concrete_receiver_direct, 0);
    assert_eq!(outcome.resolved.len(), 1, "{outcome:?}");
    assert!(
        outcome
            .resolved
            .iter()
            .all(|resolved| resolved.kind == ResolutionKind::InterfaceDispatch),
        "{outcome:?}"
    );
}
