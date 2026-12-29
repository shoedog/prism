//! A call `x.M()` on a struct that has `M` from an embedded interface `I` (#1257). Go runs
//! `x.I.M()`, so the answer has to be the one of a call through a named field of the type `I`,
//! which every program here has beside it. What gets no answer stands in
//! `embedded_interface_limits_test.rs`, the modules in `embedded_interface_modules_test.rs`.

use super::call_answers::{vetted, Files, Program, Targets};
use prism::navigation::{NavigationIndex, NavigationSession};
use prism::reasoning::seeds::SeedSpec;
use prism::reasoning::taint_reaches::taint_reaches;
use std::collections::BTreeSet;
use std::sync::Arc;

/// The interface and its implementers. `Decoy` has the names with another signature.
pub(super) const API: &str = "package api\n\ntype Doer interface{ Do(s string) string }\n\n\
    type Wide interface {\n\tDoer\n\tMore()\n}\n\n\
    type Good struct{}\n\nfunc (Good) Do(s string) string { return s }\n\n\
    type Ptr struct{}\n\nfunc (*Ptr) Do(s string) string { return s }\nfunc (*Ptr) More()               {}\n\n\
    type Decoy struct{}\n\nfunc (Decoy) Do()   {}\nfunc (Decoy) More() {}\n";
pub(super) const APP: &str = "app/app.go";
/// The receiver itself, and one and two written fields on it.
pub(super) const CALLS: [&str; 3] = ["x.Do(s)", "x.f.Do(s)", "x.h.f.Do(s)"];
pub(super) const NAMED: &str = "x.i.Do(s)";
pub(super) const BOTH: [&str; 2] = ["Good api/api.go exact", "Ptr api/api.go exact"];

/// A program whose type `T`, declared by `decl`, is asked by `CALLS`, beside the named field.
pub(super) fn source(imports: &[&str], decl: &str, interface: &str) -> String {
    let imports: String = imports
        .iter()
        .map(|path| format!("import \"{path}\"\n"))
        .collect();
    format!(
        "package app\n\n{imports}\n{decl}\n\n\
         func (x *T) own(s string) {{\n\tx.Do(s)\n}}\n\n\
         type one struct{{ f T }}\n\nfunc (x *one) call(s string) {{\n\tx.f.Do(s)\n}}\n\n\
         type two struct{{ h *one }}\n\nfunc (x two) call(s string) {{\n\tx.h.f.Do(s)\n}}\n\n\
         type named struct{{ i {interface} }}\n\nfunc (x *named) call(s string) {{\n\tx.i.Do(s)\n}}\n"
    )
}

/// The targets of the three calls, and the one of the named field.
pub(super) fn targets(program: &Program) -> ([Targets; 3], Targets) {
    let asked = |call| program.ask(APP, call).0;
    (CALLS.map(asked), asked(NAMED))
}

#[track_caller]
fn answers_as_the_named_field(
    (imports, decl, interface): (&[&str], &str, &str),
    more: Files,
    expected: &[&str],
) {
    let source = source(imports, decl, interface);
    let mut files = vec![("api/api.go", API), (APP, source.as_str())];
    files.extend(more);
    let program = vetted(&files, &[""]);
    let (calls, named) = targets(&program);
    assert_eq!(named, expected, "the named field: {decl}");
    for (call, targets) in CALLS.iter().zip(calls) {
        assert_eq!(targets, expected, "{call}: {decl}");
    }
    // The manifest lists the calls whose receiver is typed, with the same implementers. The
    // receiver of the method itself has no row there, whatever its type is.
    let listed = program.ask(APP, NAMED).1;
    assert!(!listed.is_empty());
    for call in &CALLS[1..] {
        assert_eq!(
            program.ask(APP, call).1,
            listed,
            "manifest of {call}: {decl}"
        );
    }
}

#[test]
fn an_embedded_interface_answers_as_a_named_field() {
    let api = ["example/api"].as_slice();
    for (imports, decl) in [
        (api, "type T struct{ api.Doer }"),
        (api, "type T struct{ *Mid }\n\ntype Mid struct{ api.Doer }"),
        (
            api,
            "type T struct{ Mid }\n\ntype Mid struct{ *Low }\n\ntype Low struct {\n\tn int\n\tapi.Doer\n}",
        ),
        // Another embed that was read, and one with an unread embed below the interface.
        (
            api,
            "type T struct {\n\tapi.Doer\n\tLow\n}\n\ntype Low struct{ n int }\n\nfunc (Low) Other() {}",
        ),
        (
            &["example/api", "sync"],
            "type T struct {\n\tapi.Doer\n\tLow\n}\n\ntype Low struct{ sync.Mutex }",
        ),
        // The nearer supplier wins, over a method and over the same interface.
        (
            api,
            "type T struct {\n\tapi.Doer\n\tLow\n}\n\ntype Low struct{ api.Good }",
        ),
        (
            api,
            "type T struct {\n\tapi.Doer\n\tMid\n}\n\ntype Mid struct{ api.Doer }",
        ),
    ] {
        answers_as_the_named_field((imports, decl, "api.Doer"), &[], &BOTH);
    }
}

/// The interface of the field decides, not the one in it that declares the method.
#[test]
fn an_interface_that_embeds_another_has_its_own_implementers() {
    let decl = "type T struct{ api.Wide }";
    let wide = ["Ptr api/api.go exact"];
    answers_as_the_named_field((&["example/api"], decl, "api.Wide"), &[], &wide);
}

/// Without an import: the interface, the struct and an implementer in the package of the caller.
#[test]
fn an_interface_of_the_same_package() {
    let decl = "type Doer interface{ Do(s string) string }\n\ntype T struct{ Doer }\n\n\
        type Good struct{}\n\nfunc (Good) Do(s string) string { return s }";
    let answers = [
        "Good api/api.go exact",
        "Good app/app.go exact",
        "Ptr api/api.go exact",
    ];
    answers_as_the_named_field((&[], decl, "Doer"), &[], &answers);
}

/// The struct of another package than the caller, and the interface of a third one.
#[test]
fn a_struct_of_another_package() {
    let mid = "package mid\n\nimport \"example/api\"\n\ntype Mid struct{ api.Doer }\n";
    let app = "package app\n\nimport (\n\t\"example/api\"\n\t\"example/mid\"\n)\n\n\
        type one struct{ f *mid.Mid }\n\nfunc (x *one) call(s string) {\n\tx.f.Do(s)\n}\n\n\
        type named struct{ i api.Doer }\n\nfunc (x *named) call(s string) {\n\tx.i.Do(s)\n}\n";
    let program = vetted(
        &[("api/api.go", API), ("mid/mid.go", mid), (APP, app)],
        &[""],
    );
    assert_eq!(program.ask(APP, NAMED).0, BOTH);
    assert_eq!(program.ask(APP, "x.f.Do(s)"), program.ask(APP, NAMED));
}

/// The enclosing method was the one possible target, because its file has no other of the name. It
/// has another signature than the interface, so it goes.
#[test]
fn the_enclosing_method_is_no_target() {
    for (wrap, call) in [
        (
            "type wrap struct{ f *Mid }\n\nfunc (x *wrap) Do(s string) { x.f.Do(s) }\n",
            "x.f.Do(s)",
        ),
        (
            "type wrap struct{ *Mid }\n\nfunc (x *wrap) Do(n int) { x.Mid.Do(\"\") }\n",
            "x.Mid.Do(\"\")",
        ),
    ] {
        let app = format!(
            "package app\n\nimport \"example/api\"\n\ntype Mid struct{{ api.Doer }}\n\n{wrap}"
        );
        let program = vetted(&[("api/api.go", API), (APP, &app)], &[""]);
        assert_eq!(program.ask(APP, call).0, BOTH, "{call}");
    }
}

/// A method that is handed on, and what the argument of a call reaches.
#[test]
fn a_method_value_and_a_walk_read_the_same_answer() {
    let app = "package app\n\nimport \"example/api\"\n\ntype T struct{ api.Doer }\n\n\
        func use(f func(string) string) {}\n\n\
        func (x *T) own()    { use(x.Do) }\n\n\
        type one struct{ f T }\n\nfunc (x *one) field() { use(x.f.Do) }\n\n\
        type named struct{ i api.Doer }\n\nfunc (x *named) named() { use(x.i.Do) }\n\n\
        func (x *T) walk() {\n\ts := \"tainted\"\n\tx.Do(s)\n}\n\n\
        func (x *one) walk() {\n\ts := \"tainted\"\n\tx.f.Do(s)\n}\n";
    let files = [("api/api.go", API), (APP, app)];
    let program = vetted(&files, &[""]);
    let handed = |caller: &str| -> BTreeSet<_> {
        let rows = program.graph.go_registrations.iter();
        rows.filter(|row| row.enclosing.name == caller)
            .map(|row| (row.target.file.clone(), row.target.start_line))
            .collect()
    };
    let bodies = handed("named");
    assert_eq!(bodies.len(), 2, "{bodies:?}");
    for caller in ["own", "field"] {
        assert_eq!(handed(caller), bodies, "{caller}");
    }

    let root = tempfile::tempdir().unwrap();
    super::element_receiver_test::write(root.path(), "module example\n\ngo 1.22\n", &files);
    let repo = Arc::new(prism::repo_loader::load_repo(root.path()).unwrap());
    let index = Arc::new(NavigationIndex::build(&repo));
    let session = NavigationSession { repo, index };
    for walk in ["func (x *T) walk", "func (x *one) walk"] {
        let line = app[..app.find(walk).unwrap()].lines().count() + 2;
        let file = APP.to_string();
        let walk = taint_reaches(&session, &[SeedSpec::Loc { file, line }], None).unwrap();
        let reached: BTreeSet<_> = walk
            .items
            .iter()
            .filter(|item| item.location.file == "api/api.go")
            .map(|item| item.location.start_line)
            .collect();
        let lines: BTreeSet<_> = bodies.iter().map(|(_, line)| *line).collect();
        assert_eq!(reached, lines);
    }
}
