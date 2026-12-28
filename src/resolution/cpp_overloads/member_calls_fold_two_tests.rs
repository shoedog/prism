use super::{check_with, targets, GTEST};

#[test]
fn call_must_be_in_the_function_body() {
    let rows: &[(&str, &[&str])] = &[
        ("decltype(m(0)) g() { return 0; }", &["a.cc:1", "a.cc:4"]),
        (
            "auto g() -> decltype(m(0)) { return 0; }",
            &["a.cc:1", "a.cc:4"],
        ),
        ("int g(decltype(m(0))) { return 0; }", &["a.cc:1", "a.cc:4"]),
        ("int g(int n = m(0)) { return n; }", &["a.cc:1", "a.cc:4"]),
        (
            "int g() noexcept(m(0) == 2) { return 0; }",
            &["a.cc:1", "a.cc:4"],
        ),
        (
            "template<class T> int g(T) requires (m(0) == 1) { return 0; }",
            &["a.cc:1", "a.cc:4"],
        ),
        (
            "int g(int (&a)[m(0)]) { return a[0]; }",
            &["a.cc:1", "a.cc:4"],
        ),
        ("C() : value(m(0)) {}", &["a.cc:1", "a.cc:4"]),
        (
            "C() try : value(m(0)) {} catch (...) {}",
            &["a.cc:1", "a.cc:4"],
        ),
        ("int g() { return m(0); }", &["a.cc:4!"]),
    ];
    let programs: Vec<_> = rows.iter().map(|(g, expected)| {
        let text = format!("constexpr int m(int) {{ return 1; }}\nstruct C {{\n{g}\n static constexpr int m(int) {{ return 2; }}\n int value;\n}};");
        (*g, text, "m(0)", *expected)
    }).collect();
    check_with(
        &[],
        &programs
            .iter()
            .map(|(name, text, call, expected)| (*name, text.as_str(), *call, *expected))
            .collect::<Vec<_>>(),
    );
}

#[test]
fn local_classes_own_their_lookup() {
    let programs = [
        ("decltype(m(0)) x;", "a.cc:1", "a.cc:3"),
        ("int x = m(0);", "a.cc:1", "a.cc:3"),
        (
            "int g() { return m(0); }\n int m(int) { return 3; }",
            "a.cc:7!",
            "",
        ),
    ];
    for (member, first, second) in programs {
        let text = format!("struct B {{ static constexpr int m(int) {{ return 1; }} }};\nstruct C {{\n static int m(int) {{ return 2; }}\n int g() {{\n struct Local : B {{\n {member}\n }}; return 0; }}\n}};");
        let expected: Vec<_> = [first, second]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect();
        assert_eq!(targets(&[("a.cc", &text)], "m(0)"), expected, "{member}");
    }
}

const FIXTURE: &str = "struct F : testing::Test { int m(int) { return 2; } };";

#[test]
fn macro_wrappers_must_forward_every_use_of_the_argument() {
    let rows = [
        ("", "W(m(0))", "", "", true),
        ("", "W(m(0))", "", "#define W(x) ::x", true),
        ("#include \"wrap.hpp\"\n", "W(m(0))", "", "#define W(x) 0", false),
        ("#include HEADER\n", "W(m(0))", "", "#define W(x) 0", false),
        ("", "ASSERT_LEVELDB_OK(m(0))", "#define ASSERT_LEVELDB_OK(expression) ASSERT_THAT(expression, leveldb::test::IsOK())", "", true),
        ("", "W(0, m(0))", "#define W(a,x) consume(x, inner(x))", "", true),
        ("", "W(m(0))", "#define W(x) consume(x, #x)", "", false),
        ("", "W(m(0))", "#define W(x) consume(x, y ## x)", "", false),
        ("", "W(m(0))", "#define W(x) consume(::x)", "", false),
        ("", "W(m(0))", "#define W(x) consume(x + 1)", "", false),
        ("", "W(m(0))", "#define W consume", "", false),
        ("", "W(m(0))", "#define W(x,...) consume(x)", "", false),
        ("", "W(m(0))", "#define W(x) consume(x)\n#undef/**/ W", "", false),
        ("", "W(m(0))", "#define W(x) consume(x)\n#define W(x) 0", "", false),
        ("#include \"wrap.hpp\"\n", "W(m(0))", "#define W(x) consume(x)", "#define W(x) 0", false),
        ("", "outer(W(m(0)))", "#define outer(x) 0\n#define W(x) consume(x)", "", false),
        ("", "W(m(0))", "#define W(x) OUTER(inner(x))\n#define OUTER(x) 0", "", false),
        ("", "W(m(0))", "#define W(x) B(x)\n#define B(x) C(x)\n#define C(x) D(x)\n#define D(x) consume(x)", "", true),
        ("", "W(m(0))", "#define W(x) B(x)\n#define B(x) C(x)\n#define C(x) D(x)\n#define D(x) E(x)\n#define E(x) consume(x)", "", false),
        ("", "W(m(0))", "#define W(x) B(x)\n#define B(x) W(x)", "", false),
        ("", "m(0)", "#define m 1_func", "", false),
    ];
    let mut failures = Vec::new();
    for (include, call, defs, header, promote) in rows {
        let text = format!("int m(int) {{ return 1; }}\n#include \"gtest/gtest.h\"\n{FIXTURE}\n{include}{defs}\nTEST_F(F,T) {{ {call}; }}\n");
        let found = targets(&[("a.cc", &text), GTEST, ("wrap.hpp", header)], "m(0)");
        let expected = if promote { "a.cc:3!" } else { "a.cc:1!" };
        if found != [expected] {
            failures.push(format!(
                "{include}{defs} / {header} / {call}: {found:?} != {expected}"
            ));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

#[test]
fn placeholder_parameters_are_templates() {
    let rows = [
        ("int m(auto x)", false),
        ("int m(Any auto x)", false),
        ("auto m(int x)", true),
        ("int m(int x = [](auto x) { return x; }(1))", true),
    ];
    for (signature, promote) in rows {
        let text = format!("#include \"gtest/gtest.h\"\ntemplate<class T> concept Any = true;\nstruct F : testing::Test {{\n {signature} {{ return 2; }}\n}};\nTEST_F(F,T) {{ m(0); }}");
        let expected = if promote { vec!["a.cc:4!"] } else { vec![] };
        assert_eq!(
            targets(&[("a.cc", &text), GTEST], "m(0)"),
            expected,
            "{signature}"
        );
    }
}

#[test]
fn unnamed_namespace_components_must_match() {
    for (class_ns, test_ns) in [(false, false), (false, true), (true, false), (true, true)] {
        let scope = |inside, text| {
            if inside {
                format!("namespace {{ {text} }}")
            } else {
                format!("{text}")
            }
        };
        let class = scope(class_ns, FIXTURE);
        let test = scope(test_ns, "TEST_F(F,T) { m(0); }");
        let text =
            format!("#include \"gtest/gtest.h\"\nint m(int) {{ return 1; }}\n{class}\n{test}");
        let expected = if class_ns == test_ns {
            "a.cc:3!"
        } else {
            "a.cc:2!"
        };
        assert_eq!(
            targets(&[("a.cc", &text), GTEST], "m(0)"),
            [expected],
            "{text}"
        );
    }
}

#[test]
fn every_using_declarator_counts() {
    for (using, expected) in [
        ("N::G, N::H", "a.cc:4!"),
        ("N::G, N::F", "a.cc:3!"),
        ("N::F, N::G", "a.cc:3!"),
        ("N::G, N::F, N::H", "a.cc:3!"),
    ] {
        let text = format!("#include \"gtest/gtest.h\"\n#include \"names.hpp\"\nint m(int) {{ return 1; }}\n{FIXTURE}\nnamespace Other {{ using {using}; }}\nTEST_F(F,T) {{ m(0); }}");
        assert_eq!(
            targets(
                &[
                    ("a.cc", &text),
                    GTEST,
                    (
                        "names.hpp",
                        "namespace N { struct F {}; struct G {}; struct H {}; }"
                    )
                ],
                "m(0)"
            ),
            [expected],
            "{using}"
        );
    }
}
