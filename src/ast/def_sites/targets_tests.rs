//! Certificate layers and the live (non-observing) collectors on both routes.
use super::*;
use std::collections::BTreeMap;
use AssignmentSpanRoute::{Manual, Query};

include!("../../../tests/common/frozen_owners.rs");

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
    assert_eq!(frames.len(), 208);
    let sites: Vec<serde_json::Value> =
        serde_json::from_str(include_str!("../../../tests/xread_tools/s7/sites.json")).unwrap();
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
        let headers = if stem == "keyword" {
            serde_json::json!(["keyword.h", "s7_types.h"])
        } else {
            frame["headers"].clone()
        };
        if let Some(headers) = headers.as_array() {
            for h in headers {
                let h = h.as_str().unwrap();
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
        for owner in std::iter::once(file.tree.root_node()).chain(frozen_owners(file)) {
            names.push(format!("{}..{}", owner.start_byte(), owner.end_byte()));
            let (lo, hi) = file.node_line_range(&owner);
            let lines = (lo..=hi).collect();
            for route in [Manual, Query] {
                let selected = |lines: &BTreeSet<usize>, observe| {
                    collect(
                        Request {
                            file,
                            owner,
                            lines,
                            route,
                            census: &census,
                        },
                        observe,
                    )
                };
                let (spans, obs) = selected(&lines, true);
                assert_eq!(selected(&lines, false).0, spans);
                assert_eq!(
                    spans,
                    obs.iter().map(|c| c.span.clone()).collect::<Vec<_>>()
                );
                assert_eq!(
                    obs,
                    file.observe_assignment_lvalue_spans(&owner, &lines, route, &census)
                );
                if frame["case"].as_str().unwrap().starts_with("R2-") {
                    let partial = |lines: &BTreeSet<usize>| {
                        let (live, records) = selected(lines, true);
                        assert_eq!(live, selected(lines, false).0);
                        assert!(live.iter().eq(records.iter().map(|r| &r.span)));
                        records
                    };
                    assert_eq!(
                        partial(&BTreeSet::new()),
                        AssignmentSpanObservation::default()
                    );
                    for site in sites.iter().filter(|s| s[0] == key) {
                        let capture = (
                            site[1].as_u64().unwrap() as usize,
                            site[2].as_u64().unwrap() as usize,
                        );
                        if capture.0 < owner.start_byte() || capture.1 > owner.end_byte() {
                            continue;
                        }
                        let line = file.source[..capture.0]
                            .bytes()
                            .filter(|&b| b == b'\n')
                            .count()
                            + 1;
                        let isolate = |mut records: AssignmentSpanObservation| {
                            let same =
                                |r: &AssignmentSpanContribution| r.baseline_id.capture == capture;
                            records.emitted.retain(same);
                            records.removed.retain(same);
                            records
                        };
                        let full = isolate(obs.clone());
                        assert!(!full.is_empty(), "{key} {capture:?}");
                        assert_eq!(isolate(partial(&BTreeSet::from([line]))), full, "{key}");
                        let mut rest = lines.clone();
                        rest.remove(&line);
                        assert_eq!(
                            isolate(partial(&rest)),
                            AssignmentSpanObservation::default(),
                            "{key}"
                        );
                    }
                }
                if matches!(stem, "headerfield" | "headerhead") {
                    let at = file.source.find("c ?").unwrap();
                    assert!(census
                        .get(if stem == "headerhead" {
                            "HEADER"
                        } else {
                            "FIELD"
                        })
                        .is_some());
                    assert!(obs.iter().any(|r| r.span.start_byte == at));
                }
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

fn certificate(text: &str) -> Result<(), &'static str> {
    let file = parse(text);
    let byte = text.find("c ?").unwrap();
    let leaf = file
        .tree
        .root_node()
        .descendant_for_byte_range(byte, byte + 1)
        .unwrap();
    let a = std::iter::successors(Some(leaf), |n| n.parent())
        .find(|n| n.kind() == "assignment_expression")
        .unwrap();
    let t = a
        .child_by_field_name("left")
        .unwrap()
        .named_child(0)
        .unwrap();
    let census = CMacroCensus::of_file(&file);
    let lines = (1..=text.lines().count()).collect();
    targets::certify(&request(&file, &lines, &census), a, t).map(|_| ())
}

#[test]
fn xread_s7_context_boundaries() {
    let body = "int f(int c,int x,int y){ (c ? x : y)=1; return x; }";
    for text in [
        format!("void g(){{{body}}}"),
        "int f(int z {int c=1,x=0,y=1; (c ? x : y)=1; return x; }".into(),
        include_str!("../../../tests/xread_tools/s7/refgnu.cpp").to_owned(),
        include_str!("../../../tests/xread_tools/s7/methodref.cpp").to_owned(),
        include_str!("../../../tests/xread_tools/s7/ref1.cpp").to_owned(),
    ] {
        assert_eq!(certificate(&text), Err("unproved-header"), "{text}");
    }
    for text in [
        body.replace("return x;", "@; return x;"),
        format!("namespace N {{ {body} }}"),
        format!("extern \"C\" {{ {body} }}"),
        format!("void g(){{ struct L {{ {body} }}; }}"),
        include_str!("../../../tests/xread_tools/s7/member_keep.cpp").to_owned(),
        include_str!("../../../tests/xread_tools/s7/returnref.cpp").to_owned(),
    ] {
        assert_eq!(certificate(&text), Ok(()), "{text}");
    }
    let src = include_str!("../../../tests/xread_tools/s7/headerfield.cpp");
    assert_eq!(certificate(src), Ok(()));
    for ty in ["FIELD", "N::FIELD", "FIELD::Ref", "long"] {
        let src = src.replace("FIELD a", &format!("{ty} a"));
        let head = if ty == "long" { "long" } else { "FIELD" };
        assert_eq!(
            certificate(&format!("#define {head} Ref\n{src}")),
            Err(if head == "long" {
                "keyword-macro"
            } else {
                "protected-context"
            }),
            "{ty}"
        );
    }
}

#[test]
fn xread_s7_ordered_tokens() {
    use targets::tokens::unique;
    for src in [
        "size_t size_t",
        "o+NULL+NULL",
        "final final",
        "override override",
        "a::b.b",
        "int8_t int8_t",
        "offsetof(x)+offsetof(y)",
        "import import",
        "x /* y */ x",
        "x // y\nx",
        "char64_t char64_t",
    ] {
        assert_eq!(unique(src), Err("repeated-name"), "{src}");
    }
    for src in [
        "x and y and z",
        "sizeof(int)+sizeof(int)",
        "1'000u + 0x1p-3 + 25e+2",
        "x+u8\"x\"+L'x'+LR\"del(x)del\"+U'x'",
        "q /* q */ // q\n",
        "size_t + ssize_t + NULL",
    ] {
        assert_eq!(unique(src), Ok(()), "{src}");
    }
    for src in [
        "\"a\"_a",
        "'c'foo",
        "1_km",
        "R\"x(bad)\"",
        "'a",
        "x /*",
        "é",
        "\\u0041",
        "2foo",
    ] {
        assert!(unique(src).is_err(), "{src}");
    }
    assert_eq!(unique(&" ".repeat(65536)), Ok(()));
    assert_eq!(unique(&" ".repeat(65537)), Err("statement-budget"));
    assert_eq!(unique(&"+".repeat(8192)), Ok(()));
    assert_eq!(unique(&"+".repeat(8193)), Err("statement-budget"));
}

#[test]
fn xread_s7_prefix() {
    use targets::macro_prefix::check;
    let file = parse("#define DROP(...) 0\n#define MAKE() DROP\n#define OPEN DROP(\n#define MORE OPEN\n#define EMPTY\n#define JOIN(a,b) a##b\n#define CLOSE }\n");
    let macros = CMacroCensus::of_file(&file);
    assert!(macros.get("OPEN").unwrap().paren_open && macros.get("MORE").unwrap().paren_open);
    let test =
        |prefix: &str| check(&macros, &format!("{prefix}(c ? x : y)"), prefix.len()).map(|_| ());
    for src in [
        "DROP",
        "N::DROP /*x*/ (a,{",
        "MAKE() /*x*/ ()() (",
        "EMPTY (",
        "JOIN(DR,OP)(",
        "DROP (a, (b), []{",
        "MAKE() EMPTY() (",
    ] {
        assert_eq!(test(src), Err("enclosing-macro"), "{src}");
    }
    for src in [
        "DROP() ;",
        "DROP::T(",
        "/* DROP( */",
        "u8\"DROP(\\\"\"",
        "R\"t(DROP()t\"",
        "#if X\n#define OPEN (\n#endif\n",
        "#include <header.h>\n",
        "JOIN(a,b);",
        "CLOSE ;",
        "f(",
        "MAKE() + ",
        "1e+2 (",
    ] {
        assert_eq!(test(src), Ok(()), "{src}");
    }
    for src in [
        "OPEN ;",
        "MORE ;",
        ")",
        "/*",
        "é",
        "\\u00ab",
        "bad\\\nword ",
        "DROP(\n#if X\n)\n#endif\n",
        "#if X\nDROP(\n#else\n)\n#endif\n",
        "#define A 1 ",
        "DROP\n#undef DROP\n",
        "R\"bad(",
        "#endif\n",
        "// masked",
    ] {
        assert_eq!(test(src), Err("macro-prefix-uncertain"), "{src}");
    }
    assert_eq!(test(&"(".repeat(512)), Ok(()));
    assert_eq!(test(&"(".repeat(513)), Err("macro-prefix-budget"));
    assert_eq!(test(&" ".repeat(1 << 20)), Ok(()));
    assert_eq!(test(&" ".repeat((1 << 20) + 1)), Err("macro-prefix-budget"));
    assert_eq!(
        check(&macros, "\u{e9}(", 1).unwrap_err(),
        "macro-prefix-uncertain"
    );
    let f = "int f(int c,int x,int y){ (c ? x : y)=1; return x; }";
    // Keep the binder's physical line short enough to reach the prefix check.
    let padding = format!("/*{}*/\n", "x".repeat(1 << 20));
    assert_eq!(
        certificate(&format!("#define ANY 1\n{padding}{f}")),
        Err("macro-prefix-budget")
    );
    assert_eq!(certificate(&format!("{padding}{f}")), Ok(()));
    let dense = format!("#define ANY 1\n/*{}*/\n{f}", "?".repeat(8192));
    assert_eq!(certificate(&dense), Err("macro-prefix-budget"));
    let risk = check(&macros, "CLOSE ;(", 7).unwrap().unwrap();
    assert_eq!(
        (risk.spelling.as_str(), risk.reason, risk.count),
        ("CLOSE", "unbalanced", 1)
    );
}
