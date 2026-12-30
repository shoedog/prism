//! A method called on a written field of a type-switch variable: `v.F.M()` and `v.B.F.M()` in a
//! clause that lists one concrete type (#1257).
//!
//! Each call is compared whole: origin, callee, every target with its line, kind and grade, and
//! the drop reason. A positive program has a second type with the same method, so a guess by the
//! name of the method cannot pass. A refusal keeps the answer that the call has without the rule
//! (`refusals.rs`). The valid programs compile with `go vet` when `PRISM_GO_VET` is set.

use super::call_answers::{loaded, vet_module, vetted, Files, Program};

mod refusals;

/// Two types with a method `Send`.
pub(super) const SENDERS: &str =
    "type Leaf struct{}\n\nfunc (Leaf) Send(s string) string { return s }\n\n\
    type Rival struct{}\n\nfunc (Rival) Send(s string) string { return s }\n";

/// A file of package `a` that declares `SENDERS`, at lines 5 (`Leaf.Send`) and 9, then `body`.
pub(super) fn with_senders(body: &str) -> String {
    format!("package a\n\n{SENDERS}\n{body}")
}

const LEAF: &str = "a/use.go:5";

#[track_caller]
pub(super) fn built(files: Files) -> Program {
    vetted(files, &[""])
}

/// The whole records of the call `call` after `before`: what the call says without the rule.
#[track_caller]
pub(super) fn keeps(program: &Program, file: &str, before: &str, call: &str, expected: &str) {
    let found = program.records(file, before, call);
    assert_eq!(found, [expected], "{call} in {file}");
}

/// The one record of the call is the certain method at `target`.
#[track_caller]
pub(super) fn proved(program: &Program, file: &str, before: &str, call: &str, target: &str) {
    let name = call.split('(').next().unwrap().rsplit('.').next().unwrap();
    assert_eq!(
        program.records(file, before, call),
        [format!("Source {name} | {target} FieldTyped Exact")],
        "{call} in {file}"
    );
}

#[test]
fn clause_field_one() {
    let source = with_senders(
        "type Box struct{ F Leaf }\n\nfunc use(x any, a string) string {\n\
         \tswitch v := x.(type) {\n\tcase *Box:\n\t\treturn v.F.Send(a)\n\t}\n\treturn \"\"\n}\n",
    );
    let built = built(&[("a/use.go", &source)]);
    proved(&built, "a/use.go", "", "v.F.Send(a)", LEAF);
}

#[test]
fn clause_field_two() {
    let source = with_senders(
        "type Box struct{ F Leaf }\n\ntype Wrap struct{ B *Box }\n\n\
         func use(x any, a string) string {\n\tswitch v := x.(type) {\n\tcase Wrap:\n\
         \t\treturn v.B.F.Send(a)\n\t}\n\treturn \"\"\n}\n",
    );
    let built = built(&[("a/use.go", &source)]);
    proved(&built, "a/use.go", "", "v.B.F.Send(a)", LEAF);
}

/// With an import in the file, a bare type name that the file does not declare is still that of
/// the package: Go refuses a package that also imports the name.
#[test]
fn clause_field_bare_name_of_another_file() {
    let types = with_senders("type Box struct{ F Leaf }\n");
    let caller = "package a\n\nimport \"strings\"\n\nfunc use(x any, a string) string {\n\
        \tswitch v := x.(type) {\n\tcase *Box:\n\t\treturn strings.ToUpper(v.F.Send(a))\n\t}\n\
        \treturn \"\"\n}\n";
    let built = built(&[("a/types.go", &types), ("a/use.go", caller)]);
    proved(&built, "a/use.go", "", "v.F.Send(a)", "a/types.go:5");
}

/// The caller's `q` is the package of `Box`; the `q` of the file that declares `Box` is another.
#[test]
fn clause_field_import_identity() {
    let declared = "package box\n\nimport q \"example/other\"\n\ntype Box struct{ F q.Leaf }\n\n\
        type Leaf struct{}\n\nfunc (Leaf) Send(s string) string { return s }\n";
    let other =
        "package other\n\ntype Leaf struct{}\n\nfunc (Leaf) Send(s string) string { return s }\n";
    let caller = "package a\n\nimport q \"example/box\"\n\nfunc use(x any, a string) string {\n\
        \tswitch v := x.(type) {\n\tcase *q.Box:\n\t\treturn v.F.Send(a)\n\t}\n\treturn \"\"\n}\n";
    let built = built(&[
        ("a/use.go", caller),
        ("box/box.go", declared),
        ("other/other.go", other),
    ]);
    proved(&built, "a/use.go", "", "v.F.Send(a)", "other/other.go:5");
}

/// Without the rule the call has a possible target in its own file, which Go never runs.
#[test]
fn clause_field_replaces_wrong_possible() {
    let q = "package q\n\ntype T struct{}\n\nfunc (T) Send(s string) string { return s }\n\n\
        type Box struct{ F T }\n";
    let caller = "package a\n\nimport \"example/q\"\n\ntype T struct{}\n\n\
        func (T) Send(s string) string { return s }\n\nfunc use(x any, a string) string {\n\
        \tswitch v := x.(type) {\n\tcase *q.Box:\n\t\treturn v.F.Send(a)\n\t}\n\treturn \"\"\n}\n";
    let built = built(&[("a/use.go", caller), ("q/q.go", q)]);
    proved(&built, "a/use.go", "", "v.F.Send(a)", "q/q.go:5");
}

/// A literal that captures the name has the clause's type; a nearer `v` keeps its own.
#[test]
fn clause_field_closure_and_shadow() {
    let source = with_senders(
        "type Box struct{ F Leaf }\n\ntype Other struct{ F Rival }\n\n\
         func use(x any, a, b string) string {\n\tswitch v := x.(type) {\n\tcase *Box:\n\
         \t\tf := func() string { return v.F.Send(a) }\n\
         \t\t{\n\t\t\tv := &Other{}\n\t\t\t_ = v.F.Send(b)\n\t\t}\n\t\treturn f()\n\t}\n\
         \treturn \"\"\n}\n",
    );
    let built = built(&[("a/use.go", &source)]);
    proved(&built, "a/use.go", "", "v.F.Send(a)", LEAF);
    // The inner `v` keeps what the earlier readers say.
    keeps(
        &built,
        "a/use.go",
        "",
        "v.F.Send(b)",
        "Source Send | a/use.go:9 FieldTyped Exact",
    );
}

/// The operand of the switch needs no name: one concrete type in the clause decides.
#[test]
fn clause_field_operand_call() {
    let source = "package a\n\ntype Key struct{}\n\nfunc (Key) Get() string { return \"k\" }\n\n\
        type Span struct{}\n\nfunc (Span) Get() string { return \"s\" }\n\n\
        type Put struct{ K *Key }\n\ntype Del struct{ K *Span }\n\n\
        type Op interface{ op() }\n\nfunc (*Put) op() {}\n\nfunc (*Del) op() {}\n\n\
        func get() Op { return nil }\n\nfunc use() string {\n\tswitch op := get().(type) {\n\
        \tcase *Put:\n\t\treturn op.K.Get()\n\tcase *Del:\n\t\treturn op.K.Get()\n\t}\n\
        \treturn \"\"\n}\n";
    let built = built(&[("a/use.go", source)]);
    let put = "case *Put:\n\t\treturn ";
    proved(&built, "a/use.go", put, "op.K.Get()", "a/use.go:5");
    let del = "case *Del:\n\t\treturn ";
    proved(&built, "a/use.go", del, "op.K.Get()", "a/use.go:9");
}

/// The last field has a defined type over a scalar.
#[test]
fn clause_field_defined_scalar() {
    let source =
        "package a\n\ntype Kind int\n\nfunc (Kind) String() string { return \"kind\" }\n\n\
        type query struct{}\n\nfunc (query) String() string { return \"query\" }\n\n\
        type Expr struct{ Op Kind }\n\nfunc use(x any) string {\n\tswitch n := x.(type) {\n\
        \tcase *Expr:\n\t\treturn n.Op.String()\n\t}\n\treturn query{}.String()\n}\n";
    let built = built(&[("a/use.go", source)]);
    proved(&built, "a/use.go", "", "n.Op.String()", "a/use.go:5");
}

#[test]
fn clause_field_same_line() {
    let source =
        "package a\n\ntype Name struct{}\n\nfunc (Name) String() string { return \"\" }\n\n\
        type Other struct{}\n\nfunc (Other) String() string { return \"\" }\n\n\
        type Column struct{ Name Name }\n\ntype Change struct{ Old, New *Column }\n\n\
        func use(x any) bool {\n\tswitch v := x.(type) {\n\tcase *Change:\n\
        \t\treturn v.Old.Name.String() != v.New.Name.String()\n\t}\n\treturn false\n}\n";
    let built = built(&[("a/use.go", source)]);
    proved(&built, "a/use.go", "", "v.Old.Name.String()", "a/use.go:5");
    proved(&built, "a/use.go", "", "v.New.Name.String()", "a/use.go:5");
}

/// Each call is read through the declaration of its own name, also where an inner switch
/// declares it again and where the name stands on the right of one.
#[test]
fn clause_field_nested_switch() {
    let source = with_senders(
        "type Shape interface{ shape() }\n\ntype Box struct {\n\tF Leaf\n\tG any\n}\n\n\
         type Other struct{ F Rival }\n\nfunc (*Box) shape() {}\n\n\
         func use(x any, y any) {\n\tswitch v := x.(type) {\n\tcase *Box:\n\
         \t\tv.F.Send(\"1\")\n\t\tswitch v := y.(type) {\n\t\tcase *Other:\n\
         \t\t\tv.F.Send(\"2\")\n\t\t}\n\t\tswitch w := v.G.(type) {\n\t\tcase *Other:\n\
         \t\t\tv.F.Send(\"3\")\n\t\t\tw.F.Send(\"4\")\n\t\t}\n\
         \t\tswitch v := v.G.(type) {\n\t\tcase *Other:\n\t\t\tv.F.Send(\"5\")\n\t\t}\n\t}\n}\n\n\
         func deep(x Shape) {\n\tswitch v := x.(type) {\n\tcase Shape:\n\
         \t\tswitch v := v.(type) {\n\t\tcase *Box:\n\t\t\tv.F.Send(\"6\")\n\t\t}\n\t}\n}\n",
    );
    let built = built(&[("a/use.go", &source)]);
    for (call, target) in [
        ("v.F.Send(\"1\")", LEAF),
        ("v.F.Send(\"2\")", "a/use.go:9"),
        ("v.F.Send(\"3\")", LEAF),
        ("w.F.Send(\"4\")", "a/use.go:9"),
        ("v.F.Send(\"5\")", "a/use.go:9"),
        ("v.F.Send(\"6\")", LEAF),
    ] {
        proved(&built, "a/use.go", "", call, target);
    }
}

/// A supplier of the caller's package or of another one; neither is the caller's file.
#[test]
fn clause_field_supplier_edit_takes_the_proof_away() {
    let caller = "package a\n\nimport \"example/q\"\n\nfunc use(x any, a string) string {\n\
        \tswitch v := x.(type) {\n\tcase *q.Box:\n\t\treturn v.F.Send(a)\n\t}\n\treturn \"\"\n}\n";
    let q = |field: &str| {
        format!(
            "package q\n\n{SENDERS}\ntype Sender interface{{ Send(string) string }}\n\n\
             type Box struct{{ F {field} }}\n"
        )
    };
    for (field, target) in [("Leaf", "q/q.go:5"), ("*Rival", "q/q.go:9")] {
        let supplier = q(field);
        let built = built(&[("a/use.go", caller), ("q/q.go", &supplier)]);
        proved(&built, "a/use.go", "", "v.F.Send(a)", target);
    }
    let supplier = q("Sender");
    let built = built(&[("a/use.go", caller), ("q/q.go", &supplier)]);
    keeps(
        &built,
        "a/use.go",
        "",
        "v.F.Send(a)",
        "Source Send | drop MultiOwnerCollision",
    );
}

/// A registration of `v.F.Send` names the method that the call `v.F.Send()` does.
#[test]
fn clause_field_written_method_value() {
    let source = with_senders(
        "type Box struct{ F Leaf }\n\nfunc accept(func(string) string) {}\n\n\
         func use(x any, a string) {\n\tswitch v := x.(type) {\n\tcase *Box:\n\
         \t\taccept(v.F.Send)\n\t\tv.F.Send(a)\n\t}\n}\n",
    );
    let built = built(&[("a/use.go", &source)]);
    proved(&built, "a/use.go", "", "v.F.Send(a)", LEAF);
    let rows: Vec<_> = built
        .graph
        .go_registrations
        .iter()
        .map(|row| {
            let owner = &built.graph.method_owners[&row.target];
            format!("{owner}.{} in {}", row.target.name, row.enclosing.name)
        })
        .collect();
    assert_eq!(rows, ["Leaf.Send in use"]);
}

/// Go takes `active` for the path of `old`, whose `go.mod` names it. The import check cannot see
/// that, so the clause type, its field and the method must be of the caller's module.
#[test]
fn clause_field_another_module_keeps_the_answer() {
    let lib = |body: &str| {
        format!(
            "package lib\n\ntype Leaf struct{{}}\n\n\
             func (Leaf) Send(s string) string {{ return \"{body}\" }}\n\n\
             type Box struct{{ F Leaf }}\n"
        )
    };
    let (old, active) = (lib("old"), lib("active"));
    let caller = "package app\n\nimport \"example.test/lib\"\n\n\
        func clause(x any, a string) string {\n\tswitch v := x.(type) {\n\tcase *lib.Box:\n\
        \t\treturn v.F.Send(a)\n\t}\n\treturn \"\"\n}\n\n\
        func typed(b *lib.Box, a string) string { return b.F.Send(a) }\n";
    let files = [
        (
            "go.mod",
            "module example.test/app\n\ngo 1.22\n\nrequire example.test/lib v0.0.0\n\n\
             replace example.test/lib v0.0.0 => ./active\n",
        ),
        ("old/go.mod", "module example.test/lib\n\ngo 1.22\n"),
        ("active/go.mod", "module example.test/active\n\ngo 1.22\n"),
        ("old/lib.go", old.as_str()),
        ("active/lib.go", active.as_str()),
        ("app/app.go", caller),
    ];
    let root = tempfile::tempdir().unwrap();
    let built = loaded(root.path(), &files);
    vet_module(root.path(), &[""]);
    let guess = "Source Send | active/lib.go:5 R6SingleOwner NameOnly | old/lib.go:5 R6SingleOwner NameOnly";
    keeps(&built, "app/app.go", "", "v.F.Send(a)", guess);
    // What the call on the typed parameter says, and said before the rule.
    let typed = "Source Send | old/lib.go:5 FieldTyped Exact";
    keeps(&built, "app/app.go", "", "b.F.Send(a)", typed);
}
