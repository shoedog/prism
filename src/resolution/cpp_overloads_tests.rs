//! The number of arguments against the certain targets of a C or C++ call (#1331). The first
//! file of a case holds the call; `!` marks a certain target.

use crate::ast::ParsedFile;
use crate::call_graph::CallGraph;
use crate::languages::Language;
use crate::resolution::ResolutionConfidence;
use std::collections::BTreeMap;

type Files<'a> = &'a [(&'a str, &'a str)];
type Case<'a> = (&'a str, Files<'a>, &'a str, &'a [&'a str]);

/// The targets of the calls written `call`, as `file:line` with `!` if certain.
fn targets(files: Files<'_>, call: &str) -> Vec<String> {
    let parsed: BTreeMap<String, ParsedFile> = files
        .iter()
        .map(|(path, text)| {
            let language = Language::from_path(path).unwrap();
            let file = ParsedFile::parse(path, text, language).unwrap();
            (path.to_string(), file)
        })
        .collect();
    let (first, text) = files[0];
    graph_targets(&CallGraph::build(&parsed), first, text, call)
}

fn graph_targets(graph: &CallGraph, first: &str, text: &str, call: &str) -> Vec<String> {
    let sites: Vec<_> = graph
        .calls
        .values()
        .flatten()
        .filter(|s| s.caller.file == first && &text[s.start_byte..s.end_byte] == call)
        .collect();
    assert!(!sites.is_empty(), "no call `{call}` in {first}");
    let mut out = Vec::new();
    for site in sites {
        for callee in graph.resolve_call_site_full(site).resolved {
            let mark = match callee.confidence {
                ResolutionConfidence::Exact => "!",
                _ => "",
            };
            let target = callee.target;
            out.push(format!("{}:{}{mark}", target.file, target.start_line));
        }
    }
    out.sort();
    out.dedup();
    out
}

fn check(cases: &[Case<'_>]) {
    let failures: Vec<_> = cases
        .iter()
        .filter_map(|(name, files, call, expected)| {
            let found = targets(files, call);
            (found != *expected).then(|| format!("{name}: {found:?} != {expected:?}"))
        })
        .collect();
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

const TWO: &str = "int run(int a) { return a; }\nint run(int a, int b) { return b; }\n\
    int go() { return run(1) + run(1, 2) + run(1, 2, 3); }\n";

#[test]
fn one_cpp_call_has_at_most_one_certain_target() {
    check(&[
        ("shorter fits, shortage is unknown", &[("a.cc", TWO)], "run(1)", &["a.cc:1", "a.cc:2"]),
        ("the other fits", &[("a.cc", TWO)], "run(1, 2)", &["a.cc:2!"]),
        ("none fits", &[("a.cc", TWO)], "run(1, 2, 3)", &["a.cc:1", "a.cc:2"]),
        (
            "two fit",
            &[("a.cc", "int run(int a) { return 1; }\nint run(double a) { return 2; }\nint go() { return run(1); }\n")],
            "run(1)",
            &["a.cc:1", "a.cc:2"],
        ),
        (
            "two fit by a default",
            &[("a.cc", "int run(int a) { return 1; }\nint run(int a, int b = 3) { return 2; }\nint go() { return run(1); }\n")],
            "run(1)",
            &["a.cc:1", "a.cc:2"],
        ),
        (
            "static functions",
            &[("a.cc", "static int run(int a) { return 1; }\nstatic int run(int a, int b) { return 2; }\nint go() { return run(1, 2); }\n")],
            "run(1, 2)",
            &["a.cc:2!"],
        ),
        (
            "alternatives",
            &[("a.cc", "#ifdef X\nint run(int a) { return 1; }\n#else\nint run(int a) { return 2; }\n#endif\nint go() { return run(1); }\n")],
            "run(1)",
            &["a.cc:2", "a.cc:4"],
        ),
        // Controls: possible on main, one function, and one template.
        (
            "qualified",
            &[("a.cc", "struct A {\n  static int run(int a) { return 1; }\n  static int run(int a, int b) { return 2; }\n};\nint go() { return A::run(1); }\n")],
            "A::run(1)",
            &["a.cc:2", "a.cc:3"],
        ),
        (
            "one function",
            &[("a.cc", "int run(int a) { return 1; }\nint go() { return run(1); }\n")],
            "run(1)",
            &["a.cc:1!"],
        ),
        (
            "one template",
            &[("a.cc", "template <typename T>\nT run(T a) { return a; }\nint go() { return run(1); }\n")],
            "run(1)",
            &["a.cc:2!"],
        ),
    ]);
}

/// Parsed as C, the slot is a free function.
const SLOTS: &str = "class Q : public O {\n    X\n    friend\n    void add(void * a) {\n        a->add();\n    }\n    private slots:\n        void read() { redis(m); }\n};\n";

#[test]
fn a_single_target_that_does_not_take_the_arguments_is_only_possible() {
    let call = "int go() { return run(1, 2); }\n";
    check(&[
        (
            "too many",
            &[("a.cc", call), ("b.cc", "int run(int a) { return a; }\n")],
            "run(1, 2)",
            &["b.cc:1"],
        ),
        (
            "too few",
            &[
                ("a.cc", call),
                ("b.cc", "int run(int a, int b, int c) { return a; }\n"),
            ],
            "run(1, 2)",
            &["b.cc:1!"],
        ),
        (
            "a method called from itself",
            &[(
                "a.cc",
                "struct A {\n  void swap(A& other) { swap(n, other.n); }\n  int n;\n};\n",
            )],
            "swap(n, other.n)",
            &["a.cc:2"],
        ),
        (
            "a class in a header",
            &[
                ("a.c", "int go(int f, char *p) { return read(f, p, 1); }\n"),
                ("q.h", SLOTS),
            ],
            "read(f, p, 1)",
            &["q.h:8"],
        ),
        (
            "literals with a parenthesis and the name of a macro",
            &[
                (
                    "a.c",
                    "#define E 1, 2\nint go(int f) { return read(f, \") E(\", '('); }\n",
                ),
                ("q.h", SLOTS),
            ],
            "read(f, \") E(\", '(')",
            &["q.h:8"],
        ),
        (
            "control: the same class",
            &[("a.c", "int go(void) { return read(); }\n"), ("q.h", SLOTS)],
            "read()",
            &["q.h:8!"],
        ),
        (
            "control",
            &[
                ("a.cc", call),
                ("b.cc", "int run(int a, int b) { return a; }\n"),
            ],
            "run(1, 2)",
            &["b.cc:1!"],
        ),
    ]);
}

#[test]
fn a_count_that_is_not_plain_changes_nothing() {
    let one = "int go() { return run(1); }\n";
    let two = "int run(int a, int b) { return a; }\n";
    let pair = "int go() { return run(PAIR); }\n";
    let kept: &[&str] = &["b.cc:1!"];
    check(&[
        (
            "default in the header",
            &[
                ("a.cc", one),
                ("b.cc", two),
                ("b.h", "int run(int a, int b = 1);\n"),
            ],
            "run(1)",
            kept,
        ),
        (
            "variadic",
            &[
                ("a.cc", "void go() { say(\"a\", 1, 2); }\n"),
                ("b.cc", "void say(const char* f, ...) { }\n"),
            ],
            "say(\"a\", 1, 2)",
            kept,
        ),
        (
            "pack of parameters",
            &[("a.cc", "template <typename... T>\nvoid put(int a, T... t) { }\nvoid go() { put(1, 2, 3); }\n")],
            "put(1, 2, 3)",
            &["a.cc:2!"],
        ),
        (
            "pack of arguments",
            &[
                (
                    "a.cc",
                    "template <typename... T> int go(T... t) { return run(t...); }\n",
                ),
                ("b.cc", two),
            ],
            "run(t...)",
            kept,
        ),
        (
            "void",
            &[
                ("a.cc", "int go() { return run(); }\n"),
                ("b.cc", "int run(void) { return 1; }\n"),
            ],
            "run()",
            kept,
        ),
        (
            "macro of a header",
            &[
                ("a.cc", "#include \"m.h\"\nint go() { return run(PAIR); }\n"),
                ("b.cc", two),
                ("m.h", "#define PAIR 1, \\\n  2\n"),
            ],
            "run(PAIR)",
            kept,
        ),
        (
            "macro of another source",
            &[
                ("a.cc", pair),
                ("b.c", two),
                ("m.cc", "#define PAIR 1, 2\n"),
            ],
            "run(PAIR)",
            &["b.c:1"],
        ),
        (
            "macro for one",
            &[
                ("a.cc", pair),
                ("b.c", two),
                ("m.h", "#define PAIR /* one value */ \\\n  2\n"),
            ],
            "run(PAIR)",
            &["b.c:1"],
        ),
        (
            "directive in the list",
            &[
                ("a.cc", one),
                (
                    "b.cc",
                    "int run(int a\n#ifdef X\n  , int b\n#endif\n) { return a; }\n",
                ),
            ],
            "run(1)",
            kept,
        ),
    ]);
}

#[test]
fn c_has_one_function_per_name() {
    let two = "int run(int a, int b) { return a; }\n";
    check(&[
        (
            "macro of the file",
            &[("a.c", "#define EXTRA 1, 2\nint go(void) { return run(EXTRA); }\n"), ("b.c", two)],
            "run(EXTRA)",
            &["b.c:1!"],
        ),
        (
            "no macro",
            &[("a.c", "int go(int extra) { return run(extra); }\n"), ("b.c", two)],
            "run(extra)",
            &["b.c:1"],
        ),
        (
            "empty list",
            &[("a.c", "int go(void) { return run(1); }\n"), ("b.c", "int run() { return 1; }\n")],
            "run(1)",
            &["b.c:1!"],
        ),
        (
            "alternatives",
            &[("a.c", "#ifdef X\nint run(int a) { return 1; }\n#else\nint run(int a) { return 2; }\n#endif\nint go(void) { return run(1); }\n")],
            "run(1)",
            &["a.c:2!", "a.c:4!"],
        ),
        (
            "proved mismatch in a header",
            &[("a.h", "inline int run(int a) { return a; }\ninline int run(int a, int b) { return b; }\ninline int go() { return run(1, 2); }\n")],
            "run(1, 2)",
            &["a.h:1", "a.h:2"],
        ),
        (
            "both fit in a header",
            &[("a.h", "inline int run(int a) { return a; }\ninline int run(double a) { return 0; }\ninline int go() { return run(1); }\n")],
            "run(1)",
            &["a.h:1!", "a.h:2!"],
        ),
        (
            "destructor",
            &[("a.h", "class Key {\n public:\n  Key(const Slice& k, int s);\n  ~Key();\n  int m() const { return e - s; }\n};\n\ninline Key::~Key() {\n  if (s != t) delete[] s;\n}\n")],
            "Key()",
            &["a.h:1", "a.h:8"],
        ),
    ]);
}

#[test]
fn cpp_review_counts_need_proof() {
    check(&[
        ("macro_params_wrong", &[("a.cpp", "#define PARAMS int a, int b\nint run(PARAMS) { return b; }\nint run(double a, double b, int c = 0) { return c; }\nint go() { return run(1, 2); }\n")], "run(1, 2)", &["a.cpp:2", "a.cpp:3"]),
        ("macro_wrong_same", &[("a.cpp", "int run(int a) { return a; }\nint run(int a, int b) { return b; }\n#define run(a) run(a, 2)\nint go() { return run(1); }\n")], "run(1)", &["a.cpp:1", "a.cpp:2"]),
        ("macro_alias", &[("a.cpp", "#define PAIR 1, 2\n#define ARGS PAIR\nint run(int a, int b) { return b; }\nint go() { return run(ARGS); }\n")], "run(ARGS)", &["a.cpp:3!"]),
        ("macro_forward", &[("a.cpp", "#define FWD(...) __VA_ARGS__\nint run(int a, int b) { return b; }\nint go() { return run(FWD(1, 2)); }\n")], "run(FWD(1, 2))", &["a.cpp:2!"]),
        ("macro_call", &[("a.cpp", "int foo(int a, int b) { return b; }\n#define foo(a) foo(a, 0)\nint go() { return foo(1); }\n")], "foo(1)", &["a.cpp:1!"]),
        ("nested_ellipsis", &[("a.cpp", "void cb(...) {}\nint run(void (*p)(...)) { return 2; }\nint run() { return 0; }\nint go() { return run(cb); }\n")], "run(cb)", &["a.cpp:2!"]),
        ("nested_pack", &[("a.cpp", "template<class... T> struct V {};\ntemplate<class... T> int run(V<T...>) { return 1; }\nint run() { return 0; }\nint go() { return run(V<int>{}); }\n")], "run(V<int>{})", &["a.cpp:2!"]),
        ("member_qualified_explicit", &[("a.cpp", "struct X {\n int run(this X const& self, int a) { return a; }\n int go() { return X::run(1); }\n};\n")], "X::run(1)", &["a.cpp:2!"]),
        ("c_void_typedef", &[("a.c", "typedef void noargs;\nint run(noargs) { return 0; }\nint go(void) { return run(); }\n")], "run()", &["a.c:2!"]),
        ("compare", &[("a.cpp", "int run(int a) { return a; }\nint run() { return 0; }\nint go(int x) { return run(x < 0); }\n")], "run(x < 0)", &["a.cpp:1!"]),
        ("comment_call_close", &[("a.cpp", "int run(int a) { return a; }\nint run() { return 0; }\nint go() { return run(1 /* ) */); }\n")], "run(1 /* ) */)", &["a.cpp:1!"]),
        ("tilde", &[("a.cpp", "int run(int a) { return a; }\nint run() { return 0; }\nint go(int x) { return run(~x); }\n")], "run(~x)", &["a.cpp:1!"]),
        ("call_cpp_raw", &[("a.cpp", "int run(const char *a) { return *a; }\nint run() { return 0; }\nint go() { return run(R\"x(a\", \"b)x\"); }\n")], "run(R\"x(a\", \"b)x\")", &["a.cpp:1!"]),
        ("same_line", &[("a.cpp", "int run(int a) { return a; } int run(int a, int b) { return b; }\nint go() { return run(1); }\n")], "run(1)", &["a.cpp:1"]),
        ("same_line_exact", &[("a.cpp", "int run(int a) { return a; } int run(int a, int b) { return b; }\nint go() { return run(1, 2); }\n")], "run(1, 2)", &["a.cpp:1"]),
        ("comparison is a call", &[("a.cpp", "int run(int a) { return a; }\nint run(int a, int b) { return b; }\nint go(int x, int y) { return run(1) + run(x == 0, y); }\n")], "run(x == 0, y)", &["a.cpp:2!"]),
        ("plain two", &[("a.cc", TWO)], "run(1, 2)", &["a.cc:2!"]),
        ("plain C", &[("a.c", "int run(int x) { return x; }\nint go(void) { return run(); }\n")], "run()", &["a.c:1"]),
        ("default leaves the upper bound", &[("a.cpp", "int run(int a, int b = 2);\nint run(int a, int b) { return b; }\nint go() { return run(1, 2, 3); }\n")], "run(1, 2, 3)", &["a.cpp:2"]),
    ]);
}

#[test]
fn cpp_template_qualification_preserves_the_final_name() {
    for (spelling, expected) in [
        ("a::B<int>::f<long>", "f"),
        ("a::B::f<long>", "f"),
        ("a::B::f", "f"),
        ("C<decltype(p->~K())>::f", "f"),
    ] {
        let source = format!("void go() {{ {spelling}(1); }}");
        let parsed = ParsedFile::parse("a.cpp", &source, Language::Cpp).unwrap();
        let start = source.find(spelling).unwrap();
        let call = super::call_at(&parsed.tree, (start, start + spelling.len() + 3)).unwrap();
        let function = call.child_by_field_name("function").unwrap();
        let (name, destructor) = super::last_name(function).unwrap();
        assert!(!destructor, "{spelling}");
        assert_eq!(parsed.node_text(&name), expected, "{spelling}");
    }
}

#[test]
fn cpp_arity_macros_follow_source_includes() {
    const CALL: &str = "int go() { return run(1); }\n";
    const TARGET: (&str, &str) = ("target.c", "int run(int a, int b) { return b; }\n");
    const MACRO: &str = "#define run(a) run(a, 2)\n";
    const HEADER: (&str, &str) = ("dep/macro.h", MACRO);
    let proved: &[&str] = &["target.c:1"];
    let unknown: &[&str] = &["target.c:1!"];
    check(&[
        (
            "unreachable header",
            &[("a.cc", CALL), TARGET, HEADER],
            "run(1)",
            proved,
        ),
        (
            "direct include",
            &[
                ("a.cc", "#include <macro.h>\nint go() { return run(1); }\n"),
                TARGET,
                HEADER,
            ],
            "run(1)",
            unknown,
        ),
        (
            "all matching paths",
            &[
                ("a.cc", "#include <macro.h>\nint go() { return run(1); }\n"),
                TARGET,
                ("aaa/macro.h", ""),
                HEADER,
            ],
            "run(1)",
            unknown,
        ),
        (
            "a quoted name beside the file",
            &[
                (
                    "src/a.cc",
                    "#include \"util.h\"\nint go() { return run(1); }\n",
                ),
                TARGET,
                ("src/util.h", "#include \"sub/../more.h\"\n"),
                ("src/more.h", ""),
                ("dep/util.h", MACRO),
                ("dep/more.h", MACRO),
            ],
            "run(1)",
            proved,
        ),
        (
            "an angle name beside the file",
            &[
                (
                    "src/a.cc",
                    "#include <util.h>\nint go() { return run(1); }\n",
                ),
                TARGET,
                ("src/util.h", ""),
                ("dep/util.h", MACRO),
            ],
            "run(1)",
            unknown,
        ),
        (
            "transitive conditional include and cycle",
            &[
                (
                    "a.cc",
                    "#include \"relay.h\"\nint go() { return run(1); }\n",
                ),
                TARGET,
                (
                    "other/relay.h",
                    "#include \"a.cc\"\n#if 0\n#include \"dep/macro.h\"\n#endif\n",
                ),
                HEADER,
            ],
            "run(1)",
            unknown,
        ),
        (
            "parent path",
            &[
                (
                    "dir/a.cc",
                    "#include \"./../../dep/macro.h\"\nint go() { return run(1); }\n",
                ),
                TARGET,
                HEADER,
            ],
            "run(1)",
            unknown,
        ),
        (
            "macro operand",
            &[
                (
                    "a.cc",
                    "#include \"config.h\"\n#include HEADER_NAME\nint go() { return run(1); }\n",
                ),
                ("config.h", "#define HEADER_NAME \"dep/macro.h\"\n"),
                TARGET,
                HEADER,
            ],
            "run(1)",
            unknown,
        ),
        (
            "a macro operand that no file defines",
            &[
                (
                    "a.cc",
                    "#include HEADER_NAME // from outside\nint go() { return run(1); }\n",
                ),
                TARGET,
                HEADER,
            ],
            "run(1)",
            proved,
        ),
        (
            "a call as operand",
            &[
                ("a.cc", "#include HEADER(x)\nint go() { return run(1); }\n"),
                TARGET,
                HEADER,
            ],
            "run(1)",
            unknown,
        ),
        (
            "another source file",
            &[("a.cc", CALL), TARGET, ("other.c", MACRO)],
            "run(1)",
            proved,
        ),
        (
            "header caller can inherit a macro",
            &[("a.h", CALL), TARGET, HEADER],
            "run(1)",
            unknown,
        ),
    ]);
}

#[test]
fn cpp_parameter_macros_follow_definition_includes() {
    const CALL: (&str, &str) = ("a.cc", "int go() { return run(1, 2); }\n");
    const HEADER: (&str, &str) = ("m.h", "#define PARAMS int x, int y\n");
    check(&[
        (
            "unreachable from definition",
            &[CALL, ("b.cc", "int run(PARAMS) { return 0; }\n"), HEADER],
            "run(1, 2)",
            &["b.cc:1"],
        ),
        (
            "reachable only from definition",
            &[
                CALL,
                ("b.cc", "#include \"m.h\"\nint run(PARAMS) { return 0; }\n"),
                HEADER,
            ],
            "run(1, 2)",
            &["b.cc:2!"],
        ),
        (
            "definition name expands its parameter list",
            &[
                CALL,
                (
                    "b.cc",
                    "#define run(a) run(a, int b)\nint run(int a) { return b; }\n",
                ),
            ],
            "run(1, 2)",
            &["b.cc:2!"],
        ),
        (
            "header definition can inherit a macro",
            &[CALL, ("b.h", "int run(PARAMS) { return 0; }\n"), HEADER],
            "run(1, 2)",
            &["b.h:1!"],
        ),
    ]);
}

#[test]
fn cpp_header_recovers_call_and_definition_counts() {
    const HEADER: (&str, &str) = ("box.h", "class Box {\n public:\n  static int run(int &a, int &b) { return a; }\n  static int go() { return target(Box{}, Box{}, Box{}); }\n};\n");
    const METHODS: (&str, &str) = ("box.h", "class Box {\npublic:\n  static int read(int &a, int &b);\n};\ninline int Box::read(int &a, int &b) { return a; }\n");
    check(&[
        (
            "C++ reads the parameters",
            &[
                ("a.cc", "int go(int a, int b) { return read(a, b, 3); }\n"),
                METHODS,
            ],
            "read(a, b, 3)",
            &["box.h:5"],
        ),
        (
            "C++ reads the arguments",
            &[HEADER, ("b.cc", "int target(int a) { return a; }\n")],
            "target(Box{}, Box{}, Box{})",
            &["b.cc:1"],
        ),
    ]);
}

#[test]
fn cpp_header_constructor_initializer_has_no_proved_call_count() {
    check(&[(
        "C recovers an initializer as a call",
        &[("a.h", "int f0_(int a, int b) { return a; }\nclass D {\npublic:\n  D(int f0);\n};\ninline D::D(int f0) : f0_(f0) {}\n")],
        "f0_(f0)",
        &["a.h:1!"],
    )]);
}

#[test]
fn cpp_header_bitfield_uses_the_written_arguments() {
    let namespaces = "#include \"wider.hpp\"\nnamespace widths {\nconstexpr unsigned choose(unsigned x) { return x + 1; }\n}\ninline int go() {\n struct Local { unsigned flags : widths::choose(1, 2); };\n return sizeof(Local);\n}\n";
    let wider = (
        "wider.hpp",
        "namespace widths { constexpr unsigned choose(unsigned x, unsigned y) { return x + y; } }",
    );
    let method = "struct S {\n static constexpr int choose(int x) { return x + 1; }\n static constexpr int choose(int x, int y);\n};\ninline int go() {\n struct Local { unsigned flags : S::choose(1, 2); };\n return sizeof(Local);\n}\n";
    let fits = method.replace("S::choose(1, 2)", "S::choose(1)");
    let rows: &[Case<'_>] = &[
        (
            "namespace header",
            &[("widths.h", namespaces), wider],
            "widths::choose(1, 2)",
            &["widths.h:3"],
        ),
        (
            "namespace source",
            &[("widths.cc", namespaces), wider],
            "widths::choose(1, 2)",
            &["widths.cc:3"],
        ),
        (
            "static method",
            &[("api.h", method)],
            "S::choose(1, 2)",
            &["api.h:2"],
        ),
        (
            "fitting bit-field",
            &[("api.h", &fits)],
            "S::choose(1)",
            &["api.h:2!"],
        ),
    ];
    let failures: Vec<_> = rows
        .iter()
        .filter_map(|(row, files, call, expected)| {
            let found = super::member_calls::tests::targets(files, call);
            (found != *expected).then(|| format!("{row}: {found:?} != {expected:?}"))
        })
        .collect();
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

#[test]
fn cpp_shortage_is_unknown() {
    check(&[
        ("macro default", &[("a.cpp", "#define DEFAULT = 7\nint run(int a, int b DEFAULT);\nint run(int a, int b) { return b; }\nint run(double a) { return 0; }\nint go() { return run(1); }\n")], "run(1)", &["a.cpp:3", "a.cpp:4"]),
        ("written default", &[("a.cpp", "int run(int a, int b = 7) { return b; }\nint go() { return run(1); }\n")], "run(1)", &["a.cpp:1!"]),
        ("C shortage", &[("a.c", "int go(void) { return run(1); }"), ("b.c", "int run(int a, int b) { return b; }")], "run(1)", &["b.c:1"]),
        ("C enough", &[("a.c", "int go(void) { return run(1, 2); }"), ("b.c", "int run(int a, int b) { return b; }")], "run(1, 2)", &["b.c:1!"]),
    ]);
}

#[test]
fn cpp_angle_tokens_can_hide_the_argument_boundary() {
    check(&[
        ("C++ comparison", &[("a.cpp", "int run(int a, int b) { return b; }\nint go(int n, int limit, int flags, int mask) { return run(n < limit, flags > (mask & 3)) + run(1, 2); }\n")], "run(n < limit, flags > (mask & 3))", &["a.cpp:1!"]),
        ("C++ comparison control", &[("a.cpp", TWO)], "run(1, 2)", &["a.cpp:2!"]),
        ("header template", &[("a.h", "inline int go() { return run(convert<1, 2>(3)); }"), ("a.cpp", "template<int A, int B> int convert(int x) { return x; }\nint run(int x) { return x; }")], "run(convert<1, 2>(3))", &["a.cpp:2!"]),
        ("header control", &[("a.h", "inline int go() { return run(1); }"), ("a.cpp", "int run(int x) { return x; }")], "run(1)", &["a.cpp:1!"]),
        ("grouped control", &[("a.cpp", "int run(int a) { return a; }\nint run() { return 0; }\nint go(int n, int limit, int flags, int mask) { return run((n < limit, flags > (mask & 3))); }\n")], "run((n < limit, flags > (mask & 3)))", &["a.cpp:1!"]),
        ("literal and comment control", &[("a.cpp", "int run(const char* a) { return *a; }\nint run() { return 0; }\nint go() { return run(\"<,>\" /* <,> */); }\n")], "run(\"<,>\" /* <,> */)", &["a.cpp:1!"]),
        ("arrow control", &[("a.cpp", "struct P { int flag; };\nint run(int a) { return a; }\nint run(int a, int b) { return b; }\nint go(int n, P* p) { return run(n < 0, p->flag); }\n")], "run(n < 0, p->flag)", &["a.cpp:3!"]),
    ]);
}

#[test]
fn cpp_pack_is_unknown_but_c_ellipsis_has_a_lower_bound() {
    check(&[
        ("pack cannot win", &[("a.cpp", "template<class... T> int run(T... t) { return 1; }\nint run() { return 0; }\nint go() { return run(1); }\n")], "run(1)", &["a.cpp:1", "a.cpp:2"]),
        ("fixed list can win", &[("a.cpp", "template<class T> int run(T t) { return 1; }\nint run() { return 0; }\nint go() { return run(1); }\n")], "run(1)", &["a.cpp:1!"]),
        ("C ellipsis", &[("a.c", "int run(int a, ...) { return a; }\nint go(void) { return run(1, 2); }\n")], "run(1, 2)", &["a.c:1!"]),
        ("C ellipsis shortage", &[("a.c", "int run(int a, ...) { return a; }\nint go(void) { return run(); }\n")], "run()", &["a.c:1"]),
    ]);
}

#[test]
fn cpp_unnamed_void_and_empty_macro_lists() {
    check(&[
        ("alias template", &[("a.cpp", "template<class T> using Id = T;\nint run(Id<void>) { return 0; }\nint go() { return run(); }\n")], "run()", &["a.cpp:2!"]),
        ("decltype", &[("a.cpp", "int run(decltype(void())) { return 0; }\nint go() { return run(); }\n")], "run()", &["a.cpp:1!"]),
        ("empty macro", &[("a.c", "#define EMPTY\nint run(EMPTY void) { return 0; }\nint go(void) { return run(); }\n")], "run()", &["a.c:2!"]),
        ("plain void", &[("a.cpp", "int run(void) { return 0; }\nint go() { return run(); }\n")], "run()", &["a.cpp:1!"]),
    ]);
}

#[test]
fn cpp_operator_tilde_and_direct_destructor() {
    let source = "struct K {\n ~K() {}\n int operator~() { return 1; }\n void run() {}\n void reset(K* p) { run(); p->~K(); }\n};\n";
    let parsed = ParsedFile::parse("a.cpp", source, Language::Cpp).unwrap();
    let kinds: BTreeMap<_, _> = parsed
        .all_functions()
        .into_iter()
        .filter_map(|node| parsed.cpp_definition(node))
        .map(|def| (parsed.node_text(&def.name), def.destructor))
        .collect();
    assert_eq!(kinds["~K"], true);
    assert_eq!(kinds["run"], false);
    let is_operator_destructor = kinds["operator~"];
    let files = BTreeMap::from([("a.cpp".into(), parsed)]);
    let mut graph = CallGraph::build(&files);
    assert_eq!(
        graph_targets(&graph, "a.cpp", source, "run()"),
        ["a.cpp:4!"]
    );

    let start = source.find("p->~K()").unwrap();
    let span = (start, start + "p->~K()".len());
    // Supply the site explicitly so this test also works without destructor call extraction.
    let sites = graph
        .calls
        .values_mut()
        .find(|sites| sites.iter().any(|s| s.callee_name == "run"))
        .unwrap();
    let mut direct = sites
        .iter()
        .find(|s| s.callee_name == "run")
        .unwrap()
        .clone();
    (direct.start_byte, direct.end_byte) = span;
    graph
        .functions
        .insert("K".into(), graph.functions["run"].clone());
    sites.insert(direct);
    let index = super::compute(&graph, &files, &mut None);
    assert_eq!(
        (
            is_operator_destructor,
            index.proved_calls["a.cpp"].contains_key(&span)
        ),
        (false, false)
    );
}

#[test]
fn cpp_unknown_count_keeps_one_template() {
    let source = "template<class T>\nT run(T t) { return t; }\nint go() { return run(1); }\n";
    let mut parsed = ParsedFile::parse("a.cpp", source, Language::Cpp).unwrap();
    let control = graph_targets(
        &CallGraph::build(&BTreeMap::from([("a.cpp".into(), parsed.clone())])),
        "a.cpp",
        source,
        "run(1)",
    );
    assert_eq!(control, ["a.cpp:2!"]);
    parsed.mark_c_family_skipped_in_repo();
    let lost = graph_targets(
        &CallGraph::build(&BTreeMap::from([("a.cpp".into(), parsed)])),
        "a.cpp",
        source,
        "run(1)",
    );
    let macro_named = targets(
        &[("a.cpp", &format!("#define run run\n{source}"))],
        "run(1)",
    );
    assert_eq!((lost, macro_named), (control, vec!["a.cpp:3!".into()]));
}

#[test]
fn cpp_nested_template_is_one_definition() {
    for (source, signature) in [
        ("template<class T>\nT run(T t) { return t; }", "T run(T t)"),
        ("template<class T> struct S { template<class U> void run(U); };\ntemplate<class T>\ntemplate<class U>\nvoid S<T>::run(U u) {}", "void S<T>::run(U u)"),
    ] {
        let parsed = ParsedFile::parse("a.cpp", source, Language::Cpp).unwrap();
        let found = parsed.all_functions();
        assert_eq!(found.len(), 1, "{signature}");
        assert!(parsed.node_text(&found[0]).starts_with(signature));
        assert!(parsed.cpp_definition(found[0]).is_some(), "{signature}");
    }
}

#[test]
fn cpp_include_closure_reads_forwarded_and_text_only_macros() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    for dir in ["first", "second", "dep"] {
        std::fs::create_dir(root.join(dir)).unwrap();
    }
    let write = |path, source: &str| std::fs::write(root.join(path), source).unwrap();
    write("first/wrap.h", "#include_next \"wrap.h\"\n");
    write("second/wrap.h", "#define PAIR 1, 2\n");
    write("dep/macro.h", "#define PAIR 1, 2\n");
    write("relay.inc", "#include \"dep/macro.h\"\n");
    write("config", "#define PAIR 1, 2\n");
    write("dep/abs-config", "#define PAIR 1, 2\n");
    write("b.c", "int run(int a, int b) { return b; }\n");
    let absolute = format!("#include \"{}\"\n", root.join("dep/abs-config").display());
    #[cfg(unix)]
    std::os::unix::fs::symlink("dep", root.join("alias")).unwrap();
    let linked = format!("#include \"{}\"\n", root.join("alias/abs-config").display());
    let mut failures = Vec::new();
    for (include, argument) in [
        ("", "1, 2"),
        ("#include <first/wrap.h>\n", "PAIR"),
        ("#include \"relay.inc\"\n", "PAIR"),
        ("#include \"config\"\n", "PAIR"),
        (&absolute, "PAIR"),
        #[cfg(unix)]
        ("#include \"alias/abs-config\"\n", "PAIR"),
        #[cfg(unix)]
        ("#include <alias/macro.h>\n", "PAIR"),
        #[cfg(unix)]
        (&linked, "PAIR"),
    ] {
        let call = format!("run({argument})");
        let source = format!("{include}int go(void) {{ return {call}; }}\n");
        write("a.c", &source);
        let repo = crate::repo_loader::load_repo(root).unwrap();
        let found = graph_targets(&CallGraph::build(&repo.files), "a.c", &source, &call);
        if found != ["b.c:1!"] {
            failures.push(format!("{include:?}: {found:?}"));
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn c_macro_definitions_that_disagree_prove_no_count() {
    let mut failures = Vec::new();
    for (what, first, second, call, want) in [
        ("one literal", "#define ONE 1\n", "", "run(ONE)", "b.c:1"),
        (
            "twice the same",
            "#define ONE 1\n",
            "#define ONE 2\n",
            "run(ONE)",
            "b.c:1",
        ),
        (
            "two readings",
            "#define ONE 1\n",
            "#define ONE 1, 2\n",
            "run(ONE)",
            "b.c:1!",
        ),
        ("a word", "#define YES true\n", "", "run(YES)", "b.c:1"),
        (
            "a word that is a macro",
            "#define YES true\n",
            "#define true 1, 2\n",
            "run(YES)",
            "b.c:1!",
        ),
        (
            "outside",
            "#include \"../../out.h\"\n",
            "",
            "run(1)",
            "b.c:1",
        ),
    ] {
        let root = tempfile::tempdir().unwrap();
        let source = format!(
            "#include \"first.h\"\n#include \"second.h\"\nint go(void) {{ return {call}; }}\n"
        );
        for (path, text) in [
            ("first.h", first),
            ("second.h", second),
            ("a.c", source.as_str()),
            ("b.c", "int run(int a, int b) { return b; }\n"),
        ] {
            std::fs::write(root.path().join(path), text).unwrap();
        }
        let repo = crate::repo_loader::load_repo(root.path()).unwrap();
        let found = graph_targets(&CallGraph::build(&repo.files), "a.c", &source, call);
        if found != [want] {
            failures.push(format!("{what}: {found:?}"));
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn cpp_synthetic_sites_do_not_request_parameter_counts() {
    let source = "int run(int a) { return a; }\nint go() { return run(1); }\n";
    let parsed = ParsedFile::parse("a.cpp", source, Language::Cpp).unwrap();
    let files = BTreeMap::from([("a.cpp".into(), parsed)]);
    let mut graph = CallGraph::build(&files);
    assert_eq!(
        graph_targets(&graph, "a.cpp", source, "run(1)"),
        ["a.cpp:1!"]
    );
    assert!(!super::compute(&graph, &files, &mut None)
        .definitions
        .is_empty());
    for sites in graph.calls.values_mut() {
        *sites = std::mem::take(sites)
            .into_iter()
            .map(|mut site| {
                site.origin = crate::call_graph::CallSiteOrigin::IndirectResolution;
                site
            })
            .collect();
    }
    let index = super::compute(&graph, &files, &mut None);
    assert!(index.definitions.is_empty(), "{:?}", index.definitions);
}

#[test]
fn cpp_cross_file_template_targets_are_possible() {
    const TEMPLATE: &str = "template<class T> int run(T x) { return x; }";
    check(&[
        ("C++ free", &[("a.cc", "int go() { auto run = [](int v) { return v; }; return run(1); }"), ("b.cc", TEMPLATE)], "run(1)", &["b.cc:1"]),
        ("C free", &[("a.c", "int actual(int x) { return x; } int go(void) { int (*run)(int) = actual; return run(1); }"), ("b.cc", TEMPLATE)], "run(1)", &["b.cc:1"]),
        ("C++ owner", &[("a.cc", "namespace other { struct Box { static inline auto run = [](int x) { return x; }; }; } int go() { return other::Box::run(1); }"), ("b.cc", "struct Box { template<class T> static int run(T x) { return x; } };")], "other::Box::run(1)", &["b.cc:1"]),
        ("C++ file stem", &[("a.cc", "namespace helpers { inline auto run = [](int x) { return x; }; } int go() { return helpers::run(1); }"), ("helpers.cc", "namespace other { template<class T> int run(T x) { return x; } }")], "helpers::run(1)", &["helpers.cc:1"]),
        ("ordinary control", &[("a.cc", "int run(int); int go() { return run(1); }"), ("b.cc", "int run(int x) { return x; }")], "run(1)", &["b.cc:1!"]),
        ("local control", &[("a.cc", "template<class T> int run(T x) { return x; } int go() { return run(1); }")], "run(1)", &["a.cc:1!"]),
    ]);
}

#[test]
fn overload_census_uses_input_map_keys() {
    for (path, key, language, source, call, expected) in [
        (
            "original.c",
            "alias.c",
            Language::C,
            "#define N 1\nstatic int m(int n) { return n; }\nint g(void) { return m(N); }",
            "m(N)",
            "alias.c:2!",
        ),
        (
            "original.cc",
            "alias.cc",
            Language::Cpp,
            "struct F { int m(int n) { return n; } int g() { return m(0); } };",
            "m(0)",
            "alias.cc:1!",
        ),
    ] {
        let parsed = ParsedFile::parse(path, source, language).unwrap();
        let graph = CallGraph::build(&BTreeMap::from([(key.to_owned(), parsed)]));
        assert_eq!(graph_targets(&graph, key, source, call), [expected]);
    }
}
