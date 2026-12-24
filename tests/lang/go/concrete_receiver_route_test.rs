use prism::call_graph::{CallGraph, CallSite};
use prism::resolution::{GoOwnerIdentity, ReceiverRecovery, ResolutionConfidence, ResolutionKind};
use std::collections::BTreeSet;

fn build_go(sources: &[(&str, &str)]) -> CallGraph {
    super::test_support::build_go(sources)
}

fn site<'a>(cg: &'a CallGraph, caller: &str, method: &str) -> &'a CallSite {
    cg.calls
        .values()
        .flatten()
        .find(|site| site.caller.name == caller && site.callee_name == method)
        .unwrap_or_else(|| panic!("missing {caller}->{method} call site"))
}

fn assert_direct(
    cg: &CallGraph,
    caller: &str,
    owner_name: &str,
    recovery: ReceiverRecovery,
    expected_kind: ResolutionKind,
) {
    let site = site(cg, caller, "M");
    assert_eq!(site.receiver_recovery, Some(recovery));
    assert_eq!(
        site.receiver_owner_identity.as_ref(),
        Some(&GoOwnerIdentity {
            package_dir: "q".to_string(),
            package_clause: "q".to_string(),
            name: owner_name.to_string(),
        }),
        "{caller}: {site:?}"
    );
    let outcome = cg.resolve_call_site_full(site);
    assert_eq!(outcome.drop, None, "{caller}: {outcome:?}");
    assert_eq!(outcome.telemetry.go_concrete_receiver_direct, 1);
    assert_eq!(outcome.resolved.len(), 1, "{caller}: {outcome:?}");
    let resolved = &outcome.resolved[0];
    assert_eq!(resolved.target.file, "q/types.go", "{caller}: {outcome:?}");
    assert_eq!(resolved.confidence, ResolutionConfidence::Exact);
    assert_eq!(resolved.kind, expected_kind);
}

fn collision_fixture() -> CallGraph {
    build_go(&[
        (
            "p/interfaces.go",
            "package p\n\
             type A interface { M() }\n\
             type C interface { M() }\n\
             type Wrong struct{}\n\
             func (Wrong) M() {}\n\
             func retain() { _ = Wrong{} }\n",
        ),
        (
            "q/types.go",
            "package q\n\
             type A struct{}\n\
             func (A) M() {}\n\
             func NewA() A { return A{} }\n\
             type P struct{}\n\
             func (*P) M() {}\n\
             type C struct{}\n\
             func (*C) M() {}\n\
             func NewC() *C { return &C{} }\n",
        ),
        (
            "app/use.go",
            "package app\n\
             import q \"example/q\"\n\
             func composite() { a := q.A{}; a.M() }\n\
             func factory() { a := q.NewA(); a.M() }\n\
             func pointer() { p := q.P{}; p.M() }\n\
             func typed(c *q.C) { c.M() }\n\
             func returned() { c := q.NewC(); c.M() }\n\
             func variable() { var c q.C; c.M() }\n\
             func asserted(x any) { x.(q.C).M() }\n",
        ),
    ])
}

#[test]
fn concrete_constructor_and_factory_receivers_select_only_the_declaring_file() {
    let cg = collision_fixture();

    assert_direct(
        &cg,
        "composite",
        "A",
        ReceiverRecovery::ConstructorLocal,
        ResolutionKind::ConstructorLocal,
    );
    assert_direct(
        &cg,
        "factory",
        "A",
        ReceiverRecovery::ReturnTyped,
        ResolutionKind::ReturnTyped,
    );
    assert_direct(
        &cg,
        "pointer",
        "P",
        ReceiverRecovery::ConstructorLocal,
        ResolutionKind::ConstructorLocal,
    );
}

#[test]
fn concrete_typed_param_and_s1_return_typed_receivers_are_direct() {
    let cg = collision_fixture();

    assert_direct(
        &cg,
        "typed",
        "C",
        ReceiverRecovery::TypedParam,
        ResolutionKind::TypedParam,
    );
    assert_direct(
        &cg,
        "returned",
        "C",
        ReceiverRecovery::ReturnTyped,
        ResolutionKind::ReturnTyped,
    );
}

#[test]
fn return_typed_receiver_resolves_type_declared_at_module_root() {
    let cg = build_go(&[
        (
            "logger.go",
            "package zap\n\
             type Logger struct{}\n\
             func (*Logger) Debug() {}\n",
        ),
        (
            "q/client.go",
            "package q\n\
             type Client struct{}\n\
             func (*Client) Ping() {}\n",
        ),
        (
            "zaptest/logger.go",
            "package zaptest\n\
             import (\n\
                 missing \"example/missing\"\n\
                 zap \"example\"\n\
                 q \"example/q\"\n\
             )\n\
             type Logger struct{}\n\
             func (*Logger) Debug() {}\n\
             type Missing struct{}\n\
             func (*Missing) Ping() {}\n\
             func NewLogger() *zap.Logger { return nil }\n\
             func typedLogger(log *zap.Logger) { log.Debug() }\n\
             func NewClient() *q.Client { return nil }\n\
             func NewMissing() *missing.Client { return nil }\n",
        ),
        (
            "zaptest/logger_test.go",
            "package zaptest\n\
             func testLogger() { log := NewLogger(); log.Debug() }\n\
             func testClient() { client := NewClient(); client.Ping() }\n\
             func testMissing() { missing := NewMissing(); missing.Ping() }\n",
        ),
    ]);

    let typed = site(&cg, "typedLogger", "Debug");
    assert_eq!(typed.receiver_recovery, Some(ReceiverRecovery::TypedParam));
    assert_eq!(
        typed.receiver_owner_identity.as_ref(),
        Some(&GoOwnerIdentity {
            package_dir: "".to_string(),
            package_clause: "zap".to_string(),
            name: "Logger".to_string(),
        }),
        "root typed control: {typed:?}"
    );

    let subpackage = site(&cg, "testClient", "Ping");
    assert_eq!(
        subpackage.receiver_recovery,
        Some(ReceiverRecovery::ReturnTyped),
        "subpackage return control: {subpackage:?}"
    );

    let logger_site = site(&cg, "testLogger", "Debug");
    assert_eq!(
        logger_site.receiver_recovery,
        Some(ReceiverRecovery::ReturnTyped)
    );
    assert_eq!(
        logger_site.receiver_owner_identity.as_ref(),
        Some(&GoOwnerIdentity {
            package_dir: "".to_string(),
            package_clause: "zap".to_string(),
            name: "Logger".to_string(),
        }),
        "{logger_site:?}"
    );
    let outcome = cg.resolve_call_site_full(logger_site);
    assert_eq!(outcome.drop, None, "{outcome:?}");
    assert_eq!(outcome.telemetry.go_concrete_receiver_direct, 1);
    assert_eq!(outcome.resolved.len(), 1, "{outcome:?}");
    assert_eq!(outcome.resolved[0].target.file, "logger.go");
    assert_eq!(outcome.resolved[0].confidence, ResolutionConfidence::Exact);
    assert_eq!(outcome.resolved[0].kind, ResolutionKind::ReturnTyped);

    let missing = site(&cg, "testMissing", "Ping");
    assert_eq!(missing.receiver_recovery, None, "{missing:?}");
    assert!(missing.receiver_materialized, "{missing:?}");
    let missing_outcome = cg.resolve_call_site_full(missing);
    assert!(missing_outcome.resolved.is_empty(), "{missing_outcome:?}");
    assert_eq!(
        missing_outcome.drop,
        Some(prism::resolution::DropReason::ExternalReceiver)
    );
}

#[test]
fn concrete_var_and_type_assertion_receivers_are_direct() {
    let cg = collision_fixture();

    assert_direct(
        &cg,
        "variable",
        "C",
        ReceiverRecovery::VarDecl,
        ResolutionKind::TypedParam,
    );
    assert_direct(
        &cg,
        "asserted",
        "C",
        ReceiverRecovery::TypeAssertion,
        ResolutionKind::TypedParam,
    );
}

#[test]
fn syntactic_return_without_a_proven_owner_keeps_the_pre_drop() {
    let cg = collision_fixture();
    let mut syntactic_only = site(&cg, "returned", "M").clone();
    assert_eq!(
        syntactic_only.receiver_recovery,
        Some(ReceiverRecovery::ReturnTyped)
    );
    syntactic_only.receiver_owner_identity = None;

    let outcome = cg.resolve_call_site_full(&syntactic_only);
    assert!(outcome.resolved.is_empty(), "{outcome:?}");
    assert_eq!(
        outcome.drop,
        Some(prism::resolution::DropReason::ExternalReceiver)
    );
    assert_eq!(
        outcome.telemetry.go_unproven_receiver_bare_fallback_sites,
        0
    );
    assert_eq!(outcome.telemetry.go_unproven_receiver_bare_fallback_hits, 0);
    assert_eq!(
        outcome.telemetry.go_unproven_receiver_bare_fallback_edges,
        0
    );
    let stats = prism::navigation::queries::call_stats(&cg);
    assert_eq!(stats["go_unproven_receiver_bare_fallback_sites"], 0);
    assert_eq!(stats["go_unproven_receiver_bare_fallback_hits"], 0);
    assert_eq!(stats["go_unproven_receiver_bare_fallback_edges"], 0);
}

#[test]
fn direct_receiver_fixture_contains_a_discriminating_wrong_interface_target() {
    let cg = collision_fixture();
    let wrong_targets: BTreeSet<_> = cg
        .methods
        .get(&("Wrong".to_string(), "M".to_string()))
        .expect("wrong interface implementer method")
        .iter()
        .map(|target| target.file.as_str())
        .collect();

    assert_eq!(wrong_targets, BTreeSet::from(["p/interfaces.go"]));
}

fn resolved_files(cg: &CallGraph, caller: &str, method: &str) -> BTreeSet<String> {
    cg.resolve_call_site_full(site(cg, caller, method))
        .resolved
        .iter()
        .map(|resolved| resolved.target.file.clone())
        .collect()
}

#[test]
fn proven_interface_owner_routes_on_demand_without_a_bare_name_decoy() {
    let cg = build_go(&[
        (
            "p/types.go",
            "package p\n\
             type A interface { M(string) }\n\
             type Good struct{}\n\
             func (Good) M(string) {}\n\
             func retain() { _ = Good{} }\n",
        ),
        (
            "r/types.go",
            "package r\n\
             type B interface { M(int) }\n\
             type Wrong struct{}\n\
             func (Wrong) M(int) {}\n\
             func retain() { _ = Wrong{} }\n",
        ),
        (
            "app/use.go",
            "package app\n\
             import p \"example/p\"\n\
             func run(a p.A) { a.M(\"ok\") }\n",
        ),
    ]);
    let call = site(&cg, "run", "M");
    assert_eq!(
        call.receiver_owner_identity.as_ref(),
        Some(&GoOwnerIdentity {
            package_dir: "p".to_string(),
            package_clause: "p".to_string(),
            name: "A".to_string(),
        }),
        "{call:?}"
    );
    let outcome = cg.resolve_call_site_full(call);

    assert_eq!(
        resolved_files(&cg, "run", "M"),
        BTreeSet::from(["p/types.go".to_string()])
    );
    assert!(outcome.resolved.iter().all(|resolved| {
        resolved.kind == ResolutionKind::InterfaceDispatch
            && resolved.confidence == ResolutionConfidence::Exact
    }));
}

#[test]
fn concrete_embedded_interface_keeps_s4_targets() {
    let cg = build_go(&[(
        "holder/types.go",
        "package holder\n\
         type I interface { M() }\n\
         type S struct { I }\n\
         type Good struct{}\n\
         func (Good) M() {}\n\
         func retain() { _ = Good{} }\n\
         func run(s S) { s.M() }\n",
    )]);
    let outcome = cg.resolve_call_site_full(site(&cg, "run", "M"));

    assert_eq!(outcome.drop, None, "{outcome:?}");
    assert_eq!(
        resolved_files(&cg, "run", "M"),
        BTreeSet::from(["holder/types.go".to_string()])
    );
    assert!(outcome
        .resolved
        .iter()
        .all(|resolved| resolved.kind == ResolutionKind::InterfaceDispatch));
}

#[test]
fn concrete_promoted_method_keeps_existing_owner_lookup_edge() {
    let cg = build_go(&[(
        "main.go",
        "package main\n\
         type Marker interface { M() }\n\
         type B struct{}\n\
         func (B) M() {}\n\
         type S struct { B }\n\
         func run(s S) { s.M() }\n",
    )]);
    let outcome = cg.resolve_call_site_full(site(&cg, "run", "M"));

    assert_eq!(outcome.drop, None, "{outcome:?}");
    assert_eq!(outcome.resolved.len(), 1, "{outcome:?}");
    assert_eq!(outcome.resolved[0].target.file, "main.go");
    assert_eq!(outcome.resolved[0].target.start_line, 4);
    assert_eq!(outcome.resolved[0].kind, ResolutionKind::EmbeddedPromotion);
    assert_eq!(outcome.telemetry.go_concrete_receiver_promoted_existing, 1);
    assert_eq!(outcome.telemetry.go_concrete_receiver_promoted_deferred, 0);
    assert_eq!(
        prism::navigation::queries::call_stats(&cg)["go_concrete_receiver_promoted_existing"],
        serde_json::json!(1)
    );
}

#[test]
fn concrete_promoted_method_uses_snapshot_when_existing_lane_is_package_refused() {
    let cg = build_go(&[
        (
            "q/types.go",
            "package q\n\
             type B struct{}\n\
             func (B) M() {}\n\
             type S struct { B }\n",
        ),
        (
            "decoy/types.go",
            "package decoy\n\
             type S interface { M() }\n\
             type Wrong struct{}\n\
             func (Wrong) M() {}\n",
        ),
        (
            "app/use.go",
            "package app\n\
             import q \"example/q\"\n\
             func run(s q.S) { s.M() }\n",
        ),
    ]);
    let outcome = cg.resolve_call_site_full(site(&cg, "run", "M"));

    assert_eq!(outcome.drop, None, "{outcome:?}");
    assert_eq!(outcome.resolved.len(), 1, "{outcome:?}");
    assert_eq!(outcome.resolved[0].target.file, "q/types.go");
    assert_eq!(outcome.resolved[0].kind, ResolutionKind::EmbeddedPromotion);
    assert_eq!(outcome.telemetry.go_promoted_snapshot_hits, 1);
    let stats = prism::navigation::queries::call_stats(&cg);
    assert_eq!(stats["go_promoted_snapshot_hits"], serde_json::json!(1));
    assert_eq!(
        stats["go_concrete_receiver_promoted_deferred"],
        serde_json::json!(0)
    );
}

#[test]
fn concrete_func_value_field_keeps_p5_and_blocks_interface_decoy() {
    let cg = build_go(&[
        (
            "command/types.go",
            "package command\n\
             type Command struct { Run func() }\n\
             func worker() {}\n\
             func New() Command { return Command{Run: worker} }\n\
             func invoke() { c := New(); c.Run() }\n",
        ),
        (
            "decoy/types.go",
            "package decoy\n\
             type Command interface { Run() }\n\
             type Wrong struct{}\n\
             func (Wrong) Run() {}\n",
        ),
    ]);
    let outcome = cg.resolve_call_site_full(site(&cg, "invoke", "Run"));

    assert_eq!(outcome.drop, None, "{outcome:?}");
    assert_eq!(outcome.resolved.len(), 1, "{outcome:?}");
    assert_eq!(outcome.resolved[0].target.file, "command/types.go");
    assert_eq!(outcome.resolved[0].target.name, "worker");
    assert_eq!(outcome.resolved[0].kind, ResolutionKind::FuncValueField);
    assert_eq!(
        outcome.resolved[0].confidence,
        ResolutionConfidence::NameOnly
    );
}

#[test]
fn concrete_without_selector_drops_before_the_bare_interface_ladder() {
    let cg = build_go(&[
        ("q/types.go", "package q\ntype S struct{}\n"),
        (
            "decoy/types.go",
            "package decoy\n\
             type S interface { M() }\n\
             type Wrong struct{}\n\
             func (Wrong) M() {}\n",
        ),
        (
            "app/use.go",
            "package app\n\
             import q \"example/q\"\n\
             func run(s q.S) { s.M() }\n",
        ),
    ]);
    let outcome = cg.resolve_call_site_full(site(&cg, "run", "M"));

    assert!(outcome.resolved.is_empty(), "{outcome:?}");
    assert_eq!(
        format!("{:?}", outcome.drop),
        "Some(ConcreteReceiverNoSelector)"
    );
    assert_eq!(
        prism::navigation::queries::call_stats(&cg)["go_concrete_receiver_no_selector_drop"],
        serde_json::json!(1)
    );
}

#[test]
fn caller_package_writer_interface_is_unchanged() {
    let cg = build_go(&[(
        "main.go",
        "package main\n\
         type Writer interface { Write() }\n\
         type Good struct{}\n\
         func (Good) Write() {}\n\
         func retain() { _ = Good{} }\n\
         func run() { var w Writer; w.Write() }\n",
    )]);
    let outcome = cg.resolve_call_site_full(site(&cg, "run", "Write"));

    assert_eq!(outcome.drop, None, "{outcome:?}");
    assert_eq!(
        resolved_files(&cg, "run", "Write"),
        BTreeSet::from(["main.go".to_string()])
    );
    assert!(outcome
        .resolved
        .iter()
        .all(|resolved| resolved.kind == ResolutionKind::InterfaceDispatch));
}

#[test]
fn generic_concrete_receiver_keeps_the_existing_drop() {
    let cg = build_go(&[(
        "main.go",
        "package main\n\
         type Marker interface{ M() }\n\
         func run(b Box[int]) { b.M() }\n",
    )]);
    let outcome = cg.resolve_call_site_full(site(&cg, "run", "M"));

    assert!(outcome.resolved.is_empty(), "{outcome:?}");
    assert_eq!(
        outcome.drop,
        Some(prism::resolution::DropReason::ExternalReceiver)
    );
}

#[test]
fn comment_round1_go_result_list_preserves_exact_method_target() {
    let cg = build_go(&[(
        "q/types.go",
        "package q\n\
         type T struct{}\n\
         func (*T) M(value string) {}\n\
         func noted() ( // results\n\
             *T, /* the value */\n\
             error,\n\
         ) { return &T{}, nil }\n\
         func useNoted(y string) { b, _ := noted(); b.M(y) }\n",
    )]);
    assert_direct(
        &cg,
        "useNoted",
        "T",
        ReceiverRecovery::ReturnTyped,
        ResolutionKind::ReturnTyped,
    );
}
