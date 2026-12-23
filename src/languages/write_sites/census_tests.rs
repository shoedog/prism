//! Census of the Python and Go tables against their grammars (brief section 6, Z1 to Z6) and the
//! cross-check against the binding census `src/ast/value_bindings.rs` (DESIGN 4.4).
use super::census::{
    z1_closed, z2_fields, z3_field_pairs, z4_expressions, z5_totality, z6_slots, Schema,
};
use super::{table, KindClass, Table};
use crate::ast::ParsedFile;
use crate::languages::Language;

const M_PY: &str = include_str!("../../../tests/fixtures/value_feed/matrix/py/m.py");
const M_GO: &str = include_str!("../../../tests/fixtures/value_feed/matrix/go/m.go");
const VALUE_BINDINGS: &str = include_str!("../../ast/value_bindings.rs");

/// The design inputs' probe sources (`briefs/s0a-inputs/probe`), inlined.
const PROBE_A_PY: &str = "def f(p0, d, *args, k=1, **kw):\n    x = source()\n    x: int = 5\n    y: int\n    for i, (a, b) in pairs(x):\n        sink(i, a, b)\n    with open(x) as (g, h), lock:\n        pass\n    try:\n        pass\n    except E as e:\n        sink(e)\n    [z for z in x if z]\n    t = d[x]\n    t = x if x else 0\n    import os\n    def inner(): pass\n    del x\n    match x:\n        case [m, n]:\n            sink(m)\n    u = (w := x) + 1\n    self.v, q = x, 2\n    t = not x\n    t = yield x\n    global G\n    G = x\n    t = [*x, 1]\n    t = f(*x, **d)\n    t = lambda q=x: q\n";
const PROBE_B_PY: &str = "def f(p0, d, *args, k=1, **kw):\n    try:\n        pass\n    except E as e:\n        sink(e)\n    except (A, B) as e2:\n        pass\n    with open(x) as (g, h), lock:\n        pass\n    with (open(x) as g2, lock as l2):\n        pass\n    y: int\n    t = yield x\n    t = lambda q=x: q\n    for i, (a, b) in pairs(x):\n        pass\n    t = [z for z in x if z]\n    t = f(*x, k=1, **d)\n    a.b, c[i] = x\n    t = x[1:n]\n    print(x)\n";
const PROBE_A_GO: &str = "package p\n\nfunc inc(p0 int) {\n\ti := source()\n\ti++\n\tsink(i)\n}\n\nfunc aug(p0 int, o *O, m map[string]int, ch chan int) {\n\tx := source()\n\to.n += x\n\t*o = x\n\tm[x] = 1\n\tv, ok := m[x]\n\ty := <-ch\n\tvar a, b int = x, 2\n\tconst c = 3\n\tswitch z := x.(type) {\n\tcase int:\n\t\tsink(z)\n\t}\n\tselect {\n\tcase w := <-ch:\n\t\tsink(w)\n\t}\n\tfor i := 0; i < x; i++ {\n\t\tsink(i)\n\t}\n\tt := T{Name: x, k: x}\n\tmm := map[string]int{x: 1}\n\tu := x.(string)\n\tsink(v, ok, y, a, b, c, t, mm, u)\n}\n\nfunc named(p0 int) (res int, err error) {\n\tres = p0\n\treturn\n}\n";

fn check(errors: Vec<String>) {
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}

fn tab(language: Language) -> &'static Table {
    table(language).unwrap_or_else(|| panic!("no write-site table for {language:?}"))
}

#[test]
fn z1_python_kinds_closed() {
    check(z1_closed(
        tab(Language::Python),
        &Schema::of(Language::Python),
    ));
}

#[test]
fn z1_go_kinds_closed() {
    check(z1_closed(tab(Language::Go), &Schema::of(Language::Go)));
}

#[test]
fn z2_fields_exist() {
    for language in [Language::Python, Language::Go] {
        check(z2_fields(tab(language), &Schema::of(language)));
    }
}

#[test]
fn z3_field_pairs_are_sites_or_declared() {
    for language in [Language::Python, Language::Go] {
        check(z3_field_pairs(tab(language), &Schema::of(language)));
    }
}

#[test]
fn z4_expression_kinds_have_rules() {
    check(z4_expressions(
        tab(Language::Python),
        &Schema::of(Language::Python),
        &["expression", "primary_expression"],
    ));
    check(z4_expressions(
        tab(Language::Go),
        &Schema::of(Language::Go),
        &["_expression"],
    ));
}

/// Z6: the generated slot tables classify every slot an identifier-like leaf can occupy in the
/// pinned grammars, and hold no stale row.
#[test]
fn z6_slot_tables_cover_the_grammars() {
    for language in [Language::Python, Language::Go] {
        check(z6_slots(tab(language), &Schema::of(language)));
    }
}

#[test]
fn z5_totality_on_real_trees() {
    for (path, src, language) in [
        ("m.py", M_PY, Language::Python),
        ("a.py", PROBE_A_PY, Language::Python),
        ("b.py", PROBE_B_PY, Language::Python),
        ("m.go", M_GO, Language::Go),
        ("a.go", PROBE_A_GO, Language::Go),
    ] {
        let parsed = ParsedFile::parse(path, src, language).unwrap();
        let errors = z5_totality(tab(language), parsed.tree.root_node(), src.as_bytes());
        assert!(errors.is_empty(), "{path}:\n{}", errors.join("\n"));
    }
}

/// Control (passes before and after the tables land): languages without a table.
#[test]
fn z6_control_no_table_for_other_languages() {
    for language in [
        Language::Rust,
        Language::Lua,
        Language::Bash,
        Language::Terraform,
        Language::C,
        Language::Cpp,
        Language::Java,
    ] {
        assert!(
            table(language).is_none(),
            "{language:?} must have no table in S0a"
        );
    }
}

/// Every binding kind of `value_bindings.rs` (Python, Go) has a disposition: a site, a deferred
/// region or an unmodelled binding (DESIGN 4.4: "the census test also has to give a disposition to
/// every binding kind of the two censuses the code already holds").
#[test]
fn value_bindings_kinds_have_a_disposition() {
    let mut kinds: Vec<(Language, String)> = Vec::new();
    for (tag, language) in [
        ("Language::Python,", Language::Python),
        ("Language::Go,", Language::Go),
    ] {
        let mut rest = VALUE_BINDINGS;
        while let Some(at) = rest.find(tag) {
            rest = &rest[at + tag.len()..];
            let arm = &rest[..rest.find(')').unwrap_or(rest.len())];
            for quoted in arm.split('"').skip(1).step_by(2) {
                kinds.push((language, quoted.to_string()));
            }
        }
    }
    for kind in ["function_definition", "lambda"] {
        kinds.push((Language::Python, kind.to_string()));
    }
    for kind in ["function_declaration", "method_declaration", "func_literal"] {
        kinds.push((Language::Go, kind.to_string()));
    }
    assert!(
        kinds.len() > 20,
        "the scan found the census arms: {kinds:?}"
    );
    for (language, kind) in kinds {
        let class = tab(language).class_of(&kind);
        assert!(
            matches!(
                class,
                Some(KindClass::Site | KindClass::Deferred | KindClass::BindingUnmodelled)
            ),
            "{language:?} {kind}: {class:?}"
        );
    }
}
