use super::{targets, written_targets, GTEST};

const FIXTURE: &str = "#include \"gtest/gtest.h\"
int m(int) { return 1; }
struct F : testing::Test { int m(int) { return 2; } };";

fn check_statement(
    files: &[(&str, &str)],
    statement: &str,
    fallback: &str,
    failures: &mut Vec<String>,
) {
    let found = targets(files, "m(0)");
    if found != [fallback] {
        failures.push(format!("{statement}: {found:?} != {fallback}"));
    }
}

#[test]
fn statement_checks_every_predicate_slot() {
    let mut failures = Vec::new();
    for family in [
        "EXPECT_PRED_FORMAT",
        "ASSERT_PRED_FORMAT",
        "GTEST_PRED_FORMAT",
    ] {
        for arity in 1..=5 {
            let suffix = if family.starts_with("GTEST") { "_" } else { "" };
            let name = format!("{family}{arity}{suffix}");
            let rest = ", 1".repeat(arity - 1);
            let params = ", int".repeat(arity);
            let slots: String = (0..arity).map(|i| format!(", a{i}")).collect();
            let header = format!("#define {name}(pred{slots}) pred(\"value\"{slots})");
            for (predicate, expected) in [
                ("DROP", "a.cc:2!"),
                ("ALIAS", "a.cc:2!"),
                ("GLOBAL", "a.cc:2!"),
                // The internal helpers count as macros that alter the call.
                ("Check", if suffix == "_" { "a.cc:2!" } else { "a.cc:3!" }),
            ] {
                let statement = format!("{name}({predicate}, m(0){rest})");
                let text = format!("{FIXTURE}\n#define DROP(...) 0\n#define ALIAS DROP\n#define GLOBAL(text, value, ...) ::value\nint Check(const char*{params}) {{ return 0; }}\nTEST_F(F,T) {{ {statement}; }}");
                check_statement(
                    &[("a.cc", &text), GTEST, ("gtest/gtest_pred_impl.h", &header)],
                    &statement,
                    expected,
                    &mut failures,
                );
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

#[test]
fn statement_checks_prefixes_and_argument_prescan() {
    let rows = [
        ("#define QUAL ::", "return QUAL m(0)"),
        ("#define QUAL() ::", "return QUAL() m(0)"),
        ("#define U_STANDARD_CPP_NAMESPACE ::\n#define QUAL U_STANDARD_CPP_NAMESPACE", "return QUAL m(0)"),
        ("#define W(a,b,c) consume(a,b,c)\n#define DROP(a,b,c) 0\n#define LPAREN() (\n#define RPAREN() )", "return W(DROP LPAREN(), m(0), RPAREN())"),
        ("#define W(x) consume(x)\n#define DROP(x) 0\n#define LPAREN() (\n#define RPAREN() )", "return W(DROP LPAREN() m(0) RPAREN())"),
        ("#define W(a,b,c) consume(a,b,c)\n#define DROP(a,b,c) 0\n#define EMPTY\n#define OPEN DROP EMPTY (\n#define CLOSE )", "return W(OPEN, m(0), CLOSE)"),
        ("#define W(a,b) consume(a,b)\n#define FLAG 1", "return W(m(0), FLAG)"),
        ("#define W(x) struct Local : Other { int g() { return consume(x); } }; return Local{}.g()", "W(m(0))"),
        ("#define W(x) consume(x); class Other", "W(m(0))"),
        ("#define W(x) consume(x); struct Other", "W(m(0))"),
        ("#define W(x) consume(x); union Other", "W(m(0))"),
        ("#define W(x) consume(x); namespace Other", "W(m(0))"),
        ("#define W(x) consume(x); using Other = int", "W(m(0))"),
        ("#define W(x) consume(x); typedef int Other", "W(m(0))"),
        ("#define W(x) consume(x); consume({})", "W(m(0))"),
        ("#define W(x) consume(x); consume(<%%>)", "W(m(0))"),
    ];
    let mut failures = Vec::new();
    for (defs, statement) in rows {
        let (other, fallback): (&str, &[&str]) = if defs.contains(": Other") {
            (
                "\nstruct Other { static int m(int) { return 3; } };",
                &["a.cc:1", "a.cc:2", "a.cc:3"],
            )
        } else {
            ("", &["a.cc:1", "a.cc:2"])
        };
        let program = |body| {
            format!("int m(int) {{ return 1; }}\nstruct C {{ static int m(int) {{ return 2; }}; int g() {{ {body}; }} }};{other}\n{defs}\n#define ASSERT_LEVELDB_OK(expression) ASSERT_THAT(expression, leveldb::test::IsOK())")
        };
        let found = targets(&[("a.cc", &program(statement))], "m(0)");
        assert_or_record(
            &mut failures,
            &format!("{defs}\n{statement}"),
            &found,
            fallback,
        );
        let control = "ASSERT_LEVELDB_OK(m(0))";
        check_statement(
            &[("a.cc", &program(control))],
            control,
            "a.cc:2!",
            &mut failures,
        );
    }

    let drop_open = format!(
        "{FIXTURE}\n#define DROP_OPEN DROP(\n#define DROP(x) 0\nTEST_F(F,T) {{ DROP_OPEN m(0)); }}"
    );
    // Error recovery can omit the inner call altogether.
    if let Some(found) = written_targets(&[("a.cc", &drop_open), GTEST], "m(0)") {
        assert_or_record(&mut failures, "DROP_OPEN m(0))", &found, &["a.cc:2!"]);
    }

    // The forwarding check concerns static binding, including unevaluated operands.
    for replacement in [
        "sizeof(x)",
        "decltype(x)",
        "noexcept(x)",
        "alignof(x)",
        "typeof(x)",
        "__typeof(x)",
        "__typeof__(x)",
        "__alignof(x)",
        "__alignof__(x)",
        "__builtin_constant_p(x)",
        "__builtin_classify_type(x)",
        "__builtin_types_compatible_p(x, int)",
        "typeid(x)",
        "alignas(x)",
        "requires(x)",
        "if (0) consume(x)",
        "false && consume(x)",
        "true || consume(x)",
        "(0) ? 0 : consume(x)",
        "0 && consume(x)",
    ] {
        let text = format!("{FIXTURE}\n#define W(x) {replacement}\nTEST_F(F,T) {{ W(m(0)); }}");
        check_statement(
            &[("a.cc", &text), GTEST],
            replacement,
            "a.cc:3!",
            &mut failures,
        );
    }

    let lambda = "int m(int) { return 1; }
struct C { int m(int) { return 2; } void g() {
 consume([&] { /* DROP is a comment */ return m(0); }, \"DROP ( });\");
} };
#define DROP(x) 0";
    check_statement(
        &[("a.cc", lambda)],
        "lambda argument",
        "a.cc:2!",
        &mut failures,
    );
    let dropping = lambda.replace("consume([&]", "DROP([&]");
    check_statement(
        &[("a.cc", &dropping)],
        "lambda argument to DROP",
        "a.cc:1!",
        &mut failures,
    );
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

fn assert_or_record(failures: &mut Vec<String>, label: &str, found: &[String], expected: &[&str]) {
    if found != expected {
        failures.push(format!("{label}: {found:?} != {expected:?}"));
    }
}

#[test]
fn statement_checks_directives_across_written_groups() {
    let between = [
        "#ifdef X\n#endif",
        "#if 0\nunused\n#endif",
        "#ifndef X\n#endif",
        "#pragma once",
        "#line 10",
        "#define UNUSED 1",
        "#undef UNUSED",
        "#include \"wrapper.h\"",
    ];
    let around = [
        "#if 1\n(m(0));\n#endif",
        "#ifdef X\n(m(0));\n#endif",
        "#ifndef X\n(m(0));\n#endif",
        "#if 0\n(a)\n#elif 1\n(m(0))\n#endif",
        "#ifdef X\n(a)\n#else\n(m(0))\n#endif",
    ];
    let mut negatives: Vec<_> = between
        .iter()
        .flat_map(|directive| {
            ["::x", "0", "consume(x)"].map(|replacement| {
                (
                    format!("#define W(x) {replacement}"),
                    format!("W\n{directive}\n(m(0))"),
                )
            })
        })
        .collect();
    negatives.extend(around.map(|arm| ("#define W(x) ::x".to_owned(), format!("W\n{arm}\n"))));
    negatives.extend(
        [
            "DROP(\n#if 0\n)\n#endif\nm(0))",
            "DROP(\n#if 1\n3 +\n#else\n)\n#endif\nm(0))",
            "DROP(\n#if ACTIVE\n4);\n#else\nm(0));\n#endif\n",
        ]
        .map(|statement| {
            (
                "#define DROP(x) 0".to_owned(),
                format!("return {statement}"),
            )
        }),
    );
    negatives.push((String::new(), "consume(\n#if 1\nm(0)\n#endif\n)".to_owned()));
    let mut failures = Vec::new();
    for (defs, statement) in negatives {
        let text = format!("{FIXTURE}\n{defs}\nTEST_F(F,T) {{\n{statement};\n}}");
        check_statement(
            &[("a.cc", &text), GTEST, ("wrapper.h", "")],
            &statement,
            "a.cc:2!",
            &mut failures,
        );
    }
    for prefix in [
        "#ifdef X\n",
        "#define UNUSED 1\n",
        "BAD();\n#define UNUSED 1\n",
        "if (true) { BAD(); }\n#define UNUSED 1\n",
    ] {
        let suffix = if prefix.starts_with("#ifdef") {
            "\n#endif"
        } else {
            ""
        };
        let text =
            format!("{FIXTURE}\n#define BAD() 0\nTEST_F(F,T) {{\n{prefix}(m(0));{suffix}\n}}");
        check_statement(&[("a.cc", &text), GTEST], prefix, "a.cc:3!", &mut failures);
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

#[test]
fn statement_and_fixture_check_includer_definitions() {
    let mut failures = Vec::new();
    let impl_cc = "constexpr int ARG = 0;
int m(int) { return 1; }
struct C {
 static int m(int) { return 2; }
 static int m(int, int) { return 3; }
 int g() { return m(ARG); }
};";
    let arity_cases: &[(&str, &[&str])] = &[
        (
            "#define ARG 0, 1\n#include \"impl.cc\"",
            &["impl.cc:2", "impl.cc:4", "impl.cc:5"],
        ),
        ("#include \"impl.cc\"", &["impl.cc:4!"]),
    ];
    for &(includer, expected) in arity_cases {
        let found = targets(&[("impl.cc", impl_cc), ("unity.cc", includer)], "m(ARG)");
        assert_or_record(&mut failures, includer, &found, expected);
    }

    let body = format!("{FIXTURE}\nTEST_F(F,T) {{ m(0); }}");
    for name in ["TEST", "TEST_F", "TEST_P"] {
        let definition = format!("#undef {name}\n#define {name}(F,N) void N()");
        let unity = format!("#include \"gtest/gtest.h\"\n{definition}\n#include \"a.cc\"");
        for (file, source, expected) in [
            ("unity.cc", unity.as_str(), "a.cc:2!"),
            ("unrelated.hpp", definition.as_str(), "a.cc:2!"),
            (
                "gtest/internal/custom/gtest.h",
                definition.as_str(),
                "a.cc:3!",
            ),
        ] {
            check_statement(
                &[("a.cc", &body), GTEST, (file, source)],
                &format!("{file}: {name}"),
                expected,
                &mut failures,
            );
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

#[test]
fn statement_trusts_only_google_test_header_names_in_google_test_directories() {
    let mut failures = Vec::new();
    for (header, trusted) in [
        ("tests/gtest/helpers.h", false),
        ("tests/gtest/internal/helpers.h", false),
        ("tests/gtest/internal/gtest-port.h", true),
        ("tests/gmock/internal/custom/gmock-port.h", true),
        ("tests/gtest-helper/gtest-port.h", false),
    ] {
        // Only the public names of GoogleTest are trusted there.
        for (name, expected) in [
            ("EXPECT_EVEN", if trusted { "a.cc:3!" } else { "a.cc:2!" }),
            ("DROP", "a.cc:2!"),
        ] {
            let text = format!("{FIXTURE}\n#include \"{header}\"\nTEST_F(F,T) {{ {name}(m(0)); }}");
            let define = format!("#define {name}(x) 0");
            check_statement(
                &[("a.cc", &text), GTEST, (header, &define)],
                &format!("{header} {name}"),
                expected,
                &mut failures,
            );
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

#[test]
fn a_macro_of_google_test_that_alters_the_call_ends_the_proof() {
    let gmock = (
        "gmock/gmock-spec-builders.h",
        "#define EXPECT_CALL(obj, call) ((obj).gmock_##call)\n#define ON_CALL(obj, call) ((obj).gmock_##call)",
    );
    let wrapper = "#define MY_EXPECT(obj, call) EXPECT_CALL(obj, call)";
    let mut failures = Vec::new();
    for (statement, expected) in [
        ("EXPECT_CALL(mock, m(0))", "a.cc:2!"),
        ("EXPECT_CALL(mock, m(0)).Times(1)", "a.cc:2!"),
        ("ON_CALL(mock, m(0)).WillByDefault(Return(1))", "a.cc:2!"),
        ("MY_EXPECT(mock, m(0))", "a.cc:2!"),
        ("EXPECT_CALL(mock, n(0)); m(0)", "a.cc:3!"),
        ("EXPECT_EQ(1, m(0))", "a.cc:3!"),
        ("EXPECT_DEBUG_DEATH(stop(), m(0))", "a.cc:2!"),
        ("ASSERT_DEBUG_DEATH(stop(), m(0))", "a.cc:2!"),
        ("EXPECT_DEATH(stop(), m(0))", "a.cc:3!"),
        ("EXPECT_FATAL_FAILURE(m(0), \"a\")", "a.cc:2!"),
        (
            "EXPECT_FATAL_FAILURE_ON_ALL_THREADS(m(0), \"a\")",
            "a.cc:2!",
        ),
        ("EXPECT_NONFATAL_FAILURE(m(0), \"a\")", "a.cc:3!"),
        (
            "GTEST_CONCAT_TOKEN_(alt_, m)(0); GTEST_LOG_(m(0))",
            "a.cc:2!",
        ),
        ("GTEST_EXECUTE_STATEMENT_(stop(), m(0))", "a.cc:2!"),
    ] {
        let text = format!("{FIXTURE}\n{wrapper}\nTEST_F(F,T) {{ {statement}; }}");
        for files in [
            &[("a.cc", text.as_str()), GTEST, gmock][..],
            &[("a.cc", &text), GTEST],
        ] {
            check_statement(files, statement, expected, &mut failures);
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

#[test]
fn a_string_over_two_lines_ends_at_its_quote() {
    let mut failures = Vec::new();
    for end in ["\n", "\r\n", " \n", "\t\r\n"] {
        for (statement, expected) in [
            (format!("W(\"a\\{end}b\", m(0))"), "a.cc:2!"),
            (
                format!("const char* s = \"a\\{end}b\"; DROP(m(0))"),
                "a.cc:2!",
            ),
            (format!("const char* s = \"a\\{end}b\"; m(0)"), "a.cc:3!"),
        ] {
            let text = format!("{FIXTURE}\n#define W(a, b) consume(a)\n#define DROP(x) 0\nTEST_F(F,T) {{ {statement}; }}");
            check_statement(
                &[("a.cc", &text), GTEST],
                &statement,
                expected,
                &mut failures,
            );
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// An arm of a conditional inside a group closes the groups for itself only.
#[test]
fn an_arm_closes_no_group_for_the_text_behind_it() {
    let mut failures = Vec::new();
    for (statement, expected) in [
        (
            "DROP(tag(\n#if A\n 1),\n#else\n 2),\n#endif\n [&] { m(0); })",
            "a.cc:2!",
        ),
        ("DROP(\n#if 0\n );\n#endif\n [&] { m(0); })", "a.cc:2!"),
        (
            "DROP(\n#if A\n 1);\n#elif B\n 2);\n#endif\n [&] { m(0); })",
            "a.cc:2!",
        ),
        (
            "DROP(\n#if A\n 1);\n#else\n 2);\n#endif\n ; m(0)",
            "a.cc:3!",
        ),
        (
            "\n#if A\n tag(a,\n#else\n tag(tag(b),\n#endif\n c); m(0)",
            "a.cc:3!",
        ),
        (
            "\n#if A\n if (a &&\n#else\n if (b &&\n#endif\n c) {} m(0)",
            "a.cc:3!",
        ),
        (
            "\n#if A\n if (tag(a) &&\n#else\n if (b &&\n#endif\n DROP(m(0))) {}",
            "a.cc:2!",
        ),
    ] {
        let text = format!("{FIXTURE}\n#define DROP(x, ...) 0\nTEST_F(F,T) {{ {statement}; }}");
        check_statement(
            &[("a.cc", &text), GTEST],
            statement,
            expected,
            &mut failures,
        );
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}
