//! Go A1 (#1089), second file of rows: the root-type reading of the O2 field proof for every
//! declaration spelling it names (and the spellings it refuses), the certificate conditions that
//! only a constructed use line reaches (S1 through a literal read, a rebinding on the use line, an
//! unclassified binding), the alias-twin exclusion, the trace lines.
//! Each `moves` row has a `keeps` row beside it that differs in one spelling. The programs
//! are parsed, never executed.
use super::fields::StructTable;
use super::tests::go;
use super::*;
use crate::cpg::CodePropertyGraph;

const HEADER: &str = "package pkg\n\ntype T struct{ f, g int }\ntype In struct{ F int }\ntype Out struct {\n\t*In\n\tG int\n}\n\nfunc use(...interface{}) {}\nfunc run(f func()) {}\nfunc mk() T { return T{} }\nfunc mk2() (T, int) { return T{}, 0 }\n\n";

/// The 1-based line of the first line of `source` holding `marker`, or the next one after `after`.
fn line_of(source: &str, marker: &str, after: usize) -> usize {
    source
        .lines()
        .enumerate()
        .skip(after)
        .find(|(_, l)| l.contains(marker))
        .map(|(i, _)| i + 1)
        .unwrap_or_else(|| panic!("no line holds {marker:?} after line {after}"))
}

/// The label of the edge `path@<line of from> -> *@<line of to>` of a one-file Go program, the
/// `to` line being searched after the `from` line.
fn edge(source: &str, path: &str, from: &str, to: &str) -> Option<FlowConfidence> {
    let files = BTreeMap::from([("pkg/a.go".to_owned(), go(source))]);
    let graph = CodePropertyGraph::build(&files);
    let from_line = line_of(source, from, 0);
    let to_line = line_of(source, to, from_line);
    let found = graph
        .dfg
        .edges()
        .iter()
        .find(|e| {
            e.from.path.to_string() == path && e.from.line == from_line && e.to.line == to_line
        })
        .map(|e| graph.dfg.label(e.from, e.to));
    found.flatten()
}

const EXACT: Option<FlowConfidence> = Some(FlowConfidence::Exact);
const CI: Option<FlowConfidence> = Some(CFG_INCOMPLETE);

/// `s.f = 1; run(func() { s.g = 2 }); use(s.f)` under a function head and a declaration of `s`:
/// the literal writes a sibling field of the read one, after the read's def and before the read.
fn sibling_field(head: &str, decl: &str) -> Option<FlowConfidence> {
    let source = format!(
        "{HEADER}{head}\n{decl}\n\ts.f = 1\n\trun(func() {{\n\t\ts.g = 2\n\t}})\n\tuse(s.f)\n}}\n"
    );
    edge(&source, "s.f", "s.f = 1", "use(s.f)")
}

#[test]
fn a_root_type_the_declaration_spells_proves_sibling_fields_disjoint() {
    for (head, decl) in [
        ("func f(s T) {", ""),
        // A shadowing declaration in a block is another binding: it is not a second type of `s`.
        ("func f(s T) {", "\t{\n\t\ts := Out{}\n\t\t_ = s\n\t}"),
        ("func f(s *T) {", ""),
        ("func (s T) m() {", ""),
        ("func (s *T) m() {", ""),
        ("func f() {", "\ts := T{}"),
        ("func f() {", "\ts := &T{}"),
        ("func f() {", "\ts := new(T)"),
        ("func f() {", "\tvar s = T{}"),
        ("func f() {", "\tvar s T"),
        ("func f() {", "\tvar s, z = T{}, 1"),
        ("func f() {", "\ta, s := 1, T{}"),
    ] {
        assert_eq!(sibling_field(head, decl), EXACT, "{head} {decl}");
    }
}

#[test]
fn a_root_type_the_declaration_does_not_spell_is_unproved_and_keeps_the_doubt() {
    // Each row differs from a row above in the one spelling the reading does not accept.
    for (head, decl) in [
        // A call result, a dereferenced call, a copy of another variable: no `T{..}` or `new(T)`.
        ("func f() {", "\ts := mk()"),
        ("func f() {", "\ts := &mk()"),
        ("func f() {", "\tt := T{}\n\ts := &t"),
        ("func f() {", "\tt := T{}\n\ts := t"),
        // `new` of a qualified type, a call that is not `new`.
        ("func f() {", "\ts := new(other.T)"),
        ("func f() {", "\ts := wrap(T{})"),
        // Two names, one multi-value call: the values cannot be paired with the names.
        ("func f() {", "\ts, z := mk2()"),
        ("func f() {", "\ts := new()"),
        ("func f() {", "\tvar s, z = new(T)"),
        ("func f() {", "\tvar s, z = mk2()"),
        // Not a plain `T` or `*T`.
        ("func f(s []T) {", ""),
        ("func f(s map[int]T) {", ""),
        ("func f() {", "\tvar s []T"),
        // `s, z := ..` redeclares the one variable `s`: two declarations, so no single type.
        ("func f() {", "\ts := T{}\n\ts, z := T{}, 1"),
        // A parameter named `s` of a function-typed variable is a second declaration spelled `s`.
        ("func f(s T) {", "\tvar cb func(s int)\n\t_ = cb"),
    ] {
        assert_eq!(sibling_field(head, decl), CI, "{head} {decl}");
    }
}

#[test]
fn an_embedded_field_can_promote_a_name_so_the_pair_is_not_proved_disjoint() {
    // `Out` embeds `*In` (declared in the header), so `s.F` can be `s.In.F`: a write of `G` is a
    // sibling of `In`, not proved a sibling of `F`.
    let embedded = format!(
        "{HEADER}func f() {{\n\tvar s Out\n\ts.F = 1\n\trun(func() {{\n\t\ts.G = 2\n\t}})\n\tuse(s.F)\n}}\n"
    );
    assert_eq!(edge(&embedded, "s.F", "s.F = 1", "use(s.F)"), CI);
    // The same shape over two direct fields of `T` is proved.
    assert_eq!(sibling_field("func f() {", "\tvar s T"), EXACT);
}

#[test]
fn a_global_root_has_no_declaration_to_read_a_type_from() {
    // `pkgS` is package-level: no declaration of the owner, so no type and the doubt stays.
    let source = format!(
        "{HEADER}var pkgS T\n\nfunc f() {{\n\tpkgS.f = 1\n\trun(func() {{\n\t\tpkgS.g = 2\n\t}})\n\tuse(pkgS.f)\n}}\n"
    );
    assert_eq!(edge(&source, "pkgS.f", "pkgS.f = 1", "use(pkgS.f)"), CI);
}

#[test]
fn the_struct_table_records_embedded_names_and_refuses_what_it_cannot_prove() {
    let parsed = go("package pkg\n\ntype A struct{ x, y int }\ntype B struct {\n\t*A\n\tq.Q\n\tBox[int]\n\t*q.R\n\tl []A\n\tp *A\n\tk int\n}\ntype Al = A\ntype Gen[T any] struct{ x, y T }\n");
    let table = StructTable::of_file(&parsed);
    let dump = format!("{table:?}");
    // An embedded field is named by its type's identifier, through `*`, a package and type arguments.
    for name in ["A", "Q", "Box", "R"] {
        assert!(
            dump.contains(&format!("name: \"{name}\", embedded: true")),
            "{name} in {dump}"
        );
    }
    // A field of slice type has no plain type; a pointer field does.
    assert!(dump.contains("name: \"l\", embedded: false, ty: None"));
    assert!(dump.contains("name: \"p\", embedded: false, ty: Some(\"A\")"));
    let v = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    assert!(table.disjoint("A", &[], "x", "y"));
    assert!(table.disjoint("B", &v(&["p"]), "x", "y"));
    // Through a field with no plain type, an embedded one, an unknown one, a generic type, an alias.
    assert!(!table.disjoint("B", &v(&["l"]), "x", "y"));
    assert!(!table.disjoint("B", &v(&["A"]), "x", "y"));
    assert!(!table.disjoint("B", &v(&["nope"]), "x", "y"));
    assert!(!table.disjoint("Gen", &[], "x", "y"));
    assert!(!table.disjoint("Al", &[], "x", "y"));
    // The same name twice is one storage.
    assert!(!table.disjoint("A", &[], "x", "x"));
}

#[test]
fn a_write_through_an_alias_is_out_of_model_and_is_no_entry_of_the_inventory() {
    // `u := s` makes the producer record a twin def of `s.f` inside the literal; the twin is not a
    // literal write of `s.f` (as for `exact` everywhere, a write through another name is not seen),
    // so the def before the literal stays `exact` although the literal is created before the read.
    let source = "package pkg\n\ntype T struct{ f, g int }\n\nfunc use(...interface{}) {}\nfunc run(f func()) {}\n\nfunc f() {\n\tvar s T\n\tu := s\n\ts.f = 1\n\trun(func() {\n\t\tu.f = 2\n\t})\n\tuse(s.f)\n}\n";
    assert_eq!(edge(source, "s.f", "s.f = 1", "use(s.f)"), EXACT);
    // The literal's own spelling `u.f` is an entry: the read of `u.f` after it moves.
    let own = "package pkg\n\ntype T struct{ f, g int }\n\nfunc use(...interface{}) {}\nfunc run(f func()) {}\n\nfunc f() {\n\tvar u T\n\tu.f = 1\n\trun(func() {\n\t\tu.f = 2\n\t})\n\tuse(u.f)\n}\n";
    assert_eq!(edge(own, "u.f", "u.f = 1", "use(u.f)"), CI);
}

#[test]
fn s1_a_use_line_the_certificate_cannot_read_moves_the_label() {
    let program = |line: &str| {
        format!("{HEADER}func f() {{\n\tx := 1\n{line}\n\tgo func() {{\n\t\tx = 2\n\t}}()\n}}\n")
    };
    // keeps: the same read, plain; the write's creation statement is later than the read.
    assert_eq!(edge(&program("\tuse(x)"), "x", "x := 1", "use(x)"), EXACT);
    // moves: the use line also holds an `x` the def does not reach (a block-scoped redeclaration
    // spelled on the same line), so the read cannot be tied to the def by occurrences.
    assert_eq!(
        edge(
            &program("\tuse(x); { x := 3; use(x) }"),
            "x",
            "x := 1",
            "use(x)"
        ),
        CI
    );
    // moves: a local type declaration holds a field spelled `x`, a binding construct the lookup
    // does not classify (it decides by flat spelling), so the certificate is not trusted.
    let unclassified = format!(
        "{HEADER}func f() {{\n\tx := 1\n\ttype S struct{{ x int }}\n\tuse(x)\n\tgo func() {{\n\t\tx = 2\n\t}}()\n}}\n"
    );
    assert_eq!(edge(&unclassified, "x", "x := 1", "use(x)"), CI);
    // moves: the same construct inside a block between the def and the read.
    let nested = format!(
        "{HEADER}func f() {{\n\tx := 1\n\tif true {{\n\t\ttype S struct{{ x int }}\n\t}}\n\tuse(x)\n\tgo func() {{\n\t\tx = 2\n\t}}()\n}}\n"
    );
    assert_eq!(edge(&nested, "x", "x := 1", "use(x)"), CI);
}

/// Programs that hit each trace line: an L1 (literal def), an L2 per overlap kind, an R.
const TRACE_SOURCE: &str = "package pkg\n\ntype T struct{ f, g int }\n\nvar pkgS T\n\nfunc use(...interface{}) {}\nfunc run(f func()) {}\nfunc mk() T { return T{} }\n\nfunc l1(c bool) {\n\tx := 1\n\trun(func() {\n\t\tx = 2\n\t})\n\tuse(x)\n}\n\nfunc o2(c bool) {\n\tx := 1\n\trun(func() {\n\t\tx++\n\t})\n\tuse(x)\n}\n\nfunc s2() {\n\ts := mk()\n\ts.f = 1\n\trun(func() {\n\t\ts.g = 2\n\t})\n\tuse(s.f)\n}\n\nfunc r() {\n\tvar s T\n\ts.f = 1\n\tgo func() {\n\t\ts.f = 2\n\t}()\n\tuse(s)\n}\n";

const TRACE_CHILD: &str = "PRISM_GO_LITERAL_TEST_CHILD";

#[test]
fn trace_child() {
    if std::env::var(TRACE_CHILD).is_err() {
        return;
    }
    let files = BTreeMap::from([("pkg/a.go".to_owned(), go(TRACE_SOURCE))]);
    let graph = CodePropertyGraph::build(&files);
    assert!(!graph.dfg.edges().iter().next().is_none());
}

fn child_stderr(trace: Option<&str>) -> String {
    let mut command = std::process::Command::new(std::env::current_exe().unwrap());
    command
        .args([
            "--exact",
            "cpg::reaching::go_literal_writes::more_tests::trace_child",
            "--nocapture",
        ])
        .env(TRACE_CHILD, "1")
        .env_remove("PRISM_GO_LITERAL_TRACE");
    if let Some(value) = trace {
        command.env("PRISM_GO_LITERAL_TRACE", value);
    }
    let out = command.output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stderr).unwrap()
}

#[test]
fn the_trace_names_the_step_and_the_first_failed_condition_and_is_off_by_default() {
    let on = child_stderr(Some("1"));
    let lines: Vec<Vec<&str>> = on
        .lines()
        .filter(|l| l.starts_with("go-literal\t"))
        .map(|l| l.split('\t').collect())
        .collect();
    let has = |step: &str, why: &str, function: &str| {
        lines
            .iter()
            .any(|f| f[1] == step && f[2] == why && f[4] == function)
    };
    assert!(has("L1", "literal-def", "l1"), "{on}");
    assert!(has("L2", "O2 overlap=O1", "o2"), "{on}");
    assert!(has("L2", "S2 overlap=O2", "s2"), "{on}");
    assert!(has("R", "recall", "r"), "{on}");
    // Every line has file, function, from and to fields.
    assert!(lines.iter().all(|f| f.len() == 7 && f[3] == "pkg/a.go"));
    // Without the variable, or with any value but `1`, the same build writes nothing.
    assert!(!child_stderr(None).contains("go-literal"));
    assert!(!child_stderr(Some("0")).contains("go-literal"));
}
