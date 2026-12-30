//! A `.h` file that is read as C++ (#529): what it may change and what not. `!` marks a certain
//! target; the first file of a case holds the call.

use super::super::cpp_overloads::member_calls::tests::{targets, written_targets};

type Files<'a> = &'a [(&'a str, &'a str)];

fn check(cases: &[(&str, Files<'_>, &str, &[&str])]) {
    let failures: Vec<_> = cases
        .iter()
        .filter_map(|(name, files, call, expected)| {
            let found = targets(files, call);
            (found != *expected).then(|| format!("{name}: {found:?} != {expected:?}"))
        })
        .collect();
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// Eight programs of the review. Clang takes `x.cc:2` in each; the header has another `f`, which
/// only the grammar of C++ shows.
#[test]
fn a_free_function_is_certain_only_without_a_rival() {
    const AUTO: &str = "inline auto f(double)->int{return 1;}";
    const DOTS: &str = "inline auto f(...)->int{return 1;}";
    let program = |declared: &str, local: &str, call: &str| {
        format!("namespace A {{}}\n{declared}\n{local}\ninline int go(){{ {call} }}\n")
    };
    let failures: Vec<_> = [
        (
            "conversion",
            program("int f(int);", AUTO, "return f(1);"),
            "int f(int){return 2;}",
        ),
        (
            "default",
            program("int f(int,int=0);", AUTO, "return f(1);"),
            "int f(int,int){return 2;}",
        ),
        (
            "unrelated namespace",
            program(
                "int f(int);",
                "namespace N {inline auto f(int)->int{return 1;}}",
                "return f(1);",
            ),
            "int f(int){return 2;}",
        ),
        (
            "argument-dependent",
            program(
                "namespace N {struct X {}; int f(X);}",
                DOTS,
                "return f(N::X{});",
            ),
            "namespace N {int f(X){return 2;}}",
        ),
        (
            "friend",
            program(
                "namespace N {struct X {friend int f(X);};}",
                DOTS,
                "return f(N::X{});",
            ),
            "namespace N {int f(X){return 2;}}",
        ),
        (
            "using declaration",
            program(
                "namespace N {int f(int);}",
                AUTO,
                "using N::f; return f(1);",
            ),
            "namespace N {int f(int){return 2;}}",
        ),
        (
            "using directive",
            program(
                "namespace N {int f(int);}",
                AUTO,
                "using namespace N; return f(1);",
            ),
            "namespace N {int f(int){return 2;}}",
        ),
        (
            "same namespace",
            format!("namespace N {{\nint f(int);\n{AUTO}\ninline int go(){{return f(1);}}\n}}\n"),
            "namespace N { int f(int){return 2;} }",
        ),
    ]
    .into_iter()
    .filter_map(|(name, header, other)| {
        let source = format!("#include \"x.h\"\n{other}\nint main(){{return go();}}\n");
        let call = if header.contains("X{}") {
            "f(N::X{})"
        } else {
            "f(1)"
        };
        let found = targets(&[("x.h", &header), ("x.cc", &source)], call);
        (found != ["x.cc:2", "x.h:3"]).then(|| format!("{name}: {found:?}"))
    })
    .collect();
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

#[test]
fn a_free_function_without_a_rival_stays_certain() {
    const ONE: &str =
        "namespace N {\ninline int f(int a){return a;}\ninline int go(){return f(1);}\n}\n";
    let with = |more: &str| ONE.replace("inline int go", &format!("{more}\ninline int go"));
    let none = with("int f();");
    let two = with("int f(int, int);");
    let declared = with("int f(int);");
    let method = with("struct S { int f(int a) { return a; } };");
    let template = "template <typename T> int Cmp(const T& a, const T& b) { return 1; }\nstruct H { static int go(long a, long b) { return Cmp(a, b); } };\n";
    let ordinary = format!("int Cmp(long, long);\n{template}");
    let source = (
        "x.cc",
        "#include \"x.h\"\nint Cmp(long a, long b) { return 2; }\n",
    );
    check(&[
        ("alone", &[("x.h", ONE)], "f(1)", &["x.h:2!"]),
        (
            "the arguments leave one",
            &[("x.h", &none)],
            "f(1)",
            &["x.h:2!"],
        ),
        (
            "its own declaration",
            &[("x.h", &declared)],
            "f(1)",
            &["x.h:2!"],
        ),
        (
            "a method is not meant",
            &[("x.h", &method)],
            "f(1)",
            &["x.h:2!"],
        ),
        ("a default could come", &[("x.h", &two)], "f(1)", &["x.h:2"]),
        (
            "a call from outside",
            &[
                ("a.cc", "#include \"x.h\"\nint g() { return f(1); }\n"),
                ("x.h", &two),
            ],
            "f(1)",
            &["x.h:2"],
        ),
        // Clang takes the template here, and the ordinary function in the next one.
        (
            "a template",
            &[("x.h", template), source],
            "Cmp(a, b)",
            &["x.cc:2", "x.h:1"],
        ),
        (
            "a declared overload",
            &[("x.h", &ordinary), source],
            "Cmp(a, b)",
            &["x.cc:2", "x.h:2"],
        ),
        // What no `.h` file is part of stays as it is.
        (
            "ordinary files",
            &[
                (
                    "a.cc",
                    "int f(int a);\nint f(double a) { return 1; }\nint g() { return f(1); }\n",
                ),
                ("b.cc", "int f(int a) { return 2; }\n"),
            ],
            "f(1)",
            &["a.cc:2!"],
        ),
    ]);
}

/// Undecided is C, and C proves nothing: the second reading of a broken header stays.
#[test]
fn an_undecided_header_keeps_its_second_reading() {
    let header = "inline int target(const int& a){return 1;}\n";
    let source = "#include \"x.h\"\nint main(){\n  auto target=[](int,int){return 2;};\n  return target(1,2);\n}\n";
    check(&[(
        "a lambda",
        &[("x.cc", source), ("x.h", header)],
        "target(1,2)",
        &["x.h:1"],
    )]);
    let body = "int f(int);\nstruct S {\n  int f(int){return 2;}\n  int go(){return f(1);}\n};\n";
    let other = "#include \"x.h\"\nint f(int){return 1;}\nint main(){return S{}.go();}\n";
    check(&[(
        "a struct with bodies",
        &[("x.h", body), ("x.cc", other)],
        "f(1)",
        &["x.h:3!"],
    )]);
}

#[test]
fn other_languages_do_not_see_a_cpp_header() {
    let python = ("x.py", "class A:\n    def get(self): return 1\n");
    let header = "class A { public:\n int get(){return 1;}\n int only(){return 1;}\n};\nnamespace n { inline int run(int a) { return a; } }\n";
    let source = header.replace("inline ", "");
    let exact = "import x\nA = x.A\ndef ask(): return A.get(None)\n";
    let receiver = "def call(x): return x.get()\n";
    let two = ("y.py", "class B:\n    def get(self): return 1\n");
    check(&[
        (
            "alone",
            &[("b.py", exact), python],
            "A.get(None)",
            &["x.py:2!"],
        ),
        (
            "an owner",
            &[("b.py", exact), python, ("x.h", header)],
            "A.get(None)",
            &["x.py:2!"],
        ),
        (
            "a receiver",
            &[("b.py", receiver), python, ("x.h", header)],
            "x.get()",
            &["x.py:2"],
        ),
        (
            "only there",
            &[("b.py", "def call(x): return x.only()\n"), ("x.h", header)],
            "x.only()",
            &[],
        ),
        (
            "a function",
            &[("b.py", "def call(): return run(1)\n"), ("x.h", header)],
            "run(1)",
            &[],
        ),
        (
            "JavaScript",
            &[
                ("b.js", "function call(x) { return x.only(); }\n"),
                ("x.h", header),
            ],
            "x.only()",
            &[],
        ),
        (
            "Go",
            &[
                (
                    "b.go",
                    "package b\nfunc call(x T) int { return x.only() }\n",
                ),
                ("x.h", header),
            ],
            "x.only()",
            &[],
        ),
    ]);
    // What a `.cc` file does stays as it is: too many owners.
    let classes = "class C {\n int get(){return 1;}\n};\nclass D {\n int get(){return 1;}\n};\n";
    let files = [("b.py", receiver), python, two];
    let before = targets(
        &[files[0], files[1], files[2], ("x.cc", classes)],
        "x.get()",
    );
    assert_eq!(before, [""; 0]);
    let after = targets(
        &[
            files[0],
            files[1],
            files[2],
            ("x.cc", classes),
            ("z.h", header),
        ],
        "x.get()",
    );
    assert_eq!(after, before);
    let owner = targets(&[("b.py", exact), python, ("x.cc", &source)], "A.get(None)");
    assert_eq!(owner, ["x.py:2"]);
}

/// A free function in a namespace counts for C as it did when the header was read as C.
#[test]
fn a_c_call_takes_no_method_of_a_cpp_header() {
    let c = "struct T { void (*cleanup)(void); };\nvoid drop(struct T *ct) { ct->cleanup(); }\n";
    let header = "class Q { public:\n void cleanup() {}\n};\n";
    let free = "namespace q {\ninline void cleanup() {}\n}\n";
    check(&[
        (
            "a bare call with only a C++ method",
            &[("a.c", "void g(void) { cleanup(); }"), ("q.h", header)],
            "cleanup()",
            &[],
        ),
        (
            "a method",
            &[("a.c", c), ("q.h", header)],
            "ct->cleanup()",
            &[],
        ),
        (
            "in C++",
            &[("a.cc", c), ("q.h", header)],
            "ct->cleanup()",
            &["q.h:2"],
        ),
        (
            "a free function",
            &[("a.c", c), ("q.h", free)],
            "ct->cleanup()",
            &["q.h:2"],
        ),
        (
            "a free function beside the one of C",
            &[
                ("a.c", c),
                ("b.c", "void cleanup(void) {}\n"),
                ("q.h", free),
            ],
            "ct->cleanup()",
            &[],
        ),
        (
            "a bare call beside the one of C",
            &[
                ("a.c", "void cleanup(void);\nvoid g(void) { cleanup(); }\n"),
                ("b.c", "void cleanup(void) {}\n"),
                ("q.h", free),
            ],
            "cleanup()",
            &["b.c:1", "q.h:2"],
        ),
        (
            "a variable with the name of a class, in a header of C",
            &[
                ("a.h", "struct ops { void (*cleanup)(int); };\nstatic inline void g(struct ops *ops) { ops->cleanup(1); }\n"),
                ("q.h", "struct ops { static void cleanup(int a) {} };\n"),
            ],
            "ops->cleanup(1)",
            &[],
        ),
        (
            "a method of a .cc file",
            &[("a.c", c), ("q.cc", header)],
            "ct->cleanup()",
            &["q.cc:2"],
        ),
        (
            "a bare call in C",
            &[
                (
                    "a.c",
                    "static int cleanup(int a) { return a; }\nint g() { return cleanup(1); }\n",
                ),
                ("b.c", "int cleanup(int b) { return b; }\n"),
                ("q.h", header),
            ],
            "cleanup(1)",
            &["a.c:1!"],
        ),
    ]);
}

#[test]
fn cpp_header_keeps_c_callable_definitions() {
    let c = "int api(int);\nint invoke(int data) { return api(data); }\n";
    let other = "class Tag {};\n";
    let rows = [
        (
            "direct linkage",
            "extern \"C\" int api(int x) { return x; }",
            true,
        ),
        (
            "inline linkage",
            "extern \"C\" inline int api(int x) { return x; }",
            true,
        ),
        (
            "namespaced direct linkage",
            "namespace n { extern \"C\" int api(int x) { return x; } }",
            true,
        ),
        (
            "namespaced block linkage",
            "namespace n { extern \"C\" { int api(int x) { return x; } } }",
            true,
        ),
        ("file scope", "int api(int x) { return x; }", true),
        (
            "namespace",
            "namespace n { int api(int x) { return x; } }",
            true,
        ),
        (
            "linkage of an earlier declaration",
            "namespace n { extern \"C\" int api(int); int api(int x) { return x; } }",
            true,
        ),
        (
            "linkage of an earlier block",
            "namespace n { extern \"C\" { int api(int); } int api(int x) { return x; } }",
            true,
        ),
        (
            "linkage in an inline namespace",
            "inline namespace n { extern \"C\" int api(int); int api(int x) { return x; } }",
            true,
        ),
        (
            // C can call it. The grammar of C does not read it, so main has no target either.
            "known limit: direct linkage with a trailing return",
            "namespace n { extern \"C\" auto api(int x) -> int { return x; } }",
            false,
        ),
        (
            "inner C++ linkage overrides C",
            "extern \"C\" { extern \"C++\" { auto api(int x) -> int { return x; } } }",
            false,
        ),
        (
            "method",
            "struct S { static int api(int x) { return x; } };",
            false,
        ),
        (
            "template",
            "template<class T> int api(T x) { return x; }",
            false,
        ),
        (
            "specialization",
            "template<class T> int api(T); template<> int api<int>(int x) { return x; }",
            false,
        ),
    ];
    let failures: Vec<_> = rows
        .into_iter()
        .filter_map(|(row, definition, visible)| {
            let header = format!("{other}{definition}");
            let found = targets(&[("use.c", c), ("impl.h", &header)], "api(data)");
            let expected: &[&str] = if visible { &["impl.h:2!"] } else { &[] };
            (found != expected).then(|| format!("{row}: {found:?} != {expected:?}"))
        })
        .collect();
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
    check(&[(
        "linkage declared by the includer",
        &[
            ("use.c", c),
            (
                "bridge.cc",
                "namespace n { extern \"C\" int api(int); }\n#include \"impl.h\"\n",
            ),
            ("impl.h", "namespace n {\nint api(int x) { return x; }\n}\n"),
        ],
        "api(data)",
        &["impl.h:2!"],
    )]);
}

/// A C header that is read as C++ for its disabled class. C++ keywords are names in C, and the
/// two readings of the head differ.
#[test]
fn cpp_header_facts_of_a_c_definition_are_those_of_c() {
    let marker = "#if 0\nclass Marker {};\n#endif\n";
    let real = ("real.c", "int api(int x) { return x + 1; }\n");
    let direct = (
        "use.c",
        "int api(int);\nint run(int data) { return api(data); }\n",
    );
    let pointer = (
        "use.c",
        "static int h(int a, int b) { return a + b; }\n\
         int run(int data) { int (*api)(int, int) = h; return api(data, 1); }\n",
    );
    let mut failures = Vec::new();
    for order in ["class static", "static class"] {
        let header = format!("{marker}typedef int class;\n{order} api(int x) {{ return x; }}\n");
        let found = targets(&[direct, ("impl.h", &header), real], "api(data)");
        if found != ["real.c:1!"] {
            failures.push(format!("{order}: {found:?}"));
        }
    }
    for (name, two, one) in [
        ("value", &["impl.h:4"][..], &["impl.h:4!"][..]),
        ("template", &["impl.h:4"], &["impl.h:4!"]),
        ("operator", &["impl.h:4"], &["impl.h:4!"]),
    ] {
        let header = format!("{marker}int api(int {name}) {{ return {name}; }}\n");
        let found = targets(&[pointer, ("impl.h", &header)], "api(data, 1)");
        if found != two {
            failures.push(format!("{name}, two arguments: {found:?} != {two:?}"));
        }
        let found = targets(&[direct, ("impl.h", &header)], "api(data)");
        if found != one {
            failures.push(format!("{name}, one argument: {found:?} != {one:?}"));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// What the reading as C++ adds to a file says nothing about the function that C calls.
#[test]
fn cpp_header_facts_of_cpp_do_not_change_a_call_from_c() {
    let one = (
        "use.c",
        "int api(int);\nint run(int data) { return api(data); }\n",
    );
    let two = (
        "use.c",
        "int api(int, int);\nint run(int data) { return api(data, 1); }\n",
    );
    let class = "#ifdef ENABLE_CPP\nclass S { public:\n  static int NAME(int x) { return x + 100; }\n};\n#endif\nint api(int x) { return x; }\n";
    let method = class.replace("NAME", "api");
    let renamed = class.replace("NAME", "other");
    let marker = "#if 0\nclass Marker {};\n#endif\n";
    let of_c = format!("{marker}static int api(int x) {{ return x; }}\n");
    let count = format!("{marker}int api(PARAMS) {{ return x + y; }}\n");
    let own = format!("#define PARAMS int x, int y\n{count}");
    let includer = (
        "impl.c",
        "#define PARAMS int x, int y\n#include \"impl.h\"\n",
    );
    let plain = ("impl.c", "#include \"impl.h\"\n");
    check(&[
        (
            "static method",
            &[one, ("impl.h", &method), plain],
            "api(data)",
            &["impl.h:6!"],
        ),
        (
            "renamed method",
            &[one, ("impl.h", &renamed), plain],
            "api(data)",
            &["impl.h:6!"],
        ),
        (
            "static in C",
            &[one, ("impl.h", &of_c), plain],
            "api(data)",
            &[],
        ),
        (
            "count of the includer",
            &[two, ("impl.h", &count), includer],
            "api(data, 1)",
            &["impl.h:4!"],
        ),
        (
            "macro of the header",
            &[two, ("impl.h", &own), plain],
            "api(data, 1)",
            &["impl.h:5!"],
        ),
    ]);
}

/// The count that only the grammar of C reads is none for a call from C++: `self::api` is in
/// `real.cc`, and the function with `template` as a name is in a dead branch.
#[test]
fn cpp_header_count_of_c_does_not_choose_for_cpp() {
    let source = "#if 0\nclass Marker {};\nint api(int template, int other) { return 99; }\n#endif\nint api(int a) { return a - 10; }\nnamespace self { int api(int, int); }\ninline int run(int n) { return self::api(n, 1); }\n";
    let real = (
        "real.cc",
        "namespace self { int api(int x, int y) { return x + y; } }\n",
    );
    let stem = "namespace sdk { int api(int, int); }\n#ifndef __cplusplus\nint api(int template) { return template + 100; }\n#endif\n";
    let main = (
        "main.cc",
        "#include \"sdk.h\"\nint run(int n) { return sdk::api(n, 1); }\n",
    );
    let body = (
        "real.cc",
        "#include \"sdk.h\"\nnamespace sdk { int api(int x, int y) { return x + y; } }\n",
    );
    check(&[
        (
            "only against it",
            &[main, ("sdk.h", stem), body],
            "sdk::api(n, 1)",
            &["sdk.h:3"],
        ),
        (
            "header",
            &[("impl.h", source), real],
            "self::api(n, 1)",
            &["impl.h:3", "impl.h:5"],
        ),
        (
            "source",
            &[("impl.cc", source), real],
            "self::api(n, 1)",
            &["impl.cc:3", "impl.cc:5"],
        ),
    ]);
}

#[test]
fn cpp_header_c_calls_keep_main_candidates() {
    let caller = (
        "use.c",
        "int api(int);\nint invoke(int data) { return api(data); }\n",
    );
    let real = (
        "real.c",
        "int api(int x) {\n int y = x + 1;\n return y;\n}\n",
    );
    let libc = (
        "use.c",
        "#include <stdio.h>\nint emit(void) { return puts(\"libc\"); }\n",
    );
    let mut failures = Vec::new();
    for (scope, prefix, suffix) in [
        ("namespace", "namespace n {\n", "}\n"),
        ("file", "class Tag {};\n", ""),
    ] {
        for (row, definition, expected) in [
            (
                "trailing",
                "auto api(int x) -> int { return x; }",
                &["real.c:1!"][..],
            ),
            (
                "decltype",
                "decltype(0) api(int x) { return x; }",
                &["real.c:1!"],
            ),
            (
                "default",
                "int api(int x = 0) { return x; }",
                &["real.c:1!"],
            ),
            (
                "plain",
                "int api(int x) { return x; }",
                &["impl.h:2", "real.c:1"],
            ),
        ] {
            let header = format!("{prefix}{definition}\n{suffix}");
            let found = targets(&[caller, ("impl.h", &header), real], "api(data)");
            if found != expected {
                failures.push(format!("{scope}/{row}: {found:?} != {expected:?}"));
            }
        }
        // The text says C, and yet the symbol of the C caller is that of `real.c`.
        for (row, definition) in [
            (
                "dead",
                "#if 0\nextern \"C\" auto api(int x) -> int { return x; }\n#endif",
            ),
            (
                "renamed",
                "extern \"C\" auto api(int x) -> int asm(\"other\");\n\
                 extern \"C\" auto api(int x) -> int { return x; }",
            ),
            (
                "internal",
                "extern \"C\" {\nstatic int api(int);\nauto api(int x) -> int { return x; }\n}",
            ),
            (
                "weak",
                "extern \"C\" __attribute__((weak)) auto api(int x) -> int { return x; }",
            ),
        ] {
            let header = format!("{prefix}{definition}\n{suffix}");
            let found = targets(&[caller, ("impl.h", &header), real], "api(data)");
            if found != ["real.c:1!"] {
                failures.push(format!("{scope}/{row}: {found:?}"));
            }
        }
        let dead = "#if 0\nextern \"C\" auto puts(const char *) -> int { return 7; }\n#endif\n\
                    namespace m { auto puts(const char *) -> int { return 7; } }";
        let header = format!("{prefix}{dead}\n{suffix}");
        let found = targets(&[libc, ("impl.h", &header)], "puts(\"libc\")");
        if !found.is_empty() {
            failures.push(format!("{scope}/dead libc: {found:?} != []"));
        }
        let header = format!("{prefix}auto puts(const char *) -> int {{ return 7; }}\n{suffix}");
        let found = targets(&[libc, ("impl.h", &header)], "puts(\"libc\")");
        if !found.is_empty() {
            failures.push(format!("{scope}/libc: {found:?} != []"));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

#[test]
fn cpp_header_keeps_c_callbacks_and_c_functions_in_misread_headers() {
    let callback = "struct CT { int (*cleanup)(void); };\nint cleanup(void);\nint invoke(void) {\n  struct CT obj = {cleanup};\n  struct CT *ct = &obj;\n  return ct->cleanup();\n}\n";
    let assignment = "struct CT { int (*run)(int); };\nint api(int);\nvoid bind(struct CT *ct) { ct->run = api; }\nint invoke(struct CT *ct) { return ct->run(1); }\n";
    let typedef =
        "#define HOT\ntypedef int class;\nextern inline class api(int x) HOT { return x; }\n";
    check(&[
        (
            "visible callback",
            &[
                ("use.c", callback),
                (
                    "impl.h",
                    "namespace n {}\nextern \"C\" int cleanup(void) { return 2; }\n",
                ),
            ],
            "ct->cleanup()",
            &["impl.h:2"],
        ),
        (
            "namespaced callback",
            &[
                ("use.c", callback),
                (
                    "impl.h",
                    "namespace n {\nint cleanup(void) { return 2; }\n}\n",
                ),
            ],
            "ct->cleanup()",
            &["impl.h:2"],
        ),
        (
            "field assignment",
            &[
                ("use.c", assignment),
                (
                    "impl.h",
                    "namespace n {}\nextern \"C\" int api(int x) { return x; }\n",
                ),
            ],
            "ct->run(1)",
            &["impl.h:2!"],
        ),
        (
            "namespaced field assignment",
            &[
                ("use.c", assignment),
                ("impl.h", "namespace n {\nint api(int x) { return x; }\n}\n"),
            ],
            "ct->run(1)",
            &["impl.h:2!"],
        ),
        (
            "disabled example",
            &[
                ("use.c", "int api(int); int go(void) { return api(1); }"),
                (
                    "impl.h",
                    "#if 0\nnamespace n {}\n#endif\nextern inline int api(int x) { return x; }\n",
                ),
            ],
            "api(1)",
            &["impl.h:4!"],
        ),
        // Known limit: `class` as a type of C with a macro behind the list reads as C++, and the
        // definition has no name there.
        (
            "class typedef",
            &[
                ("use.c", "int api(int); int go(void) { return api(1); }"),
                ("impl.h", typedef),
            ],
            "api(1)",
            &[],
        ),
    ]);
}

/// The graph knows a method by the last name of its class.
#[test]
fn nested_classes_of_one_name_share_their_methods() {
    let class = |outer: &str| {
        format!("class {outer} {{\n class Iterator {{\n  bool AtEnd() {{ return true; }}\n  void Next() {{ if (!AtEnd()) return; }}\n }};\n}};\n")
    };
    let text = class("A") + &class("B");
    for file in ["a.h", "a.cc"] {
        let both = [format!("{file}:3"), format!("{file}:9")];
        assert_eq!(targets(&[(file, &text)], "AtEnd()"), both);
    }
}

/// A friend with a body in the class is a free function, although it has the class as its owner.
#[test]
fn a_friend_is_weighed_like_a_free_function() {
    let friend = |using: &str| {
        format!("template <class T> class P {{\n  friend void swap(P& a, P& b) {{ {using}swap(a.p, b.p); }}\n  friend\n  void turn(P& a) {{ {using}turn(a.p); }}\n  void own(int a) {{ own(a); }}\n  T* p;\n}};\n")
    };
    let using = friend("using std::swap; using std::turn; ");
    let plain = friend("");
    check(&[
        ("using", &[("x.h", &using)], "swap(a.p, b.p)", &["x.h:2"]),
        (
            "using, friend above",
            &[("x.h", &using)],
            "turn(a.p)",
            &["x.h:4"],
        ),
        ("control", &[("x.h", &plain)], "swap(a.p, b.p)", &["x.h:2!"]),
        ("a method", &[("x.h", &using)], "own(a)", &["x.h:5!"]),
    ]);
}

/// The right targets that reading a header as C++ loses or doubts, one row for each form beside a
/// control. A later change that brings one back changes this table.
#[test]
fn known_losses_of_a_cpp_header() {
    let base = "class Env {};\nclass Wrapper : public Env {\n public:\n  Env* target() const { return t; }\n  Env* t;\n};\n";
    let derived = "class W : public Wrapper {\n  int go() { return target()->run(1); }\n};\n";
    let class =
        "class P {\n public:\n  explicit P(const char* s) : n(s) {}\n  const char* n;\n};\n";
    let made = "void go(const char* s) { use(P(s)); }\n";
    let shut = |call: &str| {
        format!("namespace N {{ inline int shut(int a) {{ return a; }} }}\nclass Q {{\n  int go() {{ return {call}; }}\n}};\n")
    };
    let nap = "#if A\nnamespace N { inline void nap(int a) {} }\n#endif\nclass Q {\n  void go() { nap(1); }\n};\n";
    let out = "namespace N {\nvoid out(::std::ostream* o);\ntemplate <class T> void go(T* o) { out(o); }\n}\n";
    check(&[
        (
            "a method of a base class in a header",
            &[("a.cc", derived), ("x.h", base)],
            "target()",
            &[],
        ),
        (
            "the same in one .cc file",
            &[("a.cc", &format!("{base}{derived}"))],
            "target()",
            &[],
        ),
        (
            "a method of the own class in a header",
            &[("x.h", "class Env {};\nclass W {\n public:\n  Env* target() const { return t; }\n  int go() { return target()->run(1); }\n  Env* t;\n};\n")],
            "target()",
            &["x.h:4!"],
        ),
        (
            "a constructor of a class in a header",
            &[("a.cc", made), ("x.h", class)],
            "P(s)",
            &[],
        ),
        (
            "the same in one .cc file",
            &[("a.cc", &format!("{class}{made}"))],
            "P(s)",
            &[],
        ),
        (
            "behind the name of the namespace",
            &[("x.h", &shut("N::shut(1)"))],
            "N::shut(1)",
            &[],
        ),
        (
            "a bare name",
            &[("x.h", &shut("shut(1)"))],
            "shut(1)",
            &["x.h:1!"],
        ),
        (
            "two definitions in branches of a condition",
            &[
                ("x.h", nap),
                (
                    "a.cc",
                    "#if B\nnamespace N { void nap(int a) {} }\n#endif\n",
                ),
            ],
            "nap(1)",
            &["a.cc:2", "x.h:2"],
        ),
        ("one definition", &[("x.h", nap)], "nap(1)", &["x.h:2!"]),
        (
            "a parameter type behind using",
            &[
                ("x.h", out),
                (
                    "a.cc",
                    "namespace N {\nusing ::std::ostream;\nvoid out(ostream* o) {}\n}\n",
                ),
            ],
            "out(o)",
            &["a.cc:3"],
        ),
        (
            "the type written alike",
            &[
                ("x.h", out),
                (
                    "a.cc",
                    "namespace N {\nusing ::std::ostream;\nvoid out(::std::ostream* o) {}\n}\n",
                ),
            ],
            "out(o)",
            &["a.cc:3!"],
        ),
    ]);
    // `new P(1)` has no call record at all.
    let header = "class P {\n public:\n  explicit P(int k) : n(k) {}\n  int n;\n};\ninline P* go(void* m) { return new (m) P(1); }\n";
    assert_eq!(written_targets(&[("x.h", header)], "P(1)"), None);
}

/// Each program stands beside the same one without the header.
#[test]
fn a_cpp_header_takes_no_target_of_another_language_away() {
    let callback = "typedef void (*handler_t)(void);\nstruct ctx { handler_t run; };\nvoid real_cb(void) {}\nvoid init(struct ctx *c) { c->run = real_cb; }\nvoid go(struct ctx *c) { c->run(); }\n";
    let rust = "mod inner {\n    pub struct Real;\n    impl Real {\n        pub fn make() -> i32 { 1 }\n    }\n}\nuse inner::Real as Alias;\nfn main() { Alias::make(); }\n";
    let widget = "class Widget { public:\n void run() {}\n};\nstruct Alias {\n static int make() { return 2; }\n};\n";
    let sites = |files: Files<'_>, name: &str| {
        let parsed: std::collections::BTreeMap<_, _> = files
            .iter()
            .map(|(path, text)| {
                let language = crate::languages::Language::detect(path, text).unwrap();
                let parsed = crate::ast::ParsedFile::parse(path, text, language).unwrap();
                (path.to_string(), parsed)
            })
            .collect();
        let graph = crate::call_graph::CallGraph::build(&parsed);
        let all = graph.calls.values().flatten();
        all.filter(|site| site.callee_name == name).count()
    };
    let alone = [("cb.c", callback)];
    let beside = [("cb.c", callback), ("widget.h", widget)];
    assert_eq!(sites(&alone, "real_cb"), 1);
    assert_eq!(sites(&beside, "real_cb"), 1);
    check(&[
        (
            "Rust",
            &[("src/main.rs", rust)],
            "Alias::make()",
            &["src/main.rs:4!"],
        ),
        (
            "Rust beside a header",
            &[("src/main.rs", rust), ("widget.h", widget)],
            "Alias::make()",
            &["src/main.rs:4!"],
        ),
    ]);
}

/// In a header a macro of any file can change the count of the arguments. It then proves nothing,
/// but what the header itself reads still speaks against a target. Clang takes the other `f`.
#[test]
fn a_count_that_does_not_fit_is_not_certain_in_a_header() {
    let header = "struct S {\n static int f(int x) { return 1; }\n static int f(int x, int y);\n};\ninline int run() { const int ARG = 1; return S::f(ARG, 2); }\n";
    let fits = header.replace("S::f(ARG, 2)", "S::f(ARG)");
    let taken = header
        .replace("int f(int x) {", "int f(int ARG) {")
        .replace("S::f(ARG, 2)", "S::f(1, 2)");
    let other = ("other.h", "#define ARG 1, 2\n");
    check(&[
        (
            "a source file",
            &[("u.cc", header), other],
            "S::f(ARG, 2)",
            &["u.cc:2"],
        ),
        (
            "a header",
            &[("u.h", header), other],
            "S::f(ARG, 2)",
            &["u.h:2"],
        ),
        (
            "without the macro",
            &[("u.h", header)],
            "S::f(ARG, 2)",
            &["u.h:2"],
        ),
        (
            "it fits",
            &[("u.h", &fits), other],
            "S::f(ARG)",
            &["u.h:2!"],
        ),
        (
            "the parameters",
            &[("u.h", &taken), other],
            "S::f(1, 2)",
            &["u.h:2"],
        ),
    ]);
}
