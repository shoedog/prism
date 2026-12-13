//! R1. Clang classifications below are GNU++20 expectations. Only @ names may gain,
//! checked on the root and all functions on both routes, including prior removals.
use super::*;

fn with_header(header: &str, source: &str) {
    check_source(
        Cpp,
        &format!("#include \"h.h\"\n{source}"),
        None,
        Some(header),
    );
}

#[test]
fn xread_s6_literal_spellings() {
    for name in ["TRUE", "FALSE", "NULL"] {
        for prefix in [
            format!("using {name} = int;"),
            format!("#define {name} int"),
        ] {
            // Clang: FunctionDecl h, uninitialized VarDecl p (function pointer).
            // The prototype also disqualifies the initialized VarDecl a in its list.
            for stmt in [
                format!("int (h)({name});"),
                format!("int (*p)({name});"),
                format!("int (*a)[2] = 0, h({name});"),
            ] {
                check(Cpp, &format!("{prefix}\nvoid f(){{{stmt}}}"));
            }
        }
    }
    for name in ["true", "false", "nullptr"] {
        // Clang: FunctionDecl h after substitution, even for a lowercase token.
        check(
            Cpp,
            &format!("#define {name} int\nvoid f(){{int (h)({name});}}"),
        );
    }
    // Clang: initialized VarDecl in each case. Array suffix proves even a nonliteral argument.
    body(
        r#"bool (@b)(true); bool (@c)(false); int (*@p)(nullptr); int (@n)(7);
        char (@a)('a'); bool (@s)("TRUE"); int arr[2]; int (&@r)[2](arr);"#,
    );
}

#[test]
fn xread_s6_macro_interval() {
    for install in ["using x = int", "typedef int x", "struct x {}"] {
        for call in ["INSTALL", "INSTALL()"] {
            // Clang: inner type, then FunctionDecl h. Even VarDecl a must not gain.
            for stmt in ["int (h)(x);", "int (*a)[2]=0, (h)(x);", "{int (h)(x);}"] {
                check(
                    Cpp,
                    &format!("#define {call} {install}\nvoid f(int x){{{{{call}; {stmt}}}}}"),
                );
            }
        }
        // Clang: the raw header is replaced, introducing the type in the function
        // body. FOLD_END closes the generated brace. Both give FunctionDecl h.
        for definition in [
            format!("F(p) f(int other) {{ {install};"),
            format!("F f(int other) {{ {install}; SKIP"),
        ] {
            with_header(
                &format!("#define SKIP(p)\n#define FOLD_END }}\n#define {definition}\n"),
                "void F(int x){int (h)(x);} FOLD_END;",
            );
        }
    }
    // Clang: header alias survives binder replacement, so h is a FunctionDecl.
    with_header(
        "using x = int;\n#define F(p) f(int other)\n",
        "void F(int x){int (h)(x);}",
    );
    // Clang: chained and pasted type names both give FunctionDecl h.
    check(
        Cpp,
        "#define A B\n#define B using x = int\nvoid f(int x){{A; int (h)(x);}}",
    );
    check(
        Cpp,
        "#define INSTALL(a,b) using a##b = int\nvoid f(int xy){{INSTALL(x,y); int (h)(xy);}}",
    );

    // Clang: initialized VarDecl h. Refuse even unrelated inner blocks, ordinary
    // earlier values/bounds, parameter names, and the binder's own initializer.
    for prefix in ["int a[M];", "int a=M;", "{int a=M;}", "int x=M;"] {
        check(
            Cpp,
            &format!("#define M 2\nvoid f(int x){{{{{prefix} int (h)(x);}}}}"),
        );
    }
    check(Cpp, "#define M y\nvoid f(int M, int x){int (h)(x);}");
    check(Cpp, "#define M 2\nint x=M; void f(){int (h)(x);}");
    check(Cpp, "void f(int x){\n#pragma once\nint (h)(x);}");
    // Clang: VarDecl h. An earlier macro outside the interval, comments,
    // strings and a later expansion do not affect the parameter proof.
    check(
        Cpp,
        "#define M 2\nint a[M]; void f(int x){/* M */ const char *s=\"M\"; int (@h)(x); int b=M;}",
    );
    // F1. Clang: member and namespace aliases give prototypes. The qualified
    // member with just a global value has a VarDecl and remains a recall loss.
    with_header(
        "struct C { typedef int x; void f(); };",
        "int x; void C::f(){int (h)(x);}",
    );
    with_header(
        "namespace N { typedef int x; }",
        "int x; namespace N { void f(){int (h)(x);} }
        struct B2 { void g(); }; void B2::g(){int (k)(x);}",
    );
    // F2. Clang: initialized VarDecl h after substitution. No raw value proof.
    check(Cpp, "#define y z\nvoid f(int z){int (h)(y);}");
}

#[test]
fn xread_s6_macro_list() {
    // Clang: conversion and CallExpr g. The uninitialized raw head is off the selected line.
    check(
        Cpp,
        "#define VALUE 0\nint g(int);\nvoid f(){ int(VALUE), g(7); }",
    );
    check_lines(
        Cpp,
        "#define VALUE 0\nint g(int);\nvoid f(){ int(VALUE),\ng(7); }",
        Some(4),
    );
    // Clang: each list declares variables. Refuse first, middle and last macro
    // names, even on represented, uninitialized, array and unselected items.
    for stmt in [
        "int (M)(1), g(7);",
        "int (M)=1, g(7);",
        "int (M[2])={}, g(7);",
        "int (h)(1), M, g(7);",
        "int (h)(1), (M)(2);",
        "int (h)(1), M(2);",
        "int (h)(1), (*M)[2]=0;",
    ] {
        check(Cpp, &format!("#define M v\nvoid f(){{{stmt}}}"));
    }
    for stmt in ["int (h)(1), M(2);", "int (h)(1), M(2), k(3);"] {
        // Clang: VarDecl v from the macro callee. No gains for raw h or k.
        check(Cpp, &format!("#define M(z) v(z)\nvoid f(){{{stmt}}}"));
    }
    check_lines(
        Cpp,
        "#define M(z) v(z)\nvoid f(){int (h)(1),\nM(2);}",
        Some(2),
    );
    // Clang: initialized VarDecl, but a direct argument (even after an
    // array suffix or within concatenation) cannot contain a macro.
    check(Cpp, "#define M 0\nvoid f(){int (*p)[2](M);}");
    check(Cpp, "#define M \"x\"\nvoid f(){bool (b)(\"a\" M);}");
    // Clang: ordinary macro-free VarDecls, including the later A19 form.
    check(Cpp, "void f(){int (u), (*@p)[2]=0; int (@h)(1), @v(2);}");
}

#[test]
fn xread_s6_macro_value_positions() {
    // Clang: initialized VarDecls throughout. Only the final item's
    // copy value and spine bounds get the exception. No exception under 2(b).
    for stmt in [
        "int (*p)[M] = 0, (*q)[2] = 0;",
        "int (*@p)[2] = 0, (*@q)[M] = 0;",
        "int (*p)[2] = Z, (*q)[2] = 0;",
        "int (*@p)[2] = 0, (*@q)[2] = Z;",
        "int (*p)[2]=0, (*q)[M]=Z, (*r)[2]=0;",
        "int (h)(x), (*q)[M]=0;",
        "int (h)(x), (*q)[2]=Z;",
        "int (*@p)[M] = Z;",
        "int (*@p)[M](nullptr);",
    ] {
        check(
            Cpp,
            &format!("#define M 2\n#define Z 0\nvoid f(int x){{{stmt}}}"),
        );
    }
    // Clang: VarDecls. A directive inside the last value still vetoes the list.
    check(
        Cpp,
        "void f(){int (*p)[2]=0, (*q)[2]=({\n#define X 0\nnullptr;});}",
    );
    // Clang: earlier ordinary macros outside a literal or suffix proof are harmless.
    check(
        Cpp,
        "#define M 2\nvoid f(){int a[M]; int (@h)(1); int (&@r)[2](a);}",
    );
}

#[test]
fn xread_s6_refusal_trace() {
    use serde_json::{json, Value};
    // Isolated test processes keep the real env switch and stderr sink under
    // test without mutating the environment of parallel tests.
    let cases = [
        ("unsupported-form", "void f(){int (a)+=2;}", "int (a)+=2"),
        (
            "direct-init-unproved:other",
            "void f(){int (h)(T);}",
            "int (h)(T)",
        ),
        ("array-object", "void f(){int (nb)[2]={1,2};}", "nb"),
        ("not-block-scope", "int (gx)=3;", "int (gx)=3"),
        ("not-a-host", "void f(int o){if(int (c)=o){}}", "int (c)=o"),
        (
            "macro-statement",
            "#define VALUE 0\nvoid f(){int(VALUE), g(7);}",
            "int(VALUE), g(7)",
        ),
        (
            "macro-interval",
            "#define INSTALL() using x = int\nvoid f(int x){{INSTALL(); int (h)(x);}}",
            "int (h)(x)",
        ),
        (
            "preprocessor-directive",
            "void f(int x){\n#pragma once\nint (h)(x);}",
            "int (h)(x)",
        ),
    ];
    if std::env::var_os("PRISM_S6_TRACE_CHILD").is_some() {
        for (reason, src, _) in cases {
            let file = ParsedFile::parse(&format!("{reason}.cpp"), src, Cpp).unwrap();
            let obs = file.observe_assignment_lvalue_spans(
                &file.tree.root_node(),
                &(1..=src.lines().count()).collect(),
                AssignmentSpanRoute::Query,
                &CMacroCensus::of_file(&file),
            );
            println!("S6OBS {reason} {obs:?}");
        }
        return;
    }
    let run = |enabled: &str| {
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["xread_s6_refusal_trace", "--nocapture", "--test-threads=1"])
            .env("PRISM_S6_TRACE_CHILD", "1")
            .env("PRISM_XREAD_PHASE_TRACE", enabled)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        let spans: Vec<_> = String::from_utf8(out.stdout)
            .unwrap()
            .lines()
            .filter_map(|s| s.split_once("S6OBS ").map(|(_, obs)| obs.to_owned()))
            .collect();
        assert_eq!(spans.len(), cases.len());
        let traces: Vec<Value> = String::from_utf8(out.stderr)
            .unwrap()
            .lines()
            .filter_map(|s| {
                s.strip_prefix("#1075 ")
                    .map(|raw| serde_json::from_str(raw).unwrap())
            })
            .collect();
        (spans, traces)
    };
    let (before, off) = run("0");
    let (after, on) = run("1");
    assert!(off.is_empty());
    assert_eq!(before, after);
    let expected: Vec<_> = cases.into_iter().map(|(reason, src, text)| {
        let start = src.find(text).unwrap();
        json!({"reason":reason,"path":format!("{reason}.cpp"),"start":start,"end":start+text.len()})
    }).collect();
    assert_eq!(on, expected);
}
