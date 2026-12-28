//! Decision 37. Keep this overlay usable against the admitted S6 product.
use super::*;

include!("../../../tests/common/frozen_owners.rs");

#[test]
fn xread_s6w_header_shapes() {
    let src = "void f(){ [&] {}; [&]() {}; [x, &y, this] {}; [y = x] {}; [&]<class x>() {}; }";
    let p = parse(Cpp, src);
    assert!(!p.tree.root_node().has_error());
    let lambda = |s| syntax(&p, s, "lambda_expression");
    // G-16
    for (s, kinds) in [
        ("[&] {", vec!["lambda_default_capture"]),
        ("[&]() {", vec!["lambda_default_capture"]),
        ("[x,", vec!["identifier", "identifier", "this"]),
    ] {
        let l = lambda(s);
        field(l, "body", "compound_statement");
        let cap = field(l, "captures", "lambda_capture_specifier");
        assert_eq!(
            operands(cap).iter().map(Node::kind).collect::<Vec<_>>(),
            kinds
        );
        if s.contains("()") {
            let d = field(l, "declarator", "abstract_function_declarator");
            assert_eq!(d.named_child_count(), 1);
            assert_eq!(
                field(d, "parameters", "parameter_list").named_child_count(),
                0
            );
        } else {
            assert!(l.child_by_field_name("declarator").is_none());
        }
    }
    // G-17, G-18
    let init = syntax(&p, "y = x", "lambda_capture_initializer");
    assert_eq!(p.node_text(&field(init, "left", "identifier")), "y");
    assert_eq!(p.node_text(&field(init, "right", "identifier")), "x");
    let template = field(
        lambda("<class"),
        "template_parameters",
        "template_parameter_list",
    );
    let name = syntax(&p, "x>()", "lambda_expression");
    assert_eq!(name, template.parent().unwrap());
    let pos = src.find("x>()").unwrap();
    assert_eq!(
        template
            .descendant_for_byte_range(pos, pos + 1)
            .unwrap()
            .kind(),
        "type_identifier"
    );
}

#[test]
fn xread_s6w_binder_shapes() {
    // G-19
    for src in [
        "int f(int (x)) { return 0; }",
        "void f(){ [&](int (x)) {}; }",
        "void f(){ try {} catch (int (x)) {} }",
    ] {
        let p = parse(Cpp, src);
        assert!(!p.tree.root_node().has_error(), "{src}");
        let d = syntax(&p, "(x)", "abstract_function_declarator");
        let list = field(d, "parameters", "parameter_list");
        let params = operands(list);
        assert_eq!(params.len(), 1);
        assert_eq!(params[0].kind(), "parameter_declaration");
        assert_eq!(
            p.node_text(&field(params[0], "type", "type_identifier")),
            "x"
        );
    }
    // G-20
    let p = parse(Cpp, "void f(){ long typedef x; }");
    let decl = syntax(&p, "long typedef x;", "declaration");
    assert!(!decl.has_error());
    let ty = field(decl, "type", "sized_type_specifier");
    assert_eq!(
        p.node_text(&field(ty, "type", "type_identifier")),
        "typedef"
    );
    assert!(parse(Cpp, "void f(){ int typedef x; }")
        .tree
        .root_node()
        .has_error());
    // G-21, G-22
    let p = parse(
        Cpp,
        "void f(){ using N::v; using namespace N; using enum E; if (o) {} if (int y = g(o)) {} }",
    );
    assert!(!p.tree.root_node().has_error());
    for s in ["using N::v;", "using namespace N;", "using enum E;"] {
        assert_eq!(p.node_text(&syntax(&p, s, "using_declaration")), s);
    }
    field(syntax(&p, "(o)", "condition_clause"), "value", "identifier");
    let cond = syntax(&p, "(int y", "condition_clause");
    let d = field(cond, "value", "declaration");
    assert_eq!(p.node_text(&field(d, "declarator", "identifier")), "y");
}

fn witness_path(stem: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/xread_tools")
        .join(stem)
}

// Ask the value proof directly. Neither the file-wide spelling veto nor the
// evaluation gate can make a broken lookup look conservative here.
fn proof(src: &str, name: &str) -> Option<String> {
    let p = parse(Cpp, src);
    let stmt = syntax(&p, "int (", "expression_statement");
    let req = Request {
        file: &p,
        owner: p.tree.root_node(),
        lines: &(1..=src.lines().count()).collect(),
        route: AssignmentSpanRoute::Query,
        census: &CMacroCensus::of_file(&p),
    };
    evaluation::visible_value(&req, operands(stmt)[0], name)
        .into_iter()
        .next()
        .map(|decl| p.node_text(&decl).to_owned())
}

#[test]
fn xread_s6w_file_scope_proof() {
    let src = "int gx = 1; int r0 = [] { int (n)(gx); return n; }();";
    assert_eq!(proof(src, "gx").as_deref(), Some("int gx = 1;"));
}

#[test]
fn xread_s6w_parameter_lists() {
    for (header, gain) in [
        ("[&]()", true), // W13
        ("[&](/*b*/)", true),
        ("[&]/*a*/()/*b*/", true),
        ("[&](...)", false),
        ("[&](/*a*/ ... /*b*/)", false),
    ] {
        let src = format!("int w13(int x) {{ return {header} {{ int (n)(x); return n; }}(); }}");
        let p = parse(Cpp, &src);
        assert!(!p.tree.root_node().has_error(), "{src}");
        let lambda = syntax(&p, header, "lambda_expression");
        let d = field(lambda, "declarator", "abstract_function_declarator");
        let params = field(d, "parameters", "parameter_list");
        assert!(operands(params).is_empty());
        assert_eq!(
            params
                .children(&mut params.walk())
                .any(|c| c.kind() == "..."),
            !gain
        );
        assert_eq!(
            proof(&src, "x").as_deref(),
            gain.then_some("int x"),
            "{src}"
        );
        check(Cpp, &src.replace("(n)", if gain { "(@n)" } else { "(n)" }));
    }
}

#[test]
fn xread_s6w_recovered_header() {
    let damaged = "int f(int x){ return [&]() { int (n)(x); return + ; }(); }";
    let p = parse(Cpp, damaged);
    let lambda = syntax(&p, "[&]", "lambda_expression");
    assert!(field(lambda, "body", "compound_statement").has_error());
    assert_eq!(proof(damaged, "x").as_deref(), Some("int x"));
    check(Cpp, &damaged.replace("(n)", "(@n)"));
    let missing = "int f(int x){ return [& () { int (n)(x); return n; }(); }";
    let p = parse(Cpp, missing);
    let l = syntax(&p, "[&", "lambda_expression");
    let captures = field(l, "captures", "lambda_capture_specifier");
    assert!(captures
        .children(&mut captures.walk())
        .any(|n| n.is_missing() && n.kind() == "]"));
    assert_eq!(proof(missing, "x"), None);
    check(Cpp, missing);
    for header in ["[&] ! ()", "[&]() !"] {
        let src = format!("int f(int x){{ return {header} {{ int (n)(x); return n; }}(); }}");
        let p = parse(Cpp, &src);
        let l = syntax(&p, header, "lambda_expression");
        assert!(!field(l, "captures", "lambda_capture_specifier").has_error());
        assert!(!field(l, "declarator", "abstract_function_declarator").has_error());
        assert!(!field(l, "body", "compound_statement").has_error());
        assert!(l.children(&mut l.walk()).any(|n| n.is_error()));
        assert_eq!(proof(&src, "x"), None, "{src}");
        check(Cpp, &src);
    }
}

#[test]
fn xread_s6w_lookup_barriers() {
    for stem in [
        "X01", "X02", "X03", "X04", "X05", "X06", "X07", "X08", "X10", "A02", "A04if", "A04range",
        "A06type", "A06value", "L06",
    ] {
        let src = std::fs::read_to_string(witness_path(&format!("s6w/{stem}.cpp"))).unwrap();
        let arg = if src.contains("(bx);") {
            "bx"
        } else if stem == "X10" {
            "nx"
        } else {
            "x"
        };
        assert_eq!(proof(&src, arg), None, "{stem}");
    }
    for (src, name) in [
        (
            "int gx; int r = [](int a = [] { int (n)(gx); return n; }()) { return a; }();",
            "gx",
        ),
        (
            "int f(int x){return [y = [&] { int (n)(x); return n; }()] { return y; }();}",
            "x",
        ),
        (
            "int f(int x){return [&](int x){ int (n)(x); return n; }(1);}",
            "x",
        ),
        (
            "int f(int x){return [x=1]{ int (n)(x); return n; }();}",
            "x",
        ),
        (
            "int f(int x){return [&]<class x=int>(){ int (h)(x); return 0; }();}",
            "x",
        ),
        (
            "template<class... T> void f(int x,T... args){[&args..., &x]{int (n)(x);}();}",
            "x",
        ),
    ] {
        assert_eq!(proof(src, name), None, "{src}");
    }
}

#[test]
fn xread_s6w_owners_use_live_collectors() {
    let frames: BTreeMap<String, serde_json::Value> = serde_json::from_str(
        &std::fs::read_to_string(witness_path("s6w/witness-owners.json")).unwrap(),
    )
    .unwrap();
    let mut fixtures = BTreeSet::new();
    for name in ["s6w/additions.json", "s6w/controls.json"] {
        let rows: BTreeMap<String, serde_json::Value> =
            serde_json::from_str(&std::fs::read_to_string(witness_path(name)).unwrap()).unwrap();
        fixtures.extend(
            rows.keys()
                .map(|id| id.split_once('@').unwrap().0.to_owned()),
        );
    }
    assert!(frames.keys().eq(fixtures.iter()));
    for (fixture, frame) in frames {
        let stem = fixture.strip_prefix("cpp/").unwrap();
        let lane = if matches!(stem, "builtin" | "imports") {
            "s6"
        } else {
            "s6w"
        };
        let path = witness_path(&format!("{lane}/{stem}.cpp"));
        let src = std::fs::read_to_string(&path).unwrap();
        let p = ParsedFile::parse(path.to_str().unwrap(), &src, Cpp).unwrap();
        let census = CMacroCensus::of_file(&p);
        let mut owners = Vec::new();
        for owner in std::iter::once(p.tree.root_node()).chain(frozen_owners(&p)) {
            owners.push(format!("{}..{}", owner.start_byte(), owner.end_byte()));
            let (lo, hi) = p.node_line_range(&owner);
            for route in [AssignmentSpanRoute::Query, AssignmentSpanRoute::Manual] {
                r2::live_and_observed(&Request {
                    file: &p,
                    owner,
                    lines: &(lo..=hi).collect(),
                    route,
                    census: &census,
                });
            }
        }
        assert_eq!(serde_json::json!(owners), frame["owners"], "{fixture}");
    }
}

#[test]
fn xread_s6w_s4b_isolation() {
    let sizeof = "int f(int x) { return [&] { return (int)sizeof(x++); }(); }";
    let typeid = "#include <typeinfo>\nstruct P { virtual ~P(); }; struct A { P& operator++(int); }; void f(int x) { [&](A x) { auto &t = typeid(x++); }(A{}); }";
    for (src, expected_emitted) in [(sizeof, vec![]), (typeid, vec![(126, 127)])] {
        let p = parse(Cpp, src);
        let byte = src.find("x++").unwrap();
        let at_x = |records: &[AssignmentSpanContribution]| {
            records
                .iter()
                .map(|c| (c.span.start_byte, c.span.end_byte))
                .filter(|&(start, end)| start <= byte && byte < end)
                .collect::<Vec<_>>()
        };
        for owner in std::iter::once(p.tree.root_node()).chain(p.all_functions()) {
            let range = owner.byte_range();
            if !range.contains(&byte) {
                continue;
            }
            for route in [AssignmentSpanRoute::Query, AssignmentSpanRoute::Manual] {
                let obs = r2::live_and_observed(&Request {
                    file: &p,
                    owner,
                    lines: &(1..=src.lines().count()).collect(),
                    route,
                    census: &CMacroCensus::of_file(&p),
                });
                assert_eq!(
                    at_x(&obs.emitted),
                    expected_emitted,
                    "{src} {route:?} {range:?}"
                );
                let removed = at_x(&obs.removed);
                assert!(removed.is_empty(), "{src} {route:?} {range:?} {removed:?}");
            }
        }
    }
}

#[test]
fn xread_s6w_certificate_controls() {
    for prefix in [
        "unsigned typedef",
        "short typedef",
        "signed typedef",
        "long long typedef",
        "long const typedef",
        "const long typedef",
        "long typedef const",
    ] {
        check(
            Cpp,
            &format!("void f(){{ {prefix} x; [&]{{ int (h)(x); }}(); }}"),
        );
    }
    for src in [
        "void f(){__label__ x; [&]{int (h)(x);}();}",
        "void f(int x){struct L {\n#define x int\nint a; }; int (h)(x);}",
        "#define MKX() struct x { int a; }\nvoid f(int x){ { MKX(); int (h)(x); } }",
        "#define DECLX struct x { int a; }\nvoid f(int x){ { DECLX; int (h)(x); } }",
        "#define MKX() struct x { int a; }\nvoid f(int x){ MKX(); int (h)(x); }",
        "#define PICK() DROP\n#define DROP(...) 0\nvoid f(int x){ PICK()([&]{int (n)(x);}); }",
        "#define if(...) (void)\nvoid f(int x){if(x) [&]{int (n)(x);}();}",
        "#define METHOD void C::\nint x; METHOD f(){[&]{int (n)(x);}();}",
        "#if 0\n#include <é>\n#endif\nvoid f(int x){[&]{int (n)(x);}();}",
        "void f(int x){int é=0; [&]{int (n)(x);}();}",
        r"void f(int x){int \u00e9=0; [&]{int (n)(x);}();}",
        r#"extern "C" { void f(int x){[&]{int (n)(x);}();} )"#,
        "void f(int x){[&]{int (n)(x), (*p)[2]=0;}();}\n#define x int",
    ] {
        check(Cpp, src);
    }
}

#[test]
fn xread_s6w_value_and_list() {
    // The only macro use is before the local member, outside its own interval.
    let outer = std::fs::read_to_string(witness_path("s6w/Interval.cpp")).unwrap();
    check(Cpp, &outer);
    let clean = outer.replace("a = M", "a = 1").replace("(n)", "(@n)");
    assert_eq!(check_lines(Cpp, &clean, None), 3);
    body("[/*a*/ &](/*b*/){ int (@n)(x); }();");
    body("[&]{int (*@p)[2]=0,(@m)(x);}();");
    body("[&]{int (@n)(x);}();");
    body("[&]{int (n)(x+1);}();");
    body("[&]{int (*p)[2]=0,(m)(hq);}();");
}

#[test]
fn xread_s6w_stop_reasons() {
    let budget = format!(
        "void f(int x){{ {} [&]{{int (n)(x);}}(); }}",
        "0;".repeat(1100)
    );
    let cases = [
        ("lambda-header", "void f(int x){[x=1]{int (n)(x);}();}"),
        (
            "class",
            "int x; struct C{void f(){[&]{int (n)(x);}();} using x=int;};",
        ),
        (
            "statement-header",
            "void f(int x){if(x){[&]{int (n)(x);}();}}",
        ),
        (
            "macro",
            "#define M 1\nvoid f(int x){int a=M; [&]{int (n)(x);}();}",
        ),
        ("binder-type", "void f(Q x){[&]{int (n)(x);}();}"),
        ("budget", budget.as_str()),
        ("other", "void f(){[&]{int (n)(x);}();}"),
    ];
    if std::env::var_os("PRISM_S6W_CHILD").is_some() {
        for (reason, src) in cases {
            let p = ParsedFile::parse(&format!("{reason}.cpp"), src, Cpp).unwrap();
            let result = p.observe_assignment_lvalue_spans(
                &p.tree.root_node(),
                &(1..=src.lines().count()).collect(),
                AssignmentSpanRoute::Query,
                &CMacroCensus::of_file(&p),
            );
            println!("S6WOBS {reason} {result:?}");
        }
        return;
    }
    let run = |flag| {
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                concat!(module_path!(), "::xread_s6w_stop_reasons")
                    .split_once("::")
                    .unwrap()
                    .1,
                "--nocapture",
                "--test-threads=1",
            ])
            .env("PRISM_S6W_CHILD", "1")
            .env("PRISM_XREAD_PHASE_TRACE", flag)
            .output()
            .unwrap();
        let stdout = String::from_utf8(out.stdout).unwrap();
        assert!(
            out.status.success()
                && stdout.contains("test result: ok. 1 passed; 0 failed; 0 ignored;"),
            "{stdout}"
        );
        let obs: Vec<_> = stdout
            .lines()
            .filter_map(|s| s.split_once("S6WOBS ").map(|(_, v)| v.to_owned()))
            .collect();
        assert_eq!(obs.len(), cases.len());
        let traces: Vec<serde_json::Value> = String::from_utf8(out.stderr)
            .unwrap()
            .lines()
            .filter_map(|s| {
                s.strip_prefix("#1075 ")
                    .map(|v| serde_json::from_str(v).unwrap())
            })
            .collect();
        (obs, traces)
    };
    let (before, off) = run("0");
    let (after, on) = run("1");
    assert_eq!(before, after);
    assert!(off.is_empty());
    let expected: Vec<_>=cases.into_iter().map(|(reason,src)|{
        let start=src.find("int (n)(x)").unwrap();
        serde_json::json!({"reason":format!("direct-init-unproved:{reason}"),"path":format!("{reason}.cpp"),"start":start,"end":start+10})
    }).collect();
    assert_eq!(on, expected);
}
