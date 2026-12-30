//! Bare C++ calls of a method of the own class or of the GoogleTest fixture (#529). The first file
//! of a case holds the call; `!` marks a certain target.

use crate::ast::ParsedFile;
use crate::call_graph::CallGraph;
use crate::languages::Language;
use crate::resolution::ResolutionConfidence;
use std::collections::BTreeMap;

/// The targets of the calls written `call` in the first file, as `file:line`, `!` if certain.
pub(crate) fn targets(files: &[(&str, &str)], call: &str) -> Vec<String> {
    written_targets(files, call).unwrap_or_else(|| panic!("no call `{call}` in {}", files[0].0))
}

pub(crate) fn written_targets(files: &[(&str, &str)], call: &str) -> Option<Vec<String>> {
    let parsed: BTreeMap<String, ParsedFile> = files
        .iter()
        .map(|(path, text)| {
            let language = Language::detect(path, text).unwrap();
            let file = ParsedFile::parse(path, text, language).unwrap();
            (path.to_string(), file)
        })
        .collect();
    let graph = CallGraph::build(&parsed);
    let (first, text) = files[0];
    let sites = graph.calls.values().flatten();
    let sites: Vec<_> = sites
        .filter(|s| s.caller.file == first && &text[s.start_byte..s.end_byte] == call)
        .collect();
    if sites.is_empty() {
        return None;
    }
    let mut out: Vec<String> = sites
        .into_iter()
        .flat_map(|site| graph.resolve_call_site_full(site).resolved)
        .map(|callee| {
            let certain = callee.confidence == ResolutionConfidence::Exact;
            let mark = if certain { "!" } else { "" };
            format!("{}:{}{mark}", callee.target.file, callee.target.start_line)
        })
        .collect();
    out.sort();
    out.dedup();
    Some(out)
}

type Case<'a> = (&'a str, &'a str, &'a str, &'a [&'a str]);

/// Cases of `(name, the text of a.cc, the call, the targets)`, with `more` files beside each.
fn check_with(more: &[(&str, &str)], cases: &[Case<'_>]) {
    let failures: Vec<_> = cases
        .iter()
        .filter_map(|(name, text, call, expected)| {
            let mut files = vec![("a.cc", *text)];
            files.extend(more);
            let found = targets(&files, call);
            (found != *expected).then(|| format!("{name}: {found:?} != {expected:?}"))
        })
        .collect();
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

fn check(cases: &[Case<'_>]) {
    check_with(&[], cases);
}

/// A program of its own that has a class and a method of the same names.
const OTHER: (&str, &str) = (
    "b.cc",
    "struct F {\n  int m(int a) { return a; }\n};\nvoid use(F f) { f.m(1); }\n",
);

const PLAIN: &str = "#include \"gtest/gtest.h\"\nstruct F : testing::Test {\n  int m(int a) { return a; }\n};\nTEST_F(F, One) { m(1); }\n";

#[test]
fn fixture_direct_method() {
    check(&[
        ("a method of the fixture", PLAIN, "m(1)", &["a.cc:3!"]),
        (
            "a default argument, in a namespace and a nameless one",
            "#include <gtest/gtest.h>\nnamespace n {\nnamespace {\nclass F : public testing::Test {\n public:\n  int m(int a, int b = 0) { return a; }\n};\nTEST_F(F, One) { m(1); }\n}\n}\n",
            "m(1)",
            &["a.cc:6!"],
        ),
        (
            "a static and a virtual method, a lambda in the test",
            "#include \"gmock/gmock.h\"\nstruct F : testing::Test {\n  static int m(int a) { return a; }\n  virtual int v() { return 1; }\n};\nTEST_F(F, One) { auto run = [&](int k) { return m(1) + v(); }; run(1); }\n",
            "m(1)",
            &["a.cc:3!"],
        ),
        (
            "the test has the name of the method",
            "#include \"gtest/gtest.h\"\nstruct F : testing::Test {\n  int m(int a) { return a; }\n};\nTEST_F(F, m) { m(1); }\n",
            "m(1)",
            &["a.cc:3!"],
        ),
        (
            "the arguments tell two methods apart",
            "#include \"gtest/gtest.h\"\nstruct F : testing::Test {\n  int m(int a) { return a; }\n  int m(int a, int b) { return b; }\n};\nTEST_F(F, One) { m(1, 2); }\n",
            "m(1, 2)",
            &["a.cc:4!"],
        ),
    ]);
    check_with(
        &[OTHER],
        &[("another program has the names", PLAIN, "m(1)", &["a.cc:3!"])],
    );
}

#[test]
fn fixture_hides_free_function() {
    check(&[
        (
            "a free function of the file",
            "#include \"gtest/gtest.h\"\nint m(int a) { return a; }\nstruct F : testing::Test {\n  int m(int a) { return a; }\n};\nTEST_F(F, One) { m(1); }\n",
            "m(1)",
            &["a.cc:4!"],
        ),
        (
            "control: the fixture does not have it",
            "#include \"gtest/gtest.h\"\nint m(int a) { return a; }\nstruct F : testing::Test {\n  int k(int a) { return a; }\n};\nTEST_F(F, One) { m(1); }\n",
            "m(1)",
            &["a.cc:2!"],
        ),
        (
            "`::m()` is never a method; it has no answer, as before",
            "#include \"gtest/gtest.h\"\nint m(int a) { return a; }\nstruct F : testing::Test {\n  int m(int a) { return a; }\n};\nTEST_F(F, One) { ::m(1); }\n",
            "::m(1)",
            &[],
        ),
        (
            "`TestBody` is a method of the test itself",
            "#include \"gtest/gtest.h\"\nstruct F : testing::Test {\n  void TestBody() {}\n};\nTEST_F(F, One) { TestBody(); }\n",
            "TestBody()",
            &[],
        ),
    ]);
}

/// `int m()` on line 1 is what the call names if there is no fixture.
fn with_free(rest: &str) -> String {
    format!("int m() {{ return 1; }}\n{rest}")
}

#[test]
fn fixture_requires_framework_evidence() {
    let class = "struct B : testing::Test {\n  int m() { return 2; }\n};\n";
    let case =
        |head: &str, test: &str| with_free(&format!("{class}{head}\n{test} {{ return m(); }}\n"));
    let include = "#include \"gtest/gtest.h\"";
    let own = case("#define TEST_F(F, N) int N()", "TEST_F(B, G)");
    let both = case(
        "#include \"gtest/gtest.h\"\n#define TEST_F(F, N) int N()",
        "TEST_F(B, G)",
    );
    let undone = case("#include \"gtest/gtest.h\"\n#undef TEST_F", "TEST_F(B, G)");
    let none = case("", "TEST_F(B, G)");
    let comment = case("// #include \"gtest/gtest.h\"", "TEST_F(B, G)");
    let typed = case(include, "int TEST_F(B, G)");
    let named = case(include, "TEST_F(B b, G)");
    let param = case(include, "TEST_P(B, G)");
    let suite = case(include, "TYPED_TEST(B, G)");
    let bench = case(include, "BENCHMARK_F(B, G)");
    let test = case(include, "TEST(B, G)");
    let framework = case(include, "TEST_F(B, G)");
    let (free, fixture): (&[&str], &[&str]) = (&["a.cc:1!"], &["a.cc:3!"]);
    check(&[
        ("control: GoogleTest", &framework, "m()", fixture),
        ("an own macro", &own, "m()", free),
        ("an own macro beside GoogleTest", &both, "m()", free),
        ("the macro is taken away", &undone, "m()", free),
        ("no include", &none, "m()", free),
        ("an include in a comment", &comment, "m()", free),
        ("a function with a type", &typed, "m()", free),
        ("a parameter with a name", &named, "m()", free),
        ("TEST_P", &param, "m()", free),
        ("TYPED_TEST", &suite, "m()", free),
        ("BENCHMARK_F", &bench, "m()", free),
        ("TEST", &test, "m()", free),
    ]);

    let through = case(
        "#include \"gtest/gtest.h\"\n#include \"util/harness.h\"",
        "TEST_F(B, G)",
    );
    let harness = |text: &'static str| [("util/harness.h", text)];
    check_with(
        &harness("// no replacement\n"),
        &[(
            "direct include with a second header",
            &through,
            "m()",
            fixture,
        )],
    );
    check_with(
        &harness("#define TEST_F(F, N) int N()\n"),
        &[(
            "an included header defines its own macro",
            &through,
            "m()",
            free,
        )],
    );
    check_with(
        &harness("#undef TEST_F\n"),
        &[(
            "an included header takes the macro away",
            &through,
            "m()",
            free,
        )],
    );
    let beside = case(
        "#include \"gtest/gtest.h\"\n#include \"not/here.h\"",
        "TEST_F(B, G)",
    );
    check_with(
        &harness("#define TEST_F(F, N) int N()\n"),
        &[
            ("a header that is not included", &framework, "m()", free),
            (
                "an unknown include with a repository override",
                &beside,
                "m()",
                free,
            ),
        ],
    );
    let computed = case(
        "#define WHAT \"x.h\"\n#include \"gtest/gtest.h\"\n#include WHAT",
        "TEST_F(B, G)",
    );
    check_with(
        &harness("#define TEST_F(F, N) int N()\n"),
        &[(
            "a computed include can be the own macro",
            &computed,
            "m()",
            free,
        )],
    );
    check_with(
        &[(
            "third/gtest/gtest.h",
            "#define TEST_F(F, N) GTEST_TEST_(F, N, F, 0)\n",
        )],
        &[(
            "GoogleTest stands in the repository",
            &framework,
            "m()",
            fixture,
        )],
    );
}

#[test]
fn own_class_method() {
    check_with(&[OTHER], &[
        (
            "the arguments tell a method with a body from one without",
            "struct B {\n  int m();\n  int m(int a) { return a; }\n  int g() { return m(1); }\n};\n",
            "m(1)",
            &["a.cc:3!"],
        ),
        (
                "a call after a class in the same method",
                "int m(int a) { return a; }\nstruct B {\n  int m(int a) { return a; }\n  int g() {\n    int k = m(1);\n    struct In {\n      int h() { return m(2); }\n    };\n    return m(3);\n  }\n  int m();\n};\n",
                "m(3)",
                &["a.cc:3!"],
            ),
            (
            "a method of a class in a function",
            "int m(int a) { return a; }\nvoid run() {\n  struct B {\n    int m(int a) { return a; }\n    int g() { return m(1); }\n  };\n}\n",
            "m(1)",
            &["a.cc:4!"],
        ),
    ]);
}

#[test]
fn block_using_hides_method() {
    let test = |line: &str| {
        format!("#include \"gtest/gtest.h\"\nnamespace N {{ int m(int a) {{ return a; }} }}\nstruct F : testing::Test {{\n  int m(int a) {{ return a; }}\n}};\nTEST_F(F, One) {{ {line} }}\n")
    };
    let shown = |line: &str| (line.to_string(), test(line), true);
    let hidden = |line: &str| (line.to_string(), test(line), false);
    // The method is certain, or the answer stays what it was: never certain for the method.
    let rows = [
        shown("m(1);"),
        shown("int k = m(1); N::m(k);"),
        shown("F other; other.m(2); m(1);"),
        hidden("using N::m; m(1);"),
        hidden("typedef int (*m)(int); m(1);"),
        hidden("using m = int; m(1);"),
        hidden("typedef int m; m(1);"),
        hidden("struct m { m(int) {} }; m(1);"),
        hidden("int (*m)(int) = N::m; m(1);"),
        hidden("auto m = [](int a) { return a; }; m(1);"),
        hidden("auto [m, k] = pair(); m(1);"),
        hidden("auto run = [m = N::m]() { return m(1); }; run();"),
        hidden("auto run = [](int (*m)(int)) { return m(1); }; run(N::m);"),
        hidden("for (auto m : list) { m(1); }"),
        hidden("try { run(); } catch (Call& m) { m(1); }"),
        hidden("if (auto m = find()) { m(1); }"),
        hidden("extern int m(int); m(1);"),
        hidden("int m(int), k; m(1);"),
        hidden("Call m(2); m(1);"),
        hidden("Call m{2}; m(1);"),
        hidden("Call (m); m(1);"),
        hidden("int (F::*m)(int) = find(); m(1);"),
        hidden("decltype(auto) m = N::m; m(1);"),
        hidden("struct In { int m(int m) { return m; } }; m(1);"),
        hidden("DECLARE(int, m); m(1);"),
    ];
    let failures: Vec<_> = rows
        .iter()
        .filter_map(|(line, text, method)| {
            let found = targets(&[("a.cc", text)], "m(1)");
            let certain = found.contains(&"a.cc:4!".to_string());
            (certain != *method).then(|| format!("{line}: {found:?}"))
        })
        .collect();
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

#[test]
fn a_parameter_of_the_method_or_of_its_template_hides_it() {
    let own = |g: &str| {
        format!("int m(int a) {{ return a; }}\nstruct B {{\n  int m();\n  int m(int a) {{ return a; }}\n  {g} {{ return m(1); }}\n}};\n")
    };
    let rows = [
        (own("int g()"), true),
        (own("template <class T> int g(T t)"), true),
        (own("int g(int (*m)(int))"), false),
        (own("int g(Call m)"), false),
        (own("template <class m> int g()"), false),
        (own("template <int (*m)(int)> int g()"), false),
    ];
    for (text, method) in rows {
        let found = targets(&[("a.cc", &text)], "m(1)");
        let certain = found.contains(&"a.cc:4!".to_string());
        assert_eq!(certain, method, "{text}{found:?}");
    }
}

#[test]
fn conditional_member_is_not_unconditional() {
    let free = "#include \"gtest/gtest.h\"\nint m() { return 1; }\n";
    let test = "TEST_F(F, One) { m(); }\n";
    let member = format!(
        "{free}struct F : testing::Test {{\n#if 0\n  int m() {{ return 2; }}\n#endif\n}};\n{test}"
    );
    let class = format!(
        "{free}#if 0\nstruct F : testing::Test {{\n  int m() {{ return 2; }}\n}};\n#endif\n{test}"
    );
    let either = format!("{free}struct F : testing::Test {{\n#ifdef X\n  int k() {{ return 2; }}\n#else\n  int m() {{ return 2; }}\n#endif\n}};\n{test}");
    let beside = format!("{free}struct F : testing::Test {{\n  int m() {{ return 2; }}\n#if X\n  int k() {{ return 2; }}\n  int m(int a) {{ return 2; }}\n#endif\n}};\n{test}");
    let taken = format!("{free}struct F : testing::Test {{\n  int m() {{ return 2; }}\n#if X\n  int m;\n#endif\n}};\n{test}");
    let guard = format!("{free}#ifndef A_H\n#define A_H\nstruct F : testing::Test {{\n  int m() {{ return 2; }}\n}};\n{test}#endif\n");
    let no_guard = guard.replace("#define A_H", "#define B_H");
    let free: &[&str] = &["a.cc:2!"];
    check(&[
        ("one member", &member, "m()", free),
        ("one class", &class, "m()", free),
        ("a branch of two", &either, "m()", free),
        (
            "control: another one is conditional",
            &beside,
            "m()",
            &["a.cc:4!"],
        ),
        ("a conditional field", &taken, "m()", free),
        ("a source-file guard is conditional", &guard, "m()", free),
        ("no guard", &no_guard, "m()", free),
    ]);
    assert_eq!(targets(&[("a.hpp", &guard)], "m()"), ["a.hpp:6!"]);
    assert_eq!(targets(&[("a.hpp", &no_guard)], "m()"), ["a.hpp:2!"]);
}

#[test]
fn the_class_is_the_one_that_the_name_means() {
    let test = |before: &str, after: &str| {
        format!("#include \"gtest/gtest.h\"\nint m() {{ return 1; }}\n{before}struct F : testing::Test {{ int m() {{ return 2; }} }};\n{after}\n")
    };
    let line = |text: &str| {
        let at = text.lines().position(|l| l.contains("struct F : testing"));
        format!("a.cc:{}!", at.unwrap() + 1)
    };
    let rows = [
        (test("", "TEST_F(F, One) { m(); }"), true),
        (test("class F;\n", "TEST_F(F, One) { m(); }"), false),
        (test("", "TEST_F(::F, One) { m(); }"), false),
        (test("", "namespace N { TEST_F(F, One) { m(); } }"), false),
        (test("namespace N {\n", "}\nTEST_F(F, One) { m(); }"), false),
        (test("namespace N { struct F { int k(); }; }\n", "TEST_F(F, One) { m(); }"), false),
        (test("#define F G\n", "TEST_F(F, One) { m(); }"), false),
        (test("#define m k\n", "TEST_F(F, One) { m(); }"), false),
        (test("#define m() 3\n", "TEST_F(F, One) { m(); }"), false),
        (test("template <class T>\n", "TEST_F(F, One) { m(); }"), false),
        (test("struct O {\n", "};\nTEST_F(F, One) { m(); }"), false),
        // The class comes after the test.
        ("#include \"gtest/gtest.h\"\nint m() { return 1; }\nTEST_F(F, One) { m(); }\nstruct F : testing::Test { int m() { return 2; } };\n".into(), false),
    ];
    for (text, method) in rows {
        let found = targets(&[("a.cc", &text)], "m()");
        assert_eq!(found.contains(&line(&text)), method, "{text}{found:?}");
    }
}

#[test]
fn a_member_that_is_no_method_hides_it() {
    let rows = [
        ("int k(int m);", true),
        ("int k() { int m = 1; return m; }", true),
        ("struct In { int m; int m2(); };", true),
        ("FOO(k);", true),
        ("Call m;", false),
        ("Call k, m;", false),
        ("int (*m)(int);", false),
        ("using Up::m;", false),
        ("typedef int m;", false),
        ("enum { k, m };", false),
        ("struct m {};", false),
        ("union { int k; int m; };", false),
        ("friend int m(int, int);", false),
        ("MOCK_METHOD(int, m, (int, int));", false),
        ("MOCK_METHOD2(m, int(int, int));", false),
        ("int m(int, int) GUARDED(mu) { return 1; }", false),
        ("int m(int a, int b), k;", false),
        ("\n#include \"members.inc\"\n", false),
    ];
    for (member, method) in rows {
        let text = format!("#include \"gtest/gtest.h\"\nstruct F : testing::Test {{\n  int m(int a) {{ return a; }}\n  {member}\n}};\nTEST_F(F, One) {{ m(1); }}\n");
        let found = targets(&[("a.cc", &text)], "m(1)");
        let certain = found.contains(&"a.cc:3!".to_string());
        assert_eq!(certain, method, "{member}: {found:?}");
    }
}

/// The other methods of the name, and whether `m(1)` is certain for `int m(int a, int b = 1)`.
#[test]
fn ambiguous_declaration_stays_possible() {
    let rows = [
        ("", true),
        ("int m() { return 1; }", true),
        ("int m(int, int, int) { return 1; }", true),
        ("int m();", true),
        ("int m() = delete;", true),
        // Its body can add defaults outside of the class.
        ("int m(int, int, int);", false),
        ("int m(int, int, int) = delete;", true),
        ("int m(double);", false),
        ("int m(double) = delete;", false),
        ("int m(double) { return 1; }", false),
        ("int m(double, double) { return 1; }", false),
        ("int m(double, double);", false),
        ("int m(int, ...);", false),
        ("template <class... T> int m(T... t);", false),
        ("int m(LIST);", false),
    ];
    for (other, certain) in rows {
        for swap in [false, true] {
            let own = "int m(int a, int b = 1) { return a; }";
            let (one, two, at) = match swap {
                false => (own, other, 3),
                true => (other, own, 4),
            };
            let text = format!("#include \"gtest/gtest.h\"\nstruct F : testing::Test {{\n  {one}\n  {two}\n}};\nTEST_F(F, One) {{ m(1); }}\n");
            let found = targets(
                &[("a.cc", &text), ("l.h", "#define LIST int, int\n")],
                "m(1)",
            );
            assert_eq!(
                found.contains(&format!("a.cc:{at}!")),
                certain,
                "{other} {swap}: {found:?}"
            );
        }
    }
}

#[test]
fn the_number_of_the_arguments_is_proved() {
    let rows = [
        ("m(1)", true),
        ("m(k(1, 2))", true),
        ("m()", false),
        ("m(1, 2)", false),
        ("m(t...)", false),
        ("m(PAIR)", false),
        ("m(a < b, c > (d))", false),
        ("m<int>(1)", false),
    ];
    for (call, certain) in rows {
        let text = format!("#include \"gtest/gtest.h\"\n#define PAIR 1, 2\nstruct F : testing::Test {{\n  int m(int a) {{ return a; }}\n}};\nTEST_F(F, One) {{ {call}; }}\n");
        let found = targets(&[("a.cc", &text)], call);
        assert_eq!(
            found.contains(&"a.cc:4!".to_string()),
            certain,
            "{call}: {found:?}"
        );
    }
    // `Nothing` can be the type `void`.
    let text = "#include \"gtest/gtest.h\"\nstruct F : testing::Test {\n  int m(Nothing) { return 1; }\n};\nTEST_F(F, One) { m(); }\n";
    assert!(targets(&[("a.cc", text)], "m()").is_empty());
}

/// What this step does not read keeps the answer of the steps before.
#[test]
fn other_calls_keep_their_answer() {
    let base = "struct B {\n  int m(int a) { return a; }\n};\nstruct D : B {\n  int g() { return m(1); }\n};\n";
    let outside = "struct B {\n  int m(int a);\n  int g() { return m(1); }\n};\nint B::m(int a) { return a; }\n";
    let object = "struct B {\n  int m(int);\n  int m(double) { return 2; }\n  int g() { return this->m(1); }\n};\n";
    let up = "#include \"gtest/gtest.h\"\nstruct B : testing::Test {\n  int m(int a) { return a; }\n};\nstruct F : B {};\nTEST_F(F, One) { m(1); }\n";
    let make = "#include \"gtest/gtest.h\"\nstruct F : testing::Test {\n  F() {}\n};\nTEST_F(F, One) { use(F()); }\n";
    let far = "#include \"gtest/gtest.h\"\n#include \"f.hpp\"\nTEST_F(F, One) { m(1); }\n";
    check(&[
        ("a method of a base", base, "m(1)", &[]),
        ("a body outside of the class", outside, "m(1)", &["a.cc:5!"]),
        (
            "`this->m()` has other steps",
            object,
            "this->m(1)",
            &["a.cc:3!"],
        ),
        ("a method of a base of the fixture", up, "m(1)", &[]),
        ("a constructor", make, "F()", &[]),
    ]);
    check_with(
        &[(
            "f.hpp",
            "struct F : testing::Test {\n  int m(int a) { return a; }\n};\n",
        )],
        &[("the fixture of another file", far, "m(1)", &[])],
    );
}

const GTEST: (&str, &str) = (
    "gtest/gtest.h",
    "namespace testing { struct Test {}; }\n#define TEST_F(F,N) struct F##_##N##_Test : F { int TestBody(); }; int F##_##N##_Test::TestBody()\n",
);

#[test]
fn fixture_certificate() {
    let include = "#include \"gtest/gtest.h\"\n";
    let class = "struct F : public testing::Test { int m(int) { return 2; } };\n";
    let test = "TEST_F(F, T) { return m(0); }\n";
    let program = |include: &str, class: &str, test: &str| {
        format!("int m(int) {{ return 1; }}\n{include}{class}{test}")
    };
    let free: &[&str] = &["a.cc:1!"];
    let method: &[&str] = &["a.cc:3!"];
    check_with(
        &[
            GTEST,
            ("f.hpp", "namespace N { struct F : testing::Test {}; }"),
        ],
        &[
            (
                "direct base and earlier include",
                &program(include, class, test),
                "m(0)",
                method,
            ),
            (
                "assertion macro arguments",
                &program(
                    include,
                    class,
                    &test.replace("return m(0)", "ASSERT_EQ(2, m(0))"),
                ),
                "m(0)",
                method,
            ),
            (
                "globally qualified base",
                &program(include, &class.replace("testing::", "::testing::"), test),
                "m(0)",
                method,
            ),
            (
                "no base",
                &program(include, &class.replace(" : public testing::Test", ""), test),
                "m(0)",
                free,
            ),
            (
                "aliased base",
                &program(
                    include,
                    &format!(
                        "using Base = testing::Test;\n{}",
                        class.replace("testing::Test", "Base")
                    ),
                    test,
                ),
                "m(0)",
                free,
            ),
            (
                "conditional include",
                &program(&format!("#if 0\n{include}#endif\n"), class, test),
                "m(0)",
                free,
            ),
            (
                "late include",
                &program("", class, &format!("{test}{include}")),
                "m(0)",
                free,
            ),
            (
                "source feature guard",
                &program(
                    include,
                    &format!("#ifndef SUPPRESS_F\n#define SUPPRESS_F\n{class}#endif\n"),
                    test,
                ),
                "m(0)",
                free,
            ),
            (
                "using alias in unnamed namespace",
                &program(
                    include,
                    class,
                    &format!("namespace {{ using F = testing::Test;\n{test}}}\n"),
                ),
                "m(0)",
                free,
            ),
            (
                "typedef",
                &program(
                    include,
                    class,
                    &format!("namespace {{ typedef testing::Test F;\n{test}}}\n"),
                ),
                "m(0)",
                free,
            ),
            (
                "using declaration",
                &program(
                    &format!("{include}#include \"f.hpp\"\n"),
                    class,
                    &format!("namespace {{ using N::F;\n{test}}}\n"),
                ),
                "m(0)",
                free,
            ),
            (
                "enumerator",
                &program(
                    include,
                    class,
                    &format!("namespace N {{ enum E {{ F }}; }}\n{test}"),
                ),
                "m(0)",
                free,
            ),
            (
                "namespace alias",
                &program(
                    include,
                    class,
                    &format!("namespace N {{ namespace F = testing; }}\n{test}"),
                ),
                "m(0)",
                free,
            ),
        ],
    );
}

#[test]
fn templates_can_choose_a_specialization() {
    check(&[
        ("ordinary class", "struct B {\n int m(int) { return 1; }\n int m(int, int);\n int g() { return m(0); }\n};", "m(0)", &["a.cc:2!"]),
        ("class template", "template <class T> struct B {\n int m(int) { return 1; }\n int g() { return m(0); }\n};\ntemplate<> int B<int>::m(int) { return 2; }", "m(0)", &["a.cc:2", "a.cc:5"]),
        ("class inside a variadic template", "template <class...> struct Outer {\n struct B {\n int m(int) { return 1; }\n int m(int, int) { return 3; }\n int g() { return m(0); }\n };\n};", "m(0)", &["a.cc:3", "a.cc:4"]),
        ("member function template", "struct B {\n template<class T> int m(T) { return 1; }\n int m(int, int) { return 3; }\n template<class T> int g(T x) { return m(x); }\n};\ntemplate<> int B::m<int>(int) { return 2; }", "m(x)", &["a.cc:2", "a.cc:3"]),
    ]);
}

#[test]
fn includes_can_declare_locals() {
    let fixture = "#include \"gtest/gtest.h\"\nint other(int) { return 2; }\nstruct F : public testing::Test { int m(int) { return 1; } };\n";
    let own = "int other(int) { return 2; }\nstruct F {\n int m(int) { return 1; }\n int m(int, int) { return 3; }\n int g() {\n";
    check_with(
        &[GTEST, ("local.hpp", "auto m = other;")],
        &[
            (
                "fixture control",
                &format!("{fixture}TEST_F(F, T) {{ return m(0); }}"),
                "m(0)",
                &["a.cc:3!"],
            ),
            (
                "fixture body include",
                &format!("{fixture}TEST_F(F, T) {{\n#include \"local.hpp\"\n return m(0); }}"),
                "m(0)",
                &[],
            ),
            (
                "own class control",
                &format!("{own} return m(0); }} }};"),
                "m(0)",
                &["a.cc:3!"],
            ),
            (
                "own class body include",
                &format!("{own}#include \"local.hpp\"\n return m(0); }} }};"),
                "m(0)",
                &["a.cc:3", "a.cc:4"],
            ),
        ],
    );
}

#[test]
fn fixture_generated_and_namespace_names() {
    let class = "#include \"gtest/gtest.h\"\nstruct F : public testing::Test {\n int F_T_Test() { return 1; }\n};\n";
    let ns = "#include \"gtest/gtest.h\"\n#include \"f.hpp\"\nnamespace A::B {\n struct F : public testing::Test { int m() { return 2; } };\n}\n";
    check_with(
        &[
            GTEST,
            (
                "f.hpp",
                "namespace X::B { struct F : testing::Test { int m() { return 3; } }; }",
            ),
        ],
        &[
            (
                "different generated name",
                &format!("{class}TEST_F(F, Other) {{ F_T_Test(); }}"),
                "F_T_Test()",
                &["a.cc:3!"],
            ),
            (
                "generated class name",
                &format!("{class}TEST_F(F, T) {{ F_T_Test(); }}"),
                "F_T_Test()",
                &[],
            ),
            (
                "nested namespace control",
                &format!("{ns}namespace A::B {{ TEST_F(F, One) {{ m(); }} }}"),
                "m()",
                &["a.cc:4!"],
            ),
            (
                "nested namespace macro",
                &format!("{ns}#define A X\nnamespace A::B {{ TEST_F(F, One) {{ m(); }} }}"),
                "m()",
                &[],
            ),
        ],
    );
}

#[test]
fn overloads_keep_the_old_exact_target() {
    let program = |defined: &str, declared: &str, arg: &str| {
        format!("struct B {{\n int m(int) {defined} {{ return 2; }}\n int m{declared};\n int g() {{ return m({arg}); }}\n}};")
    };
    check(&[
        (
            "const overload",
            &program("", "(int) const", "0"),
            "m(0)",
            &["a.cc:2!"],
        ),
        (
            "ref overload",
            &program("&", "(int) &&", "0"),
            "m(0)",
            &["a.cc:2!"],
        ),
        (
            "type overload",
            &program("", "(int*)", "1"),
            "m(1)",
            &["a.cc:2!"],
        ),
    ]);
}

#[path = "member_calls_fold_two_tests.rs"]
mod fold_two;

#[path = "member_calls_fold_four_tests.rs"]
mod fold_four;
