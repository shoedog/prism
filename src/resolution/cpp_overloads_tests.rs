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
            &["b.cc:1"],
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
                ("a.cc", pair),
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
                ("m.h", "#define PAIR (1, 2)\n"),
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
