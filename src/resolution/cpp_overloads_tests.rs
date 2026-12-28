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
    let graph = CallGraph::build(&parsed);
    let (first, text) = files[0];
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
        ("one fits", &[("a.cc", TWO)], "run(1)", &["a.cc:1!"]),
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
            &[("a.cc", "static int run(int a) { return 1; }\nstatic int run(int a, int b) { return 2; }\nint go() { return run(1); }\n")],
            "run(1)",
            &["a.cc:1!"],
        ),
        (
            "alternatives",
            &[("a.cc", "#ifdef X\nint run(int a) { return 1; }\n#else\nint run(int a) { return 2; }\n#endif\nint go() { return run(1); }\n")],
            "run(1)",
            &["a.cc:2", "a.cc:4"],
        ),
        // Controls: possible on main, one function, and one template that the graph lists twice.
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
            &["a.cc:1!", "a.cc:2!"],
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
            &["b.cc:1"],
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
            "default for another list",
            &[
                ("a.cc", one),
                ("b.cc", two),
                ("b.h", "int run(int a, int b, int c = 1);\n"),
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
            &["a.cc:1!", "a.cc:2!"],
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
                ("b.cc", two),
                ("m.cc", "#define PAIR 1, 2\n"),
            ],
            "run(PAIR)",
            &["b.cc:1"],
        ),
        (
            "macro for one",
            &[
                ("a.cc", pair),
                ("b.cc", two),
                ("m.h", "#define PAIR /* one value */ \\\n  2\n"),
            ],
            "run(PAIR)",
            &["b.cc:1"],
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
            "overloads in a header",
            &[("a.h", "inline int run(int a) { return a; }\ninline int run(int a, int b) { return b; }\ninline int go() { return run(1); }\n")],
            "run(1)",
            &["a.h:1", "a.h:2"],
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
        ("default_wrong", &[("a.cpp", "template<int A, int B> constexpr int k = A + B;\nint run(int a, int b = k<1, 2>);\nint run(int a, int b) { return b; }\nint run(double a) { return 0; }\nint go() { return run(1); }\n")], "run(1)", &["a.cpp:3", "a.cpp:4"]),
        ("default_split_headers", &[("a.cpp", "#include \"one.h\"\n#include \"two.h\"\nint run(int a, int b) { return b; }\nint go() { return run(); }\n"), ("one.h", "int run(int a, int b = 2);\n"), ("two.h", "int run(int a = 1, int b);\n")], "run()", &["a.cpp:3!"]),
        ("default_str", &[("a.cpp", "int run(const char *p = \")\");\nint run(const char *p) { return *p; }\nint go() { return run(); }\n")], "run()", &["a.cpp:2!"]),
        ("default_str_open", &[("a.cpp", "int run(const char *a = \"(\");\nint run(const char *a) { return *a; }\nint go() { return run(); }\n")], "run()", &["a.cpp:2!"]),
        ("nested_ellipsis", &[("a.cpp", "void cb(...) {}\nint run(void (*p)(...)) { return 2; }\nint run() { return 0; }\nint go() { return run(); }\n")], "run()", &["a.cpp:3!"]),
        ("nested_pack", &[("a.cpp", "template<class... T> struct V {};\ntemplate<class... T> int run(V<T...>) { return 1; }\nint run() { return 0; }\nint go() { return run(); }\n")], "run()", &["a.cpp:3!"]),
        ("member_qualified_explicit", &[("a.cpp", "struct X {\n int run(this X const& self, int a) { return a; }\n int go() { return X::run(1); }\n};\n")], "X::run(1)", &["a.cpp:2!"]),
        ("c_void_typedef", &[("a.c", "typedef void noargs;\nint run(noargs) { return 0; }\nint go(void) { return run(); }\n")], "run()", &["a.c:2!"]),
        ("compare", &[("a.cpp", "int run(int a) { return a; }\nint run(int a, int b) { return b; }\nint go(int x) { return run(x < 0); }\n")], "run(x < 0)", &["a.cpp:1!"]),
        ("comment_call_close", &[("a.cpp", "int run(int a) { return a; }\nint run(int a, int b) { return b; }\nint go() { return run(1 /* ) */); }\n")], "run(1 /* ) */)", &["a.cpp:1!"]),
        ("tilde", &[("a.cpp", "int run(int a) { return a; }\nint run(int a, int b) { return b; }\nint go(int x) { return run(~x); }\n")], "run(~x)", &["a.cpp:1!"]),
        ("call_cpp_raw", &[("a.cpp", "int run(const char *a) { return *a; }\nint run(const char *a, int b) { return b; }\nint go() { return run(R\"x(a\", \"b)x\"); }\n")], "run(R\"x(a\", \"b)x\")", &["a.cpp:1!"]),
        ("same_line", &[("a.cpp", "int run(int a) { return a; } int run(int a, int b) { return b; }\nint go() { return run(1); }\n")], "run(1)", &["a.cpp:1"]),
        ("same_line_exact", &[("a.cpp", "int run(int a) { return a; } int run(int a, int b) { return b; }\nint go() { return run(1, 2); }\n")], "run(1, 2)", &["a.cpp:1"]),
        ("comparison is a call", &[("a.cpp", "int run(int a) { return a; }\nint run(int a, int b) { return b; }\nint go(int x, int y) { return run(1) + run(x == 0, y); }\n")], "run(1)", &["a.cpp:1!"]),
        ("comparison is a call", &[("a.cpp", "int run(int a) { return a; }\nint run(int a, int b) { return b; }\nint go(int x, int y) { return run(1) + run(x == 0, y); }\n")], "run(x == 0, y)", &["a.cpp:2!"]),
        ("plain one", &[("a.cc", TWO)], "run(1)", &["a.cc:1!"]),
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
    ] {
        let source = format!("void go() {{ {spelling}(1); }}");
        let parsed = ParsedFile::parse("a.cpp", &source, Language::Cpp).unwrap();
        let start = source.find(spelling).unwrap();
        let call = super::call_at(&parsed.tree, (start, start + spelling.len() + 3)).unwrap();
        let function = call.child_by_field_name("function").unwrap();
        let name = super::last_name(function).unwrap();
        assert_eq!(parsed.node_text(&name), expected, "{spelling}");
    }
}

#[test]
fn cpp_arity_macros_follow_source_includes() {
    const CALL: &str = "int go() { return run(1); }\n";
    const TARGET: (&str, &str) = ("target.cc", "int run(int a, int b) { return b; }\n");
    const MACRO: &str = "#define run(a) run(a, 2)\n";
    const HEADER: (&str, &str) = ("dep/macro.h", MACRO);
    let proved: &[&str] = &["target.cc:1"];
    let unknown: &[&str] = &["target.cc:1!"];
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
            &[("a.cc", "int go() { return read(1); }\n"), METHODS],
            "read(1)",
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
