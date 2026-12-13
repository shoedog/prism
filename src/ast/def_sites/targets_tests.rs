//! Certificate layers and the live (non-observing) collectors on both routes.
use super::*;
use std::collections::BTreeMap;
use AssignmentSpanRoute::{Manual, Query};

fn parse(text: &str) -> ParsedFile {
    ParsedFile::parse("test.cpp", text, Language::Cpp).unwrap()
}

fn request<'a>(
    file: &'a ParsedFile,
    lines: &'a BTreeSet<usize>,
    census: &'a CMacroCensus,
) -> Request<'a, 'a> {
    Request {
        file,
        owner: file.tree.root_node(),
        lines,
        census,
        route: Query,
    }
}

fn binder(text: &str) -> Result<String, &'static str> {
    let file = parse(text);
    let start = text.rfind("v ?").unwrap();
    let at = file
        .tree
        .root_node()
        .descendant_for_byte_range(start, start + 1)
        .unwrap();
    assert_eq!(at.kind(), "identifier");
    let lines = BTreeSet::from([1]);
    let census = CMacroCensus::of_file(&file);
    evaluation::scalar_binder(&request(&file, &lines, &census), at, "v")
        .map(|n| file.node_text(&n).to_owned())
}

#[test]
fn xread_s7_scalar_binders() {
    for decl in [
        "int v",
        "bool v",
        "unsigned long v",
        "int *v",
        "const int *v",
    ] {
        let src = format!("void f({decl}){{ (v ? x : y) = q; }}");
        assert_eq!(binder(&src).as_deref(), Ok(decl));
        let src = format!("void f(){{ {decl}; (v ? x : y) = q; }}");
        assert_eq!(binder(&src), Ok(format!("{decl};")));
    }
    for decl in [
        "K v",
        "E v",
        "hint v",
        "auto v = 1",
        "int v[3]",
        "int v(int)",
        "int (*v)(int)",
        "long typedef v",
    ] {
        let src = format!(
            "struct K{{}}; enum E{{A}}; typedef int hint; void f(){{ {decl}; (v ? x : y) = q; }}"
        );
        assert_eq!(binder(&src).unwrap_err(), "binder-type", "{src}");
    }
}

#[test]
fn xread_s7_lookup_barriers() {
    for (src, reason) in [
        ("void f(int a){ int &v=a; (v ? x : y) = q; }", "other"),
        ("struct S{int v; void f(){ (v ? x : y) = q; }};", "class"),
        (
            "void f(int v){ [&]{ (v ? x : y) = q; }(); }",
            "lambda-header",
        ),
        (
            "void f(int v){ if(q){ (v ? x : y) = q; }}",
            "statement-header",
        ),
    ] {
        assert_eq!(
            binder(src).unwrap_err(),
            format!("direct-init-unproved:{reason}"),
            "{src}"
        );
    }
}

#[test]
fn xread_s7_closed_forms() {
    // Go straight to the certificate. Some of these forms have no exact
    // condition span, so an empty removal ledger alone is not evidence.
    let check = |prefix: &str, cond: &str, rhs: &str, reason: &str| {
        let src = format!("void f(int o,int p,int x,int y){{{prefix}({cond} ? x : y) = {rhs};}}");
        let file = parse(&src);
        let lines = BTreeSet::from([1]);
        let census = CMacroCensus::of_file(&file);
        let start = src.find('{').unwrap() + 1 + prefix.len();
        let a = file
            .tree
            .root_node()
            .descendant_for_byte_range(start, src.rfind(';').unwrap())
            .unwrap();
        assert_eq!(a.kind(), "assignment_expression");
        assert_eq!(a.has_error(), reason == "enclosing-error");
        let t = a
            .child_by_field_name("left")
            .unwrap()
            .named_child(0)
            .unwrap();
        assert_eq!(t.kind(), "conditional_expression");
        assert_eq!(
            targets::certify(&request(&file, &lines, &census), a, t).unwrap_err(),
            reason,
            "{cond}"
        );
    };
    for cond in [
        "sizeof(o)",
        "(int)o",
        "o.n",
        "o[0]",
        r#""s""#,
        "this",
        "((o) = p)",
        "(o)++",
        "o-- && p",
    ] {
        check("", cond, "1", "operand-form");
    }
    check("", "o", "@ 1", "enclosing-error");
    check(&"0;".repeat(1100), "o", "1", "direct-init-unproved:budget");
    check(
        "",
        "o",
        &format!("g({}1)", "1,".repeat(1100)),
        "statement-budget",
    );
}

#[test]
fn xread_s7_ledger() {
    let file = parse(include_str!(
        "../../../tests/fixtures/dfg_xread/cpp/s02_scope.cpp"
    ));
    let census = CMacroCensus::of_file(&file);
    let mut checked = 0;
    for owner in std::iter::once(file.tree.root_node())
        .chain(file.all_functions())
        .filter(|o| o.byte_range().contains(&206))
    {
        let (lo, hi) = file.node_line_range(&owner);
        let lines = (lo..=hi).collect();
        for route in [Manual, Query] {
            let req = Request {
                owner,
                route,
                ..request(&file, &lines, &census)
            };
            let mut expected = evaluation::finish(&req, cpp::collect(&req, true), true).1;
            for byte in [206, 210, 214] {
                assert_eq!(
                    expected
                        .iter()
                        .filter(|r| r.span.start_byte == byte)
                        .count(),
                    1
                );
            }
            let i = expected
                .iter()
                .position(|r| r.span.start_byte == 206)
                .unwrap();
            let mut record = expected.emitted.remove(i);
            assert_eq!(record.span.end_byte, 207);
            record.rule_id = "builtin-conditional";
            record.disposition = "read-or-nonvariable";
            expected.removed.push(record);
            assert_eq!(collect(req, true).1, expected);
            checked += 1;
        }
    }
    assert_eq!(checked, 4);
}

#[test]
fn xread_s7_census_and_lines() {
    let text = "int f(int o,int q){int x=1,y=2;\n(o ? x : y) = q;\nreturn x+y;}";
    let file = parse(text);
    let mut incomplete = CMacroCensus::of_file(&parse("#if 0\n#include <é>\n#endif\n"));
    assert!(incomplete.incomplete());
    let all = BTreeSet::from([1, 2, 3]);
    let req = request(&file, &all, &incomplete);
    let a = file
        .tree
        .root_node()
        .descendant_for_byte_range(text.find("(o ?").unwrap(), text.find("= q;").unwrap() + 3)
        .unwrap();
    assert_eq!(a.kind(), "assignment_expression");
    assert_eq!(
        targets::certify(
            &req,
            a,
            a.child_by_field_name("left")
                .unwrap()
                .named_child(0)
                .unwrap()
        )
        .unwrap_err(),
        "macro-census-incomplete"
    );
    let byte = text.find("o ?").unwrap();
    assert!(collect(req, true)
        .1
        .iter()
        .any(|c| c.span.start_byte == byte));
    incomplete = CMacroCensus::of_file(&file);
    let skipped = BTreeSet::from([1, 3]);
    let obs = collect(request(&file, &skipped, &incomplete), true).1;
    assert!(obs
        .iter()
        .chain(&obs.removed)
        .all(|c| c.span.start_byte != byte));
    let obs = collect(request(&file, &all, &incomplete), true).1;
    assert!(obs.removed.iter().any(|c| c.span.start_byte == byte));

    // A placement list can have a keyword head. Macro reasons still win
    // inside a protected reference, including for the shared callee walk.
    // A qualifier alone is not a list head.
    let body =
        "[]{struct L {int f(int c,int x,int y){(c ? x : y)=1; return x;}}; return L{}.f(1,2,3);}()";
    for (definition, prefix, suffix, refusal) in [
        (
            "new(...) new",
            "auto v = new ((void*)(long) ",
            ") int(0)",
            Some("enclosing-macro"),
        ),
        (
            "WRAP wrap",
            "auto&& v = (WRAP)(",
            ")",
            Some("enclosing-macro"),
        ),
        (
            "T(...) int(0)",
            "auto&& v = new N::T(",
            ")",
            Some("enclosing-macro"),
        ),
        ("N(...) unused", "auto v = new N::T(", ")", None),
    ] {
        let src = format!("#define {definition}\n{prefix}{body}{suffix};");
        let file = parse(&src);
        let census = CMacroCensus::of_file(&file);
        let root = file.tree.root_node();
        assert!(!root.has_error());
        let start = src.find("(c ?").unwrap();
        let a = root
            .descendant_for_byte_range(start, start + "(c ? x : y)=1".len())
            .unwrap();
        assert_eq!(a.kind(), "assignment_expression");
        let t = a
            .child_by_field_name("left")
            .unwrap()
            .named_child(0)
            .unwrap();
        assert_eq!(
            targets::certify(&request(&file, &all, &census), a, t).err(),
            refusal,
            "{src}"
        );
    }
}

#[test]
fn xread_s7_dispatch() {
    let source = include_str!("../../../tests/xread_tools/s7/c11.c");
    for lang in [Language::C, Language::Cpp] {
        let file = ParsedFile::parse("same", source, lang).unwrap();
        let census = CMacroCensus::of_file(&file);
        let lines = BTreeSet::from([1]);
        let req = request(&file, &lines, &census);
        let got = collect(Request { ..req }, true).1;
        if lang == Language::C {
            assert_eq!(
                got,
                evaluation::finish(&req, declarations::collect(&req, true), true).1
            );
            assert!(got
                .iter()
                .any(|r| r.span.start_byte == 32 && r.dispatch == DefSiteDispatch::C));
        } else {
            assert!(got
                .removed
                .iter()
                .any(|r| r.span.start_byte == 32 && r.rule_id == "builtin-conditional"));
        }
    }
}

#[test]
fn xread_s7_live_owners() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let dir = root.join("xread_tools/s7");
    let frames: BTreeMap<String, serde_json::Value> = serde_json::from_str(include_str!(
        "../../../tests/xread_tools/s7/witness-owners.json"
    ))
    .unwrap();
    assert_eq!(frames.len(), 134);
    for (key, frame) in frames {
        let (ext, stem) = key.split_once('/').unwrap();
        let name = format!("{stem}.{ext}");
        let path = if stem == "s02_scope" {
            root.join("fixtures/dfg_xread/cpp").join(&name)
        } else {
            dir.join(&name)
        };
        let file = ParsedFile::parse(
            &name,
            &std::fs::read_to_string(path).unwrap(),
            if ext == "cpp" {
                Language::Cpp
            } else {
                Language::C
            },
        )
        .unwrap();
        let mut files = BTreeMap::from([(name.clone(), file)]);
        if stem == "keyword" {
            for h in ["keyword.h", "s7_types.h"] {
                files.insert(
                    h.into(),
                    ParsedFile::parse(
                        h,
                        &std::fs::read_to_string(dir.join(h)).unwrap(),
                        Language::Cpp,
                    )
                    .unwrap(),
                );
            }
        }
        let file = &files[&name];
        let census = CMacroCensus::from_files(&files);
        let mut names = Vec::new();
        for owner in std::iter::once(file.tree.root_node()).chain(file.all_functions()) {
            names.push(format!("{}..{}", owner.start_byte(), owner.end_byte()));
            let (lo, hi) = file.node_line_range(&owner);
            let lines = (lo..=hi).collect();
            for route in [Manual, Query] {
                let run = |observe| {
                    collect(
                        Request {
                            file,
                            owner,
                            lines: &lines,
                            route,
                            census: &census,
                        },
                        observe,
                    )
                };
                let (spans, obs) = run(true);
                assert_eq!(run(false).0, spans);
                assert_eq!(
                    spans,
                    obs.iter().map(|c| c.span.clone()).collect::<Vec<_>>()
                );
                assert_eq!(
                    obs,
                    file.observe_assignment_lvalue_spans(&owner, &lines, route, &census)
                );
                if stem == "keyword" {
                    assert!(census.get("long").is_some());
                    assert!(obs.iter().any(|r| r.span.start_byte == 50));
                    assert!(!obs
                        .removed
                        .iter()
                        .any(|r| r.rule_id == "builtin-conditional"));
                }
            }
        }
        assert_eq!(serde_json::json!(names), frame["owners"]);
    }
}
