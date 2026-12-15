//! Exercise the public collector and compare its complete pre-S6 observation on each route.
use super::super::*;
use crate::cpg::FlowConfidence;
use crate::data_flow::DataFlowGraph;
use std::collections::BTreeMap;
use Language::{Cpp, C};

#[path = "builtin_r1_tests.rs"]
mod r1;
#[path = "builtin_r2_tests.rs"]
mod r2;
#[path = "builtin_s6w_tests.rs"]
mod s6w;

fn filename(lang: Language) -> &'static str {
    match lang {
        C => "x.c",
        Cpp => "x.cpp",
        _ => unreachable!(),
    }
}

fn parse(lang: Language, src: &str) -> ParsedFile {
    ParsedFile::parse(filename(lang), src, lang).unwrap()
}

// '@' marks each expected new identifier. Compare all old observations,
// including wide proxies, duplicate ordinals and previously removed records.
fn check_lines(lang: Language, marked: &str, selected: Option<usize>) -> usize {
    check_source(lang, marked, selected, None)
}

fn check_source(
    lang: Language,
    marked: &str,
    selected: Option<usize>,
    header: Option<&str>,
) -> usize {
    let mut pieces = marked.split(if lang == C { '\0' } else { '@' });
    let mut src = pieces.next().unwrap().to_owned();
    let mut expected = Vec::new();
    for part in pieces {
        let name = part
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .next()
            .unwrap();
        assert!(!name.is_empty());
        expected.push((src.len(), src.len() + name.len(), name));
        src.push_str(part);
    }
    let mut files = BTreeMap::from([(filename(lang).to_owned(), parse(lang, &src))]);
    if let Some(text) = header {
        files.insert(
            "h.h".to_owned(),
            ParsedFile::parse("h.h", text, Cpp).unwrap(),
        );
    }
    let file = &files[filename(lang)];
    let census = if header.is_some() {
        CMacroCensus::from_files(&files)
    } else {
        CMacroCensus::of_file(file)
    };
    let mut containing = 0;
    for owner in std::iter::once(file.tree.root_node()).chain(file.all_functions()) {
        let (a, b) = file.node_line_range(&owner);
        let lines: BTreeSet<_> = (a..=b)
            .filter(|i| selected.is_none_or(|line| line == *i))
            .collect();
        let mut wanted = Vec::new();
        for &(start, end, name) in &expected {
            if owner.start_byte() <= start
                && end <= owner.end_byte()
                && lines.contains(&(1 + src[..start].bytes().filter(|&b| b == b'\n').count()))
            {
                wanted.push((start, end, name.to_owned()));
            }
        }
        if !wanted.is_empty() {
            containing += 1;
        }
        for route in [AssignmentSpanRoute::Query, AssignmentSpanRoute::Manual] {
            let req = Request {
                file,
                owner,
                lines: &lines,
                route,
                census: &census,
            };
            let settled = match lang {
                C => evaluation::finish(&req, declarations::collect(&req, true), true),
                Cpp => evaluation::finish(&req, cpp::collect(&req, true), true),
                _ => unreachable!(),
            };
            let dispatch = if lang == Cpp {
                DefSiteDispatch::Cpp
            } else {
                DefSiteDispatch::C
            };
            let (_, before) = super::super::updates::collect(&req, dispatch, true, settled);
            let observed = r2::live_and_observed(&req);
            let actual: Vec<_> = observed
                .iter()
                .filter(|r| r.rule_id == "builtin-recovery")
                .map(|r| (r.span.start_byte, r.span.end_byte, r.span.path.to_string()))
                .collect();
            assert_eq!(
                actual,
                wanted,
                "{lang:?} {route:?} {:?}\n{src}",
                owner.byte_range()
            );
            let retained: Vec<_> = observed
                .iter()
                .filter(|r| r.rule_id != "builtin-recovery")
                .cloned()
                .collect();
            assert_eq!(retained, before.emitted);
            assert_eq!(observed.removed, before.removed);
        }
    }
    containing
}

fn check(lang: Language, marked: &str) {
    check_lines(lang, marked, None);
}

fn body(code: &str) {
    check(Cpp, &format!("int f(int x,int o){{\n{code}\nreturn x;}}"));
}

#[test]
fn xread_s6_pointer_and_reference_to_array_define() {
    for decl in [
        "int (&@r)[2] = a",
        "int (*@pa)[16] = &arr",
        "int (*@pv)[o] = 0",
        "int (*@p)[] = 0",
        "int (*@p)[2][3] = 0",
        "int (**@pp)[2] = 0",
        "int (*@q)[2] = {}",
        "int /* gap */ (/* inside */ *@p)[2] = 0",
        "int\n(*@p)[2] = 0",
    ] {
        body(&format!("{decl};"));
    }
}

// Each prefix declares x as a type. Removing typedef gives its value twin.
const TYPEDEF_PREFIXES: &[&str] = &[
    "long typedef",
    "unsigned typedef",
    "long long typedef",
    "short typedef",
    "signed typedef",
    "unsigned long typedef",
    "int typedef",
    "char typedef",
    "double typedef",
    "const typedef int",
    "typedef long",
    "long typedef int",
];

#[test]
fn xread_s6_direct_init_defines() {
    for prefix in TYPEDEF_PREFIXES {
        let ty = prefix.replace("typedef", "");
        check(Cpp, &format!("void f(){{{ty} x=1; int (@h)(x);}}"));
    }
    check(
        Cpp,
        "void f(){static long /* typedef */ int x=1; int (@h)(x);}",
    );
    check(Cpp, "void f(){auto x=1; int (@h)(x);}");
    check(Cpp, "void f(){long (a), x=1; int (@h)(x);}");
    check(Cpp, "void f(){int a[2], x=1; int (@h)(x);}");
    for decl in [
        "int (*@pb)[2](0)",
        "int (&@ra)[16](arr)",
        "int (@k)(7)",
        "char (@c)('a')",
        "bool (@b)(true)",
        "int (*@d)[2](nullptr)",
        "int (@n)(x)",
        "int z=1; int (@n)(z)",
        "bool (@s)(\"abc\")",
        "bool (@s)(\"a\" \"b\")",
        r#"bool (@s)(R"(abc)")"#,
        "bool (@b)(false)",
        "int (*@d)(nullptr)",
    ] {
        body(&format!("{decl};"));
    }
}

#[test]
fn xread_s6_later_declarators_define() {
    use crate::data_flow::{
        VarAccessKind::{Def, Use},
        VarLocation,
    };

    let src = "int f(int (*pa)[2]){\nint two[2];\n{int (pad)=0, (*pa)[2]=&two;\nif(pa==0)return 1;}\nreturn pa==0;\n}";
    let g = graph(src);
    // The outer parameter supplies this line-start Use even before S6 (#1076).
    // VarLocation equality omits bytes, so compare the actual occurrences.
    let occurrence = |v: &VarLocation| (v.path.clone(), v.kind, v.line, v.start_byte, v.end_byte);
    let pa = crate::access_path::AccessPath::simple("pa");
    let anchor = (pa.clone(), Use, 3, 33, 33);
    let uses: Vec<_> = g
        .uses()
        .flat_map(|(_, sites)| sites.iter())
        .filter(|u| u.path == pa && u.line == 3)
        .map(occurrence)
        .collect();
    assert_eq!(uses, [anchor.clone()]);
    let incident: Vec<_> = g
        .edges()
        .iter()
        .map(|e| (occurrence(e.from), occurrence(e.to), g.label(e.from, e.to)))
        .filter(|(from, to, _)| from == &anchor || to == &anchor)
        .collect();
    assert_eq!(
        incident,
        [((pa, Def, 1, 12, 14), anchor, Some(FlowConfidence::Exact))]
    );

    body("int (@n)(x), (@m)(x);");
    body("int (a)=1, @b(x), (*@c)[2]=0;");
    body("int (u), (*@v)[2]=0;");
}

#[test]
fn xread_s6_for_init_and_init_statement_define() {
    body("for(int (@i)(0); i<4; i++){} for(int (*@p)[2]=0; p;){} if(int (*@q)[2]=0; q==0){}");
}

#[test]
fn xread_s6_statement_hosts_define() {
    body("[&]{ int (*@p)[2]=0; }(); int a=({int (*@q)[2]=0; 1;});");
    body("label: int (*@p)[2]=0; switch(x){case 0: int (*@q)[2]=0;} if(x) int (*@z)[2]=0;");
    body("struct Local {int g(){int (*@z)[2]=0;return z==0;}};");
}

#[test]
fn xread_s6_keywords_define() {
    for kw in ["char", "bool", "float", "double"] {
        body(&format!("{kw} (*@p)[2]=0;"));
    }
}

#[test]
fn xread_s6_macro_values_define() {
    check(
        Cpp,
        "#define N 2\n#define ID(x) x\nvoid f(){int a[N];int (*@p)[N]=ID(&a);}",
    );
}

#[test]
fn xread_s6_shadowing_declaration_defines() {
    body("{int (*@x)[2]=0;} int local=1; {int (*@local)[2]=0;}");
}

#[test]
fn xread_s6_evaluated_contexts_define() {
    body("(void)(([&]{int (*@p)[2]=0;return 1;}()));");
    body("(void)(((void)(int (*)[((([&]{int (*@p)[2]=0;return 1;}()))&7)+1])0,1));");
    body("(void)(__builtin_choose_expr(1,(([&]{int (*@p)[2](0);return 1;}())),0));");
}

#[test]
fn xread_s6_routes_and_owners_agree() {
    r2::witness_owners();
    assert_eq!(
        check_lines(Cpp, "void f(){struct L{void g(){int (*@p)[2]=0;}};}", None),
        3
    );
}

fn graph(src: &str) -> DataFlowGraph {
    DataFlowGraph::build(&BTreeMap::from([("x.cpp".into(), parse(Cpp, src))]))
}

#[test]
fn xread_s6_gain_reaches_use() {
    let g = graph("int f(){int two[2];\nint (*pa)[2]=&two;\nreturn pa==0;\n}");
    assert!(g.labels().any(|(e, l)| e.from.line == 2
        && e.to.line == 3
        && e.from.var_name() == "pa"
        && e.to.var_name() == "pa"
        && l == FlowConfidence::Exact));
}

#[test]
fn xread_s6_parity_with_parsed_twin() {
    use crate::cpg::{
        FlowConfidence::{Exact, NameOnly},
        FlowDoubt::{CfgIncomplete, Killed},
    };
    use crate::data_flow::VarAccessKind::{Def, Use};

    let killed = NameOnly(Killed { kill_line: 3 });
    let layouts = [
        (
            "int f(){\nTYPE two[2];\nTYPE (*pa)[2]=&two;\nreturn pa==0;\n}",
            &[(3, 4, Exact)][..],
            &[][..],
        ),
        (
            "int f(TYPE (*pa)[2]){\nTYPE two[2];\n{TYPE (*pa)[2]=&two;\nif(pa==0)return 1;}\nreturn pa==0;\n}",
            &[(1, 5, killed), (3, 1, NameOnly(CfgIncomplete)), (3, 4, Exact), (3, 5, Exact)],
            // #1076 owns removal of the declarator read and outer-parameter edges.
            // Both edges were Exact before S6. The inner def now kills 1 -> 4.
            &[(1, 3, Exact), (1, 4, killed)],
        ),
    ];
    let pa = crate::access_path::AccessPath::simple("pa");
    for (layout, common, residual) in layouts {
        for ty in ["long", "int"] {
            let src = layout.replace("TYPE", ty);
            let name = src.rfind("(*pa)").unwrap() + 2;
            let g = graph(&src);
            let mut actual = Vec::new();
            for e in g.edges().iter() {
                let label = g.label(e.from, e.to).expect("unlabelled twin edge");
                assert_eq!((e.from.kind, e.to.kind), (Def, Use), "{src}");
                for endpoint in [e.from, e.to] {
                    assert_eq!(endpoint.path, pa, "{src}");
                    if ty == "int" && endpoint.line == 3 {
                        assert_eq!(
                            endpoint.start_byte..endpoint.end_byte,
                            name..name + 2,
                            "{src}"
                        );
                    }
                }
                actual.push((e.from.line, e.to.line, label));
            }
            let mut expected = common.to_vec();
            if ty == "int" {
                expected.extend_from_slice(residual);
            }
            actual.sort_unstable();
            if ty == "long" {
                // The pre-S6 parsed producer repeats identical line/label edges.
                actual.dedup();
            }
            expected.sort_unstable();
            assert_eq!(actual, expected, "{src}");
        }
    }
}

#[test]
fn xread_s6_alias_witness() {
    let src = "int f(int (*q)[2]){int a[2];\nint (*p)[2]=&a;\np=q;\nreturn p==0;}";
    let start = src.find("(*p)").unwrap() + 2;
    let g = graph(src);
    let mut sites: Vec<_> = g
        .defs()
        .flat_map(|(_, ds)| ds.iter())
        .filter(|d| d.start_byte == start && d.end_byte == start + 1)
        .map(|d| {
            (
                d.file.as_str(),
                d.function.as_str(),
                d.function_start_line,
                d.var_name(),
            )
        })
        .collect();
    sites.sort_unstable();
    println!("alias p -> q at {start}, definitions {sites:?}");
    assert_eq!(sites, [("x.cpp", "f", 1, "p"), ("x.cpp", "f", 1, "q")]);
}

#[test]
fn xread_s6_represented_names_are_not_duplicated() {
    body("int (n)=x;int (*p)=&o;int (&r)=o;int (&&s)=static_cast<int&&>(x);int ((d))=1;int (a)=0,*e=&o;for(int (i)=0;i<4;i++){}");
}

#[test]
fn xread_s6_keyword_span_is_kept() {
    let src = "void f(int x){int (n)=x;}";
    let f = parse(Cpp, src);
    let start = src.find("int (n)").unwrap();
    for route in [AssignmentSpanRoute::Query, AssignmentSpanRoute::Manual] {
        let obs = f.observe_assignment_lvalue_spans(
            &f.tree.root_node(),
            &[1].into(),
            route,
            &CMacroCensus::of_file(&f),
        );
        assert_eq!(
            obs.iter()
                .filter(|r| r.span.start_byte == start
                    && r.span.end_byte == start + 3
                    && r.span.path.to_string() == "int")
                .count(),
            1
        );
    }
}

#[test]
fn xread_s6_uninitialized_names_get_nothing() {
    body("int (u);int (*v)[2];int (a),(b);int (c)=0,e;");
}

#[test]
fn xread_s6_expression_statements_gain_nothing() {
    for expr in [
        "int(g(x))",
        "int(x)+1",
        "int(o),y++",
        "int (a)+=2",
        "int (b)(x)=3",
        "(int(x))=3",
        "int(a,b)",
        "int(x=o)",
        "int (*p)[2]=0,y++",
        "int (*p)[2,3]=0",
    ] {
        body(&format!("{expr};"));
    }
}

#[test]
fn xread_s6_prototypes_gain_nothing() {
    for prefix in TYPEDEF_PREFIXES {
        check(Cpp, &format!("void f(){{{prefix} x; int (h)(x);}}"));
    }
    check(Cpp, "void f(int x){{long /*a*/ typedef y, x; int (h)(x);}}");
    check(Cpp, "void f(){int typedef (a), x; int (h)(x);}");
    check(
        Cpp,
        "#define HEAD typedef a\nvoid f(){int HEAD, x; int (h)(x);}",
    );
    check(
        Cpp,
        "#define SPEC typedef\nvoid f(){long SPEC x; int (h)(x);}",
    );
    check(
        Cpp,
        "#define static typedef\nvoid f(){static int x; int (h)(x);}",
    );
    check(Cpp, "void f(){__label__ x; int (h)(x);}");
    for prefix in ["typedef int T;", "struct T {};", "", "template<class T>"] {
        check(
            Cpp,
            &format!("{prefix} void f(){{int (g)(T); int (h)(); int (*j)(T); int (k)(int v=3);}}"),
        );
    }
}

#[test]
fn xread_s6_type_spelling_belt() {
    body("{struct o{}; int (h)(o);}");
    check(Cpp, "struct x {}; void f(int x){int (h)(x);}");
}

#[test]
fn xread_s6_typedef_led_forms_keep_baseline() {
    check(Cpp,"typedef int T; struct S{};void f(int o){T (x)=o; T y(o); T (*p)[2]=&a; T (&r)[2]=a; S (s)=3; S(c); T(a),b;}");
}

#[test]
fn xread_s6_keyword_gate() {
    for ty in ["size_t", "void", "long"] {
        body(&format!("{ty} (*p)[2]=0;"));
    }
    check(Cpp, "#define bool int\nvoid f(){bool (*p)[2]=0;}");
}

#[test]
fn xread_s6_unproved_direct_init_refuses_whole_statement() {
    for code in [
        "[&]{int (n)(x+1);}();",
        "for(int (n)(x);n;){}",
        "if(o){int (m)(x);}",
        "int (n)(x+1);",
        "int (n)(g(x));",
        "[&]{int (*p)[2]=0,(m)(hq);}();",
    ] {
        body(code);
    }
}

#[test]
fn xread_s6_array_objects_keep_baseline() {
    body("int (na[2])={x,o}; int (nb)[2]={x,o}; int (*ap[2])={&o,&x}; int (a)=1,d[2]={x,o};");
}

#[test]
fn xread_s6_hosts_outside_scope_keep_baseline() {
    check(
        Cpp,
        "int (*global)[2]=0; void f(){while(int (*w)[2]=0){} for(;int (*c)[2]=0;int (*u)[2]=0){} }",
    );
}

#[test]
fn xread_s6_evaluation_gate() {
    for expr in [
        "sizeof(({int (*p)[2]=0;1;}))",
        "noexcept([&]{int (*p)[2]=0;}())",
        "sizeof([&]{int (*p)[2]=0;})",
        "typeid([&]{int (*p)[2]=0;return 1;}())",
        "__builtin_constant_p(({int (*p)[2]=0;1;}))",
    ] {
        body(&format!("(void){expr};"));
    }
    body("using V=decltype([&]{int (*p)[2]=0;return 1;}());");
}

#[test]
fn xread_s6_macro_declarators_gain_nothing() {
    check(Cpp,"#define NAME p\n#define ID(x) x\nvoid f(){int (*NAME)[2]=0; int (*ID(z))[2]=0; int (a)=0, ID(7);}");
}

#[test]
fn xread_s6_damage_keeps_baseline() {
    body("int (*p)[2]=(x + );");
    check(Cpp, "void f(){int (*p)[2]=0}");
}

#[test]
fn xread_s6_line_selection() {
    assert_eq!(
        check_lines(Cpp, "void f(){\nint (*\n@p)[2]=0;\n}", Some(2)),
        0
    );
}

#[test]
fn xread_s6_other_languages_untouched() {
    check(C, include_str!("../../../tests/xread_tools/s6/builtin.c"));
}

#[test]
fn xread_s6_exact_call_records_unchanged() {
    for (stmt, assign) in [("int (*p)[2] = make(x)", true), ("int (n)(make(x))", false)] {
        let src = format!("void f(int x){{{stmt};}}");
        let f = parse(Cpp, &src);
        let mut stack = vec![f.tree.root_node()];
        while let Some(n) = stack.pop() {
            stack.extend(n.named_children(&mut n.walk()));
            if n.kind() == "call_expression" && f.node_text(&n) != "make(x)" {
                assert!(f
                    .assignment_for_exact_call(n.start_byte(), n.end_byte())
                    .is_none());
            }
        }
        let start = src.find("make(x)").unwrap();
        let record = f.assignment_for_exact_call(start, start + 7);
        if assign {
            let r = record.unwrap();
            assert_eq!(
                (r.start_byte, r.end_byte),
                (src.find(stmt).unwrap(), src.len() - 2)
            );
            assert_eq!((r.rhs_start_byte, r.rhs_end_byte), (start, start + 7));
            assert!(r.lvalues.is_empty());
        } else {
            assert!(record.is_none());
        }
    }
}
fn syntax<'a>(file: &'a ParsedFile, text: &str, kind: &str) -> Node<'a> {
    let start = file.source.find(text).unwrap();
    let leaf = file
        .tree
        .root_node()
        .descendant_for_byte_range(start, start + text.len())
        .unwrap();
    std::iter::successors(Some(leaf), |n| n.parent())
        .find(|n| n.kind() == kind)
        .unwrap()
}

fn field<'a>(n: Node<'a>, key: &str, kind: &str) -> Node<'a> {
    let child = n.child_by_field_name(key).unwrap();
    assert_eq!(child.kind(), kind);
    child
}
fn operands(n: Node<'_>) -> Vec<Node<'_>> {
    n.named_children(&mut n.walk())
        .filter(|n| n.kind() != "comment")
        .collect()
}

#[test]
fn xread_s6_grammar_shapes() {
    let src = "typedef int T; int (gx)=3; void test(int x){
        int (&r)[2]=a; int (*pb)[2](0); int (n)(x); int (f)(T);
        int (a)=1,b(x),(*c)[2]=0,e; for(int (i)(0);i<3;i++){}
        if(int (*p)[2]=0;p){} if(int (c)=o){} int (/*c*/ cm)=1;
        int (&&rr)=static_cast<int&&>(x); int (*p3)[]=0; int (*p2)[2][3]=0;
        long (*p)[2]=&a; unsigned (u)=1; const int (c)=2; int (n){x};
        int (*const cp)=&o; int (f)(int v=3); size_t (*z)[2]=0;
        int(g(x)); int(x)+1; int(o),y++; long typedef x;}";
    let p = parse(Cpp, src);
    assert!(!p.tree.root_node().has_error());
    let at = |s, k| syntax(&p, s, k);
    let decl = at("long typedef x;", "declaration");
    let ty = field(decl, "type", "sized_type_specifier");
    assert_eq!(ty.child(0).unwrap().kind(), "long");
    assert_eq!(
        p.node_text(&field(ty, "type", "type_identifier")),
        "typedef"
    );
    assert_eq!(p.node_text(&field(decl, "declarator", "identifier")), "x");
    let assign = at("int (&r)[2]=a", "assignment_expression");
    assert_eq!(assign.parent().unwrap().kind(), "expression_statement");
    let sub = field(assign, "left", "subscript_expression");
    let head = field(sub, "argument", "call_expression");
    assert_eq!(
        p.node_text(&field(head, "function", "primitive_type")),
        "int"
    );
    let args = operands(field(head, "arguments", "argument_list"));
    assert_eq!(args.len(), 1);
    assert_eq!(args[0].kind(), "pointer_expression");
    assert_eq!(p.node_text(&field(args[0], "argument", "identifier")), "r");
    assert_eq!(
        p.node_text(&args[0].child_by_field_name("operator").unwrap()),
        "&"
    );
    let direct = at("int (*pb)[2](0)", "call_expression");
    field(
        field(direct, "function", "subscript_expression"),
        "argument",
        "call_expression",
    );
    let var = at("int (n)(x)", "call_expression");
    assert_eq!(var.to_sexp(), at("int (f)(T)", "call_expression").to_sexp());
    let inner = field(var, "function", "call_expression");
    field(inner, "function", "primitive_type");
    for call in [var, inner] {
        let args = operands(field(call, "arguments", "argument_list"));
        assert_eq!(args.len(), 1);
        assert_eq!(args[0].kind(), "identifier");
    }
    let comma = at("int (a)=1,b(x),(*c)[2]=0,e", "comma_expression");
    let rest = field(comma, "right", "comma_expression");
    field(
        field(rest, "left", "call_expression"),
        "function",
        "identifier",
    );
    let third = field(
        field(rest, "right", "comma_expression"),
        "left",
        "assignment_expression",
    );
    field(
        field(third, "left", "subscript_expression"),
        "argument",
        "parenthesized_expression",
    );
    field(
        at("for(int", "for_statement"),
        "initializer",
        "call_expression",
    );
    let init = field(
        at("int (*p)[2]=0;p", "condition_clause"),
        "initializer",
        "init_statement",
    );
    assert_eq!(operands(init)[0].kind(), "expression_statement");
    field(
        at("int (c)=o", "condition_clause"),
        "value",
        "assignment_expression",
    );
    let args = at("/*c*/ cm", "argument_list");
    assert_eq!(
        args.named_children(&mut args.walk()).next().unwrap().kind(),
        "comment"
    );
    assert_eq!(operands(args).len(), 1);
    assert_eq!(operands(args)[0].kind(), "identifier");
    let rr = at("&&rr", "pointer_expression");
    for n in [rr, field(rr, "argument", "pointer_expression")] {
        assert_eq!(
            p.node_text(&n.child_by_field_name("operator").unwrap()),
            "&"
        );
    }
    assert!(operands(field(
        at("int (*p3)[]", "subscript_expression"),
        "indices",
        "subscript_argument_list"
    ))
    .is_empty());
    field(
        at("int (*p2)[2][3]", "subscript_expression"),
        "argument",
        "subscript_expression",
    );
    for d in [
        "long (*p)[2]=&a;",
        "unsigned (u)=1;",
        "const int (c)=2;",
        "int (n){x};",
        "int (*const cp)=&o;",
        "int (f)(int v=3);",
    ] {
        assert_eq!(p.node_text(&at(d, "declaration")), d);
    }
    assert_eq!(
        p.node_text(&field(
            at("size_t (*z)", "call_expression"),
            "function",
            "primitive_type"
        )),
        "size_t"
    );
    assert_eq!(
        operands(field(
            at("int(g(x))", "call_expression"),
            "arguments",
            "argument_list"
        ))[0]
            .kind(),
        "call_expression"
    );
    field(
        at("int(x)+1", "binary_expression"),
        "left",
        "call_expression",
    );
    field(
        at("int(o),y++", "comma_expression"),
        "right",
        "update_expression",
    );
    let c = parse(C, "void f(){int (&r)[2]=a;}");
    // C has no reference declarators. The common C/C++ pointer spelling
    // isolates the C grammar's declaration route.
    let ptr = parse(C, "void f(){int (*p)[2]=a;}");
    field(
        syntax(&ptr, "int (*p)[2]=a;", "declaration"),
        "declarator",
        "init_declarator",
    );
    field(
        syntax(&c, "int (&r)[2]=a;", "declaration"),
        "declarator",
        "init_declarator",
    );
    assert_eq!(
        at("int (gx)=3;", "expression_statement")
            .parent()
            .unwrap()
            .kind(),
        "translation_unit"
    );
}
