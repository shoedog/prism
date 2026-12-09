//! The slice-0 oracle covers Java rows `J-01..J-06`. The `EXPECT base:disposition:rule` tokens in
//! `tests/fixtures/alias_twin_java/*.java` pin its answers, re-checked against `classify.py`
//! through the survey diagnostic. J-07 (#818 S5-A0) has no oracle row. The tests here pin its
//! update-operand dispositions and check which defs the producer emits at a binding write.
use super::{Disposition, TwinPolicy};
use crate::access_path::AccessPath;
use crate::ast::{ParsedFile, PathSpan};
use crate::cpg::FlowConfidence;
use crate::data_flow::build::{FileRefs, Producer};
use crate::data_flow::VarAccessKind;
use crate::languages::Language;
use std::collections::{BTreeMap, BTreeSet};

fn parse(source: &str) -> ParsedFile {
    ParsedFile::parse("A.java", source, Language::Java).unwrap()
}

fn disposition_name(d: Disposition) -> &'static str {
    match d {
        Disposition::BindingWrite => "binding-write",
        Disposition::StorageWrite => "storage-write",
        Disposition::Unsupported => "unsupported",
    }
}

/// `line -> {"base:disposition:rule"}` for every lvalue span of every owner of the file.
fn classified(parsed: &ParsedFile) -> BTreeMap<usize, BTreeSet<String>> {
    let mut out: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
    for func in parsed.all_functions() {
        let (start, end) = parsed.node_line_range(&func);
        let lines: BTreeSet<usize> = (start..=end).collect();
        for span in parsed.assignment_lvalue_spans_on_lines(&func, &lines) {
            let c = super::java::classify(parsed, &span);
            out.entry(span.line).or_default().insert(format!(
                "{}:{}:{}",
                span.path,
                disposition_name(c.disposition),
                c.rule
            ));
        }
    }
    out
}

fn expected_tokens(source: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    for (i, line) in source.lines().enumerate() {
        if let Some(pos) = line.find("EXPECT ") {
            for token in line[pos + "EXPECT ".len()..].split_whitespace() {
                out.push((i + 1, token.to_string()));
            }
        }
    }
    out
}

fn check_fixture(name: &str, source: &str) {
    let got = classified(&parse(source));
    for (i, line) in source.lines().enumerate() {
        if let Some((_, path)) = line.split_once("EXPECT_ABSENT ") {
            let prefix = format!("{}:", path.trim());
            assert!(!got
                .get(&(i + 1))
                .is_some_and(|s| s.iter().any(|t| t.starts_with(&prefix))));
        }
    }
    let expected = expected_tokens(source);
    assert!(expected.len() >= 10, "{name}: fixture pins too little");
    let missing: Vec<_> = expected
        .iter()
        .filter(|(line, token)| !got.get(line).is_some_and(|set| set.contains(token)))
        .map(|(line, token)| format!("{name}:{line} {token} (got {:?})", got.get(line)))
        .collect();
    assert!(missing.is_empty(), "{missing:#?}");
}

#[test]
fn oracle_pinned_cases_j() {
    check_fixture(
        "J.java",
        include_str!("../../../../tests/fixtures/alias_twin_java/J.java"),
    );
}

#[test]
fn oracle_pinned_cases_j2() {
    check_fixture(
        "J2.java",
        include_str!("../../../../tests/fixtures/alias_twin_java/J2.java"),
    );
}

fn dispositions(source: &str, line: usize) -> BTreeSet<String> {
    classified(&parse(source)).remove(&line).unwrap_or_default()
}

// ---- the oracle's unit cases for the Java rows (`classifier/unit_cases.py`) ----

#[test]
fn unit_visible_local_is_a_binding_write() {
    let src = "class A { void t(S o) {\n S f = o;\n f = o;\n} }\n";
    assert!(dispositions(src, 3).contains("f:binding-write:J-01"));
}

#[test]
fn unit_same_named_local_in_another_block_is_unsupported() {
    let src = "class A { void t(S o) {\n { S f = o; }\n f = o;\n} }\n";
    assert!(dispositions(src, 3).contains("f:unsupported:J-01"));
}

#[test]
fn unit_declaration_after_the_use_is_unsupported() {
    let src = "class A { S f; void t(S o) {\n f = o;\n S f = o;\n} }\n";
    assert!(dispositions(src, 2).contains("f:unsupported:J-01"));
    assert!(dispositions(src, 3).contains("f:binding-write:J-02"));
}

// ---- scoping and negatives (stricter than, never looser than, the oracle) ----

// Standalone updates need not emit an lvalue span. Exercise the classifier at the
// operand's bytes independently of extraction, which the producer test covers below.
fn assert_update_span(src: &str, spelling: &str, disposition: Disposition, rule: &str) {
    let parsed = parse(src);
    assert_eq!(parsed.parse_error_count, 0, "{src}");
    let start_byte = src.rfind(spelling).unwrap();
    let span = PathSpan {
        path: AccessPath::from_expr(spelling),
        line: parsed.line_for_byte(start_byte),
        start_byte,
        end_byte: start_byte + spelling.len(),
    };
    let got = super::java::classify(&parsed, &span);
    assert_eq!((got.disposition, got.rule), (disposition, rule), "{src}");
}

#[test]
fn local_update_operands_are_binding_writes() {
    for update in ["u++", "++u", "u--", "--u"] {
        let src = format!("class A {{ void f(int o) {{ int u = o; {update}; }} }}");
        assert_update_span(&src, "u", Disposition::BindingWrite, "J-07");
    }
}

#[test]
fn a_parameter_update_is_a_binding_write() {
    let src = "class A { void f(int u, int o) { u = o; u++; } }";
    assert_update_span(src, "u", Disposition::BindingWrite, "J-07");
}

#[test]
fn an_implicit_field_update_has_no_visible_binding() {
    let src = "class A { int u; void f(int o) { { int u = o; } u = o; u++; } }";
    assert_update_span(src, "u", Disposition::Unsupported, "J-07");
}

#[test]
fn a_parenthesized_update_operand_stays_unsupported() {
    let src = "class A { void f(int o) { int u = o; (u)++; } }";
    assert_update_span(src, "(u)", Disposition::Unsupported, "X-UNRECOGNISED");
    assert_update_span(src, "u", Disposition::Unsupported, "X-READ");
}

#[test]
fn field_and_array_update_operands_stay_unsupported() {
    for (operand, inner_rule) in [
        ("this.u", "X-UNRECOGNISED"),
        ("o.u", "X-UNRECOGNISED"),
        ("a[u]", "X-READ"),
    ] {
        let src = format!(
            "class A {{ int u; void f(A o, int off, int[] a) {{ int u = off; {operand}++; }} }}"
        );
        assert_update_span(&src, operand, Disposition::Unsupported, "X-UNRECOGNISED");
        assert_update_span(&src, "u", Disposition::Unsupported, inner_rule);
    }
}

#[test]
fn implicit_field_and_static_field_assignment_are_unsupported() {
    let src = "class A { S fld; static S sfld; void t(S o) {\n fld = o;\n sfld = o;\n} }\n";
    assert!(dispositions(src, 2).contains("fld:unsupported:J-01"));
    assert!(dispositions(src, 3).contains("sfld:unsupported:J-01"));
}

#[test]
fn a_local_after_the_loop_does_not_leak_out_of_a_for_each_or_a_for_init() {
    // The oracle's scope for these declarations is the enclosing block (a field of the same name
    // assigned after the loop would be read as a local binding). The scoped walk does not.
    let src = "class A { S e; S i; void t(S o, S[] arr) {\n for (S e : arr) { e = o; }\n e = o;\n for (S i = o; i != null; i = o) { }\n i = o;\n} }\n";
    assert!(dispositions(src, 2).contains("e:binding-write:J-01"));
    assert!(dispositions(src, 3).contains("e:unsupported:J-01"));
    assert!(dispositions(src, 4).contains("i:binding-write:J-01"));
    assert!(dispositions(src, 5).contains("i:unsupported:J-01"));
}

#[test]
fn a_catch_parameter_and_try_resource_do_not_leak_out_of_their_statement() {
    let src = "class A { S ex; S r; void t(S o) {\n try (S r = o) { r = o; } catch (E ex) { ex = o; }\n ex = o;\n r = o;\n} }\n";
    let line2 = dispositions(src, 2);
    assert!(line2.contains("r:binding-write:J-01"), "{line2:?}");
    assert!(line2.contains("ex:binding-write:J-01"), "{line2:?}");
    assert!(dispositions(src, 3).contains("ex:unsupported:J-01"));
    assert!(dispositions(src, 4).contains("r:unsupported:J-01"));
}

#[test]
fn an_anonymous_class_field_shadows_the_enclosing_local() {
    // The oracle reports the enclosing local's declaration as visible inside the anonymous class
    // body (binding-write). The assignment writes the anonymous class's own field.
    let src = "class A { void t(S o) {\n S s = o;\n Object x = new Object() { S s; void m() {\n s = o;\n } };\n} }\n";
    let line4 = dispositions(src, 4);
    assert!(line4.contains("s:unsupported:J-01"), "{line4:?}");
    assert!(
        !line4.iter().any(|t| t.starts_with("s:binding-write")),
        "{line4:?}"
    );
}

#[test]
fn lambda_parameter_syntax_determines_declaration_evidence() {
    let src = "class A { void t(S o) {
  Consumer<S> a = p -> { p = o; };
  Consumer<S> b = (S q) -> { q = o; };
  Consumer<S> c = (var r) -> { r = o; };
  BiConsumer<S, S> d = (p, q) -> { p = o; };
  Consumer<S> e = (p) -> { p = o; };
} }";
    let rows = classified(&parse(src));
    assert!(rows[&2].contains("p:unsupported:J-01"));
    assert!(rows[&3].contains("q:binding-write:J-01"));
    assert!(rows[&4].contains("r:binding-write:J-01"));
    assert!(rows[&5].contains("p:unsupported:J-01"));
    assert!(rows[&6].contains("p:unsupported:J-01"));
}

#[test]
fn a_declaration_without_initialiser_and_a_field_declarator_rows() {
    let src = "class A { S fld = null;\n void t(S o) {\n S late;\n late = o;\n} }\n";
    // The field declarator is outside any owner: only the local rows are reachable here.
    assert!(dispositions(src, 3).contains("late:binding-write:J-03"));
    assert!(dispositions(src, 4).contains("late:binding-write:J-01"));
}

#[test]
fn storage_writes_through_a_visible_local_are_storage_and_unknown_bases_are_not() {
    let src = "class A { S fld; void t(S o, int[] arr) {\n S u = o;\n u.f = 1;\n arr[0] = 2;\n fld.f = 3;\n fld2[1] = 4;\n} }\n";
    assert!(dispositions(src, 3).contains("u.f:storage-write:J-05"));
    assert!(dispositions(src, 4).contains("arr[]:storage-write:J-06"));
    assert!(dispositions(src, 5).contains("fld.f:unsupported:J-05"));
    assert!(dispositions(src, 6).contains("fld2[]:unsupported:J-06"));
}

#[test]
fn read_positions_are_never_binding_writes() {
    let src =
        "class A { void t(S o) {\n S k = o;\n int x = foo(k);\n int y = k + 1;\n S z = (k);\n} }\n";
    for line in [3, 4, 5] {
        assert!(
            !dispositions(src, line).iter().any(|t| t.starts_with("k:")),
            "line {line}: {:?}",
            dispositions(src, line)
        );
    }
    assert!(dispositions(src, 2).contains("k:binding-write:J-02"));
    let graph = refs(src);
    let byte = src.find("k = o").unwrap();
    assert!(graph
        .defs
        .values()
        .flatten()
        .any(|d| d.path.base == "k" && d.start_byte == byte && d.end_byte == byte + 1));
    for line in [3, 4, 5] {
        assert!(
            graph
                .uses
                .values()
                .flatten()
                .any(|u| u.path.base == "k" && u.line == line),
            "missing read Use on line {line}"
        );
    }
}

// ---- the policy and the producer effect ----

fn policy_bytes(parsed: &ParsedFile) -> BTreeSet<usize> {
    let mut out = BTreeSet::new();
    for func in parsed.all_functions() {
        let (start, end) = parsed.node_line_range(&func);
        let lines: BTreeSet<usize> = (start..=end).collect();
        let (alias_map, raw) = Producer::build_alias_map(parsed, &func, &lines);
        let spans = parsed.assignment_lvalue_spans_on_lines(&func, &lines);
        let policy = TwinPolicy::for_owner(parsed, &func, &spans, &alias_map, &raw);
        out.extend(
            spans
                .iter()
                .map(|s| s.start_byte)
                .filter(|b| policy.suppresses_span(*b)),
        );
    }
    out
}

#[test]
fn the_policy_suppresses_exactly_the_binding_write_occurrences() {
    let src =
        "class A { S fld; void t(S o, S q) {\n S u = o;\n u = q;\n u.f = 1;\n fld = o;\n} }\n";
    let parsed = parse(src);
    let lines: Vec<usize> = policy_bytes(&parsed)
        .into_iter()
        .map(|b| parsed.line_for_byte(b))
        .collect();
    assert_eq!(lines, vec![2, 3], "declaration and reassignment of u only");
}

#[test]
fn other_languages_get_an_empty_policy() {
    let lua = "local function t(o, q)\n local u = o\n u = q\n u.f = 1\nend\n";
    let parsed = ParsedFile::parse("a.lua", lua, Language::Lua).unwrap();
    assert!(policy_bytes(&parsed).is_empty(), "a.lua");
}

fn refs(source: &str) -> FileRefs {
    let parsed = parse(source);
    Producer::file_refs(&"A.java".to_string(), &parsed)
}

/// Alias twins: Defs of another path sitting at the very bytes of a Def of `alias`.
fn twins(r: &FileRefs, alias: &str) -> Vec<(String, usize)> {
    let all: Vec<_> = r
        .defs
        .values()
        .flatten()
        .filter(|d| d.kind == VarAccessKind::Def)
        .collect();
    let starts: BTreeSet<usize> = all
        .iter()
        .filter(|d| d.path.base == alias)
        .map(|d| d.start_byte)
        .collect();
    all.iter()
        .filter(|d| d.path.base != alias && starts.contains(&d.start_byte))
        .map(|d| (d.path.to_string(), d.line))
        .collect()
}

#[test]
fn a_first_declarator_update_mints_no_target_def() {
    // The target is a local with a real def: Java formals carry no def -> use edges in this
    // producer, so a parameter target would have nothing to observe.
    let src =
        "class A {\n void f() {\n int off = seed();\n int i = off;\n int n = i++;\n use(off);\n }\n}";
    let r = refs(src);
    let update = src.find("i++").unwrap();
    let mut defs = r.defs.values().flatten();
    assert!(
        defs.clone()
            .any(|d| d.path.base == "i" && d.start_byte == update && d.end_byte == update + 1),
        "{:?}",
        r.defs
    );
    // Base mints a twin def of `off` at the update's bytes (line 5) with edges into every read of off.
    assert!(
        !defs.any(|d| d.path.base == "off" && d.line == 5),
        "{:?}",
        r.defs
    );
    assert!(
        !r.edges
            .iter()
            .any(|e| e.from.path.base == "off" && e.from.line == 5),
        "{:?}",
        r.edges
    );
    let edge = r
        .edges
        .iter()
        .find(|e| {
            e.from.path.base == "off"
                && e.from.line == 3
                && e.to.path.base == "off"
                && e.to.line == 6
        })
        .expect("the declaration of off must reach use(off)");
    assert_eq!(
        r.labels.get(&(edge.from.clone(), edge.to.clone())),
        Some(&FlowConfidence::Exact)
    );
}

fn refs_with_suppressed_u_twin(src: &str, operand: usize) -> FileRefs {
    let parsed = parse(src);
    let r = Producer::file_refs(&"A.java".to_string(), &parsed);
    let names: BTreeSet<_> = r
        .defs
        .values()
        .flatten()
        .filter(|d| d.start_byte == operand && d.end_byte == operand + 1)
        .map(|d| d.path.base.as_str())
        .collect();
    assert_eq!(names, BTreeSet::from(["u"]), "defs at the update operand");
    assert!(
        policy_bytes(&parsed).contains(&operand),
        "missing binding-write policy at update operand byte {operand}"
    );
    r
}

fn assert_exact_declaration_edge_to_id_argument(expression: &str) {
    let src = format!(
        "class A {{
  static int id(int x) {{ return x; }}
  static int f() {{
    int o = 1;
    int u = o;
    int n = {expression};
    return n;
  }}
}}"
    );
    let r = refs_with_suppressed_u_twin(&src, src.find("u++").unwrap());

    let declaration = src.find("o = 1").unwrap();
    let argument = src.find("id(o)").unwrap() + "id(".len();
    let edge = r
        .edges
        .iter()
        .find(|e| {
            e.from.path.base == "o"
                && e.from.line == 4
                && e.from.start_byte == declaration
                && e.from.end_byte == declaration + 1
                && e.to.path.base == "o"
                && e.to.line == 6
                && e.to.start_byte == argument
                && e.to.end_byte == argument + 1
        })
        .expect("edge from the declaration of o to the argument of id(o)");
    assert_eq!(
        r.labels.get(&(edge.from.clone(), edge.to.clone())),
        Some(&FlowConfidence::Exact)
    );
}

#[test]
fn known_residual_1063_overwritten_declaration_has_an_exact_edge() {
    // Main's Java RD has no same-statement order check (#1063). The removed twin used to
    // doubt this edge by accident. The edge is wrong because id(o) reads 7.
    // When #1063 is fixed, flip the assertion to require that this edge is no longer Exact.
    assert_exact_declaration_edge_to_id_argument("(o = 7) + u++ + id(o)");
}

#[test]
fn read_before_overwrite_correctly_has_an_exact_declaration_edge() {
    // id(o) reads the declared value 1 before the assignment to o.
    assert_exact_declaration_edge_to_id_argument("id(o) + u++ + (o = 7)");
}

#[test]
fn a_boxed_enhanced_for_decrement_mints_no_target_def() {
    let src = "class A {
  static void use(int n) {}
  static int f(java.util.List<Integer> xs, Integer o) {
    for (Integer u : xs) {
      u = o;
      int n = --u;
      use(n);
    }
    return 0;
  }
}";
    refs_with_suppressed_u_twin(src, src.find("--u").unwrap() + "--".len());
}

#[test]
fn a_var_lambda_parameter_update_mints_no_target_def() {
    let src = "class A {
  static java.util.function.IntUnaryOperator f(int o) {
    return (var u) -> {
      u = o;
      int n = u++;
      return n;
    };
  }
}";
    refs_with_suppressed_u_twin(src, src.find("u++").unwrap());
}

#[test]
fn a_binding_write_mints_no_target_def_or_edge_but_keeps_the_alias_defs() {
    let src = "class A { void t(S o, S q) {\n S u = o;\n u = q;\n use(o);\n use(u);\n} }\n";
    let r = refs(src);
    assert!(twins(&r, "u").is_empty(), "{:?}", twins(&r, "u"));
    // The alias binding's own defs and their edges to the read of u remain.
    assert!(r
        .edges
        .iter()
        .any(|e| e.from.path.base == "u" && e.from.line == 3 && e.to.line == 5));
    // Emission-site pin: no edge leaves a path other than the alias from the bytes of the
    // binding-write occurrence `u` of `u = q;` (the flow-insensitive alias map resolves `u` to `q`
    // here; the RHS read's own `Def(q)`, at other bytes, stays).
    let write_byte = src.find("u = q").unwrap();
    assert!(
        !r.edges
            .iter()
            .any(|e| e.from.path.base != "u" && e.from.start_byte == write_byte),
        "{:?}",
        r.edges
    );
}

#[test]
fn a_storage_write_through_the_alias_keeps_its_target_twin() {
    let src = "class A { void t(S o) {\n S u = o;\n u.f = 1;\n use(o.f);\n} }\n";
    let r = refs(src);
    assert_eq!(twins(&r, "u"), vec![("o.f".to_string(), 3)], "{:?}", r.defs);
    assert!(
        r.edges.iter().any(|e| e.from.path.base == "o"
            && e.from.path.has_fields()
            && e.from.line == 3
            && e.to.line == 4),
        "write-through edge o.f@3 -> o.f@4 must survive: {:?}",
        r.edges
    );
}

#[test]
fn an_unsupported_occurrence_keeps_its_twin() {
    // `fld` has no local declaration: an implicit field, kept exactly as before.
    let src = "class A { S fld; void t(S o) {\n fld = o;\n use(o);\n} }\n";
    let r = refs(src);
    assert_eq!(twins(&r, "fld"), vec![("o".to_string(), 2)], "{:?}", r.defs);
    assert!(
        r.edges
            .iter()
            .any(|e| e.from.path.base == "o" && e.from.line == 2 && e.to.line == 3),
        "{:?}",
        r.edges
    );
}

// ---- refusal R1: member-name tokens spelled like the alias target ----

fn suppressed_lines(src: &str) -> Vec<usize> {
    let parsed = parse(src);
    policy_bytes(&parsed)
        .into_iter()
        .map(|b| parsed.line_for_byte(b))
        .collect()
}

#[test]
fn a_method_named_like_the_target_keeps_the_update_twin() {
    let src = "class A { void f(int off, R r) {\n int i = off;\n int n = i++;\n r.off();\n} }";
    assert!(twins(&refs(src), "i").contains(&("off".to_string(), 3)));
}

#[test]
fn a_method_name_token_of_the_target_spelling_refuses_the_removal() {
    // `size` is the alias target; `.size()` is a token the occurrence extraction cannot tell from
    // the variable, so the twin stays (today's behaviour) for this owner.
    let with_token = "class A { Integer size; int f(R r) {\n Integer result = size;\n result = 3;\n return g(r).size();\n} }\n";
    assert!(
        suppressed_lines(with_token).is_empty(),
        "{:?}",
        suppressed_lines(with_token)
    );
    let without = "class A { Integer size; int f(R r) {\n Integer result = size;\n result = 3;\n return g(r).count();\n} }\n";
    assert_eq!(suppressed_lines(without), vec![2, 3]);
}

#[test]
fn another_objects_member_name_refuses_but_this_member_does_not() {
    let other =
        "class A { S key; void f(N node) {\n S k = key;\n k = mk();\n use(node.key);\n} }\n";
    assert!(suppressed_lines(other).is_empty());
    let this_member =
        "class A { S key; void f(N node) {\n S k = key;\n k = mk();\n use(this.key);\n} }\n";
    assert_eq!(suppressed_lines(this_member), vec![2, 3]);
    let method_ref = "class A { S key; void f() {\n S k = key;\n k = mk();\n run(A::key);\n} }\n";
    assert!(suppressed_lines(method_ref).is_empty());
}

#[test]
fn the_refusal_is_per_target_spelling() {
    // `size` is refused (a `.size()` token); `other` has no token and is still removed.
    let src = "class A { S size; S other; void f(R r) {\n S a = size;\n a = mk();\n S b = other;\n b = mk();\n g(r.size());\n} }\n";
    assert_eq!(suppressed_lines(src), vec![4, 5]);
}
