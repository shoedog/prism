use super::*;

#[test]
fn xread_s2_reference_initializer_forms() {
    for (source, window) in [
        ("int*& rp = rhs;", "rhs"),
        ("auto&& r = rhs;", "rhs"),
        ("const T& r{rhs};", "{rhs}"),
        ("auto& [a,b] = rhs;", "rhs"),
        ("int (&r) [[maybe_unused]] = rhs;", "rhs"),
        ("int (&r)[2] {rhs};", "rhs"),
        ("void f(int rhs) { int& r(rhs); }", "(rhs)"),
        (
            "void f(int rhs) { int (&r [[maybe_unused]])(rhs); }",
            "(rhs)",
        ),
    ] {
        probe(source, window, &["rhs"], &["rhs"]);
    }
}

#[test]
fn xread_s2_reference_w020_and_value_controls() {
    let source = include_str!("../../../tests/fixtures/dfg_xread/cpp/w20_reference_binding.cpp");
    compare(source, |old, new| {
        expect_tokens(source, "int& r = o", old, &["r", "r", "o"]);
        assert_eq!(&source[62..63], "o");
        assert_eq!(region(old, 62, 63), region(new, 62, 63));
        assert_eq!(&source[109..110], "r");
        assert!(!region(old, 109, 110).is_empty());
        assert!(region(new, 109, 110).is_empty());
    });
    probe("int n = o;", "o", &["o"], &[]);
    probe("int (*fp)(int& arg) = rhs;", "rhs", &["rhs"], &[]);
    probe("extern int& ext;", "ext;", &["ext"], &["ext"]);
}

#[test]
fn xread_s2_reference_keeps_nested_initializer_contributions() {
    let src = "auto&& l = [] { struct S { int field; }; int n = src; return n; };";
    let start = src.find("[]").unwrap();
    let end = src.rfind('}').unwrap() + 1;
    compare(src, |old, new| {
        // The enclosing declaration visits the field. Manual also captures it independently.
        assert!(!region(old, start, end).is_empty());
        assert_eq!(region(new, start, end), region(old, start, end));
    });
}

#[test]
fn xread_s2_reference_declaration_value_fields() {
    for src in [
        "void f() { if (auto&& r = [] { int n = rhs; }) {} }",
        "struct S { int a, &r = []() -> int& { int n = rhs; return rhs; }(); };",
        "void f(int& r = []() -> int& { int n = rhs; return rhs; }());",
    ] {
        compare(src, |old, new| {
            let at = src.find("= rhs").unwrap() + 2;
            assert!(!region(old, at, at + 3).is_empty(), "{src}");
            assert_eq!(region(new, at, at + 3), region(old, at, at + 3), "{src}");
        });
    }
    let src = "struct S { int &r = rhs, n = [] { int k = value; return k; }(); };";
    probe(src, "value", &["value"], &[]);
}

#[test]
fn xread_s2_reference_init_capture_keeps_name_and_initializer() {
    let fixture = include_str!("../../../tests/fixtures/dfg_prune/cpp/01_escapes.cc");
    probe(fixture, "[&r = x]", &["r", "x"], &["r", "x"]);
    for decl in ["int *&r = x;", "int (&r) [[maybe_unused]] = x;"] {
        probe(decl, "r", &["r", "r"], &["r", "r"]);
    }
    for (capture, legacy, kept) in [
        ("[&r = x]", &["r", "x"][..], &["r", "x"][..]),
        ("[&r = x, y]", &["r", "x", "y"], &["r", "x"]),
        ("[y, & /*c*/ r = x]", &["y", "r", "x"], &["r", "x"]),
        (
            "[&r = (flag ? x : y), z = x2]",
            &["r", "flag", "x", "y", "z", "x2"],
            &["r", "flag", "x", "y"],
        ),
        ("[r = x]", &["r", "x"], &[]),
        ("[r = &x]", &["r", "x"], &[]),
    ] {
        let src = format!(
            "int g; void f(int x, int y, int x2, bool flag) {{ auto l = {capture}() {{ return g; }}; }}"
        );
        probe(&src, capture, legacy, kept);
        probe(&src, "return g", &["return", "g"], &[]);
    }
}

#[test]
fn xread_s2_decision21_macro_typed_declarations_keep_their_initializer() {
    // An in-repo macro in the type position may expand to a reference type.
    for src in [
        "#define REF int&\nvoid f(int src) { REF r = src; r = 5; }",
        "#define REF int&\nvoid f(int src) { const REF r = src; }",
        "#define T1 int\nvoid f(int src) { std::vector<T1> v = src; }",
    ] {
        probe(src, "src;", &["src"], &["src"]);
    }
    probe(
        "#define REF int&\nvoid f(int src) { REF r{src}; }",
        "{src}",
        &["src"],
        &["src"],
    );
    probe(
        "#define REF int&\nvoid f(int src, int bb) { REF r = src, q = bb; }",
        "src, q = bb",
        &["src", "q"],
        &["src", "q"],
    );
    // Review r2 S1: a condition declaration and a field default member
    // initializer. 6cbea184 records no def in either, so nothing is retained
    // and S2 must not add one.
    probe(
        "#define REF int&\nvoid f(int src) { if (REF r = src) {} }",
        "= src)",
        &[],
        &[],
    );
    probe(
        "#define REF int&\nstruct S { int src; REF r = src; };",
        "src; }",
        &[],
        &[],
    );
}

#[test]
fn xread_s2_decision21_deduced_and_aliased_types_stay_out_of_model() {
    // Disclosed until #842: only a macro-named type is retained.
    probe(
        "using R = int&; void f(int src) { R r = src; }",
        "src;",
        &["src"],
        &[],
    );
    probe(
        "void f(int src) { decltype(auto) r = (src); }",
        "(src)",
        &["src"],
        &[],
    );
    probe(
        "#define K 3\nvoid f(int src) { int n = src + K; }",
        "src +",
        &["src"],
        &[],
    );
}
