use prism::call_graph::{CallGraph, CallSite};
use prism::resolution::{DropReason, ResolutionKind};
use std::collections::BTreeSet;

fn build_go(sources: &[(&str, &str)]) -> CallGraph {
    super::test_support::build_go(sources)
}

fn site<'a>(cg: &'a CallGraph, caller: &str, method: &str) -> &'a CallSite {
    cg.calls
        .values()
        .flatten()
        .find(|site| site.caller.name == caller && site.callee_name == method)
        .unwrap_or_else(|| panic!("missing {caller}->{method}"))
}

fn resolved_files(cg: &CallGraph, call: &CallSite) -> BTreeSet<String> {
    cg.resolve_call_site_full(call)
        .resolved
        .iter()
        .map(|resolved| resolved.target.file.clone())
        .collect()
}

fn manifest_route(cg: &CallGraph, caller_file: &str, line: usize) -> String {
    prism::navigation::queries::interface_dispatch_manifest(cg)["sites"]
        .as_array()
        .expect("manifest sites")
        .iter()
        .find(|entry| entry["file"] == caller_file && entry["line"] == line)
        .unwrap_or_else(|| panic!("missing manifest site {caller_file}:{line}"))["dispatch_route"]
        .as_str()
        .expect("dispatch route")
        .to_string()
}

fn manifest_has_site(cg: &CallGraph, caller_file: &str, line: usize) -> bool {
    prism::navigation::queries::interface_dispatch_manifest(cg)["sites"]
        .as_array()
        .expect("manifest sites")
        .iter()
        .any(|entry| entry["file"] == caller_file && entry["line"] == line)
}

fn rebinding_fixture() -> CallGraph {
    build_go(&[
        (
            "p/types.go",
            "package p\n\
             type I interface{ M() }\n\
             type Good struct{}\n\
             func (Good) M() {}\n\
             func retain() { _ = Good{} }\n",
        ),
        (
            "q/types.go",
            "package q\n\
             type Outer struct{}\n\
             func (Outer) M() {}\n\
             type Narrow struct{}\n\
             func (Narrow) M() {}\n",
        ),
        (
            "app/use.go",
            "package app\n\
             import (p \"example/p\"; q \"example/q\")\n\
             func typeSwitchConcrete(x q.Outer) {\n\
               switch x := any(x).(type) {\n\
               case q.Narrow:\n\
                 x.M()\n\
               }\n\
             }\n\
             func typeSwitchInterface(x p.I) {\n\
               switch x := x.(type) {\n\
               case q.Narrow:\n\
                 x.M()\n\
               }\n\
             }\n\
             func shortRebind(x q.Outer) {\n\
               {\n\
                 x := q.Narrow{}\n\
                 x.M()\n\
               }\n\
             }\n\
             func rangeRebind(x q.Outer) {\n\
               for _, x := range []q.Narrow{{}} {\n\
                 x.M()\n\
               }\n\
             }\n\
             func singleConcrete(x q.Outer) { x.M() }\n\
             func singleInterface(x p.I) { x.M() }\n",
        ),
    ])
}

/// The inner `x` is another variable. Its own declaration gives it a type or gives none; the type
/// of the outer `x` is never taken.
#[test]
fn a_rebound_receiver_has_the_type_of_its_own_declaration() {
    let cg = rebinding_fixture();
    let call = site(&cg, "shortRebind", "M");
    assert!(!call.receiver_local_type_shadowed, "{call:?}");
    assert_eq!(call.receiver_type.as_deref(), Some("q.Narrow"), "{call:?}");
    let outcome = cg.resolve_call_site_full(call);
    let narrow = outcome.resolved.iter().map(|edge| edge.target.start_line);
    assert_eq!(narrow.collect::<Vec<_>>(), [5], "{outcome:?}");
    assert_eq!(manifest_route(&cg, "app/use.go", 18), "concrete_direct");

    for (caller, line) in [
        ("typeSwitchConcrete", 6),
        ("typeSwitchInterface", 12),
        ("rangeRebind", 23),
    ] {
        let call = site(&cg, caller, "M");
        assert!(!call.receiver_local_type_shadowed, "{caller}: {call:?}");
        assert_eq!(call.receiver_type, None, "{caller}: {call:?}");
        assert!(call.receiver_owner_identity.is_none(), "{caller}: {call:?}");
        let outcome = cg.resolve_call_site_full(call);
        assert!(outcome.resolved.is_empty(), "{caller}: {outcome:?}");
        assert_eq!(outcome.drop, Some(DropReason::MultiOwnerCollision));
        assert_eq!(outcome.telemetry.go_concrete_receiver_direct, 0);
        assert_eq!(
            outcome.telemetry.go_unproven_receiver_bare_fallback_sites,
            0
        );
        assert!(!manifest_has_site(&cg, "app/use.go", line));
    }
}

#[test]
fn single_receiver_bindings_keep_r1_and_r2_routes() {
    let cg = rebinding_fixture();
    let concrete = site(&cg, "singleConcrete", "M");
    let concrete_outcome = cg.resolve_call_site_full(concrete);
    assert_eq!(
        resolved_files(&cg, concrete),
        BTreeSet::from(["q/types.go".into()])
    );
    assert_eq!(concrete_outcome.telemetry.go_concrete_receiver_direct, 1);
    assert_eq!(manifest_route(&cg, "app/use.go", 26), "concrete_direct");

    let interface = site(&cg, "singleInterface", "M");
    let interface_outcome = cg.resolve_call_site_full(interface);
    assert_eq!(
        resolved_files(&cg, interface),
        BTreeSet::from(["p/types.go".into(), "q/types.go".into()])
    );
    assert!(interface_outcome
        .resolved
        .iter()
        .all(|resolved| resolved.kind == ResolutionKind::InterfaceDispatch));
    assert_eq!(manifest_route(&cg, "app/use.go", 27), "interface_dispatch");
}
