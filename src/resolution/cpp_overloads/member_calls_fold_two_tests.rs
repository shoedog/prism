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
        ("", "W(m(0))", "", "#define W(x) ::x", false),
        (
            "#include \"wrap.hpp\"\n",
            "W(m(0))",
            "",
            "#define W(x) 0",
            false,
        ),
        ("#include HEADER\n", "W(m(0))", "", "#define W(x) 0", false),
        (
            "",
            "ASSERT_LEVELDB_OK(m(0))",
            "#define ASSERT_LEVELDB_OK(expression) ASSERT_THAT(expression, leveldb::test::IsOK())",
            "",
            true,
        ),
        (
            "",
            "W(0, m(0))",
            "#define W(a,x) consume(x, inner(x))",
            "",
            true,
        ),
        ("", "W(m(0))", "#define W(x) consume(x, #x)", "", false),
        ("", "W(m(0))", "#define W(x) consume(x, y ## x)", "", false),
        ("", "W(m(0))", "#define W(x) consume(::x)", "", false),
        ("", "W(m(0))", "#define W(x) consume(x + 1)", "", false),
        ("", "W(m(0))", "#define W consume", "", false),
        ("", "W(m(0))", "#define W(x,...) consume(x)", "", false),
        (
            "",
            "W(m(0))",
            "#define W(x) consume(x)\n#undef/**/ W",
            "",
            true,
        ),
        (
            "",
            "W(m(0))",
            "#define W(x) consume(x)\n#define W(x) 0",
            "",
            false,
        ),
        (
            "#include \"wrap.hpp\"\n",
            "W(m(0))",
            "#define W(x) consume(x)",
            "#define W(x) 0",
            false,
        ),
        (
            "",
            "outer(W(m(0)))",
            "#define outer(x) 0\n#define W(x) consume(x)",
            "",
            false,
        ),
        (
            "",
            "W(m(0))",
            "#define W(x) OUTER(inner(x))\n#define OUTER(x) 0",
            "",
            false,
        ),
        (
            "",
            "W(m(0))",
            "#define W(x) B(x)\n#define B(x) consume(x)",
            "",
            false,
        ),
        ("", "m(0)", "#define m 1_func", "", false),
        ("", "m(0)", "#undef m", "", true),
        (
            "",
            "W(m(0))",
            "#define W(x) PICK()(x)\n#define PICK() DROP\n#define DROP(x) 0",
            "",
            false,
        ),
        (
            "",
            "W(m(0))",
            "#define W(x) CAT(USE_, 0)(x)\n#define CAT(a,b) a ## b\n#define USE_0(x) ::x",
            "",
            false,
        ),
        (
            "",
            "PICK()(m(0))",
            "#define PICK() DROP\n#define DROP(x) 0",
            "",
            false,
        ),
        ("", "factory()(m(0))", "", "", true),
        (
            "",
            "DROP EMPTY (m(0))",
            "#define EMPTY\n#define DROP(x) 0",
            "",
            false,
        ),
        ("", "W(m(0))", "#define W(x) (x)", "", false),
        (
            "",
            "W(m(0))",
            "#define W(x) consume(x) + FLAG\n#define FLAG 0",
            "",
            false,
        ),
        ("", "W(m(0))", "#define W(x) obj.consume(x)", "", false),
        ("", "W(m(0))", "#define W(x) consume(x, # FLAG)", "", false),
        ("", "ns::W(m(0))", "#define W(x) consume(x)", "", true),
        ("", "obj.W(m(0))", "#define W(x) consume(x)", "", true),
        ("", "ns::consume(m(0))", "#define W(x) 0", "", true),
        ("", "obj.consume(m(0))", "#define W(x) 0", "", true),
        ("", "if (m(0)) {}", "#define W(x) 0", "", true),
        ("", "W(m(0))", "", "#define", false),
        ("", "int W(decltype(m(0)))", "#define W(x) n", "", false),
        ("", "int n(decltype(m(0)))", "#define W(x) 0", "", true),
        ("", "BAD(); (m(0))", "#define BAD() 0", "", true),
        (
            "",
            "if (true) { BAD(); } (m(0))",
            "#define BAD() 0",
            "",
            true,
        ),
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

#[test]
fn wrappers_in_headers_see_includer_definitions() {
    let header = "inline int m(int) { return 1; }
struct C {
 int m(int) { return 2; }
 int g() { return W(m(0)); }
};";
    for (includer, extra, promote) in [
        (
            "#include \"evil.h\"\n#include \"a.hpp\"",
            "#define W(x) ::x",
            false,
        ),
        (
            "#include \"evil.h\"\n#include \"a.hpp\"",
            "#define W(x) consume(x)",
            true,
        ),
        ("#define W(x) ::x\n#include \"a.hpp\"", "", false),
        ("#define W(x) 0\n#include \"a.hpp\"", "", false),
        ("#include \"a.hpp\"", "", true),
    ] {
        let expected: &[&str] = if promote {
            &["a.hpp:3!"]
        } else {
            &["a.hpp:1!"]
        };
        assert_eq!(
            targets(
                &[("a.hpp", header), ("b.cc", includer), ("evil.h", extra)],
                "m(0)"
            ),
            expected,
            "{includer} / {extra}"
        );
    }

    for (wrapper, expected) in [("DROP", &["a.cc:1!"][..]), ("consume", &["a.cc:5!"][..])] {
        let text = format!(
            "int m(int) {{ return 1; }}\n#define DROP(x) 0\nint run() {{
 return {wrapper}(([]{{ struct C {{
  int m(int) {{ return 2; }}
  int g() {{ return m(0); }}
 }}; return C{{}}.g(); }}()));
}}"
        );
        assert_eq!(targets(&[("a.cc", &text)], "m(0)"), expected, "{wrapper}");
    }
}

#[test]
fn wrapper_directives_cannot_choose_the_argument_slot() {
    let source = "#include \"gtest/gtest.h\"
int m(int) { return 1; }
struct F : testing::Test {
 int m(int) { return 2; }
};
#define W(a,b,c) do { ::b; consume(a,c); } while (0)
#define FORWARD(a,b,c) consume(a,b,c)
TEST_F(F,T) {
 W(
#ifdef X
  foo,
#else
  bar,
#endif
  m(0), other);
}";
    for (text, expected) in [
        (source.to_owned(), "a.cc:2!"),
        (source.replace("\n W(", "\n FORWARD("), "a.cc:2!"),
        (
            source
                .replace("\n W(", "\n FORWARD(")
                .replace("#ifdef X\n  foo,\n#else\n  bar,\n#endif", "foo,"),
            "a.cc:4!",
        ),
    ] {
        assert_eq!(
            targets(&[("a.cc", &text), GTEST], "m(0)"),
            [expected],
            "{text}"
        );
    }
}

#[test]
fn vendored_google_test_wrappers_are_transparent() {
    let source = "#include \"gtest/gtest.h\"
int m(int) { return 1; }
struct F : testing::Test { int m(int) { return 2; } };
TEST_F(F,T) { ASSERT_EQ(m(0), 2); }";
    let gtest = (
        "vendor/include/gtest/gtest.h",
        "namespace testing { struct Test {}; };
#define TEST_F(F,N) struct F ## N : F { void TestBody(); }; void F ## N::TestBody()
#define ASSERT_EQ(a,b) GTEST_EQ(a,b)
#define GTEST_EQ(a,b) GTEST_CHECK(a,b)
#define GTEST_CHECK(a,b) consume(a,b,#a)",
    );
    let leveldb = source.replace(
        "TEST_F(F,T) { ASSERT_EQ(m(0), 2); }",
        "#include \"gmock/gmock-matchers.h\"\n#define ASSERT_LEVELDB_OK(expression) ASSERT_THAT(expression, leveldb::test::IsOK())\nTEST_F(F,T) { ASSERT_LEVELDB_OK(m(0)); }",
    );
    let mut failures = Vec::new();
    for (files, expected) in [
        (vec![("a.cc", source)], "a.cc:3!"),
        (
            vec![
                ("a.cc", &leveldb),
                gtest,
                (
                    "vendor/include/gmock/gmock-matchers.h",
                    "#define ASSERT_THAT(a,b) GTEST_CHECK(a,b)",
                ),
            ],
            "a.cc:3!",
        ),
        (vec![("a.cc", source), gtest], "a.cc:3!"),
        (
            vec![
                ("a.cc", source),
                gtest,
                ("unrelated.hpp", "#define ASSERT_EQ(x,y) consume(x,y)"),
                ("other/gtest/release.h", "#define ASSERT_EQ(x,y) 0"),
            ],
            "a.cc:2!",
        ),
        (
            vec![
                ("a.cc", source),
                gtest,
                ("unrelated.hpp", "#define ASSERT_EQ(x,y) 0"),
            ],
            "a.cc:2!",
        ),
    ] {
        let found = targets(&files, "m(0)");
        if found != [expected] {
            failures.push((files[0].1.lines().last(), files.len(), found, expected));
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}
