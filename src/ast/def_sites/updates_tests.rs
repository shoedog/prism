//! S5 tests deliberately use only interfaces present on the S5 base.
use super::super::*;
use crate::cpg::{FlowConfidence, FlowDoubt};
use crate::data_flow::DataFlowGraph;
use std::collections::BTreeMap;
use Language::{Cpp, Java, C};

fn filename(lang: Language) -> &'static str {
    match lang {
        C => "x.c",
        Cpp => "x.cpp",
        Java => "T.java",
        _ => unreachable!(),
    }
}

fn parse(lang: Language, src: &str) -> ParsedFile {
    ParsedFile::parse(filename(lang), src, lang).unwrap()
}

// '@' marks each expected new identifier. Compare all old observations,
// including wide proxies, duplicate ordinals and previously removed records.
fn check_lines(lang: Language, marked: &str, selected: Option<usize>) -> usize {
    let mut pieces = marked.split('@');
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
    let file = parse(lang, &src);
    let census = CMacroCensus::of_file(&file);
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
                file: &file,
                owner,
                lines: &lines,
                route,
                census: &census,
            };
            let (_, before) = match lang {
                C => evaluation::finish(&req, declarations::collect(&req, true), true),
                Cpp => evaluation::finish(&req, cpp::collect(&req, true), true),
                Java => java::collect(&req, true),
                _ => unreachable!(),
            };
            let observed = file.observe_assignment_lvalue_spans(&owner, &lines, route, &census);
            let actual: Vec<_> = observed
                .iter()
                .filter(|r| r.rule_id == "plain-update")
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
                .filter(|r| r.rule_id != "plain-update")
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

#[test]
fn xread_s5_later_declarators_define() {
    check(C, "int f(int o,int *p){int a=0,b=@o++,c=*@p++,d=--@o;}");
    check(Cpp, "int f(int o){int a=0,b=@o++;}");
    check(Java, "class T{void f(int o){int a=0,b=@o--,c=++@o;}}");
}

#[test]
fn xread_s5_for_init_and_condition_define() {
    for lang in [C, Cpp] {
        check(lang, "int f(int o){for(int i=0,j=@o++; i<j; ++i){} }");
    }
    check(Cpp, "int f(int o){if(int v=@o++){} }");
    check(
        Java,
        "class T{void f(int o){for(int i=0,j=@o++; i<j; ++i){} }}",
    );
}

#[test]
fn xread_s5_masked_first_declarators_define() {
    check(C,"int f(int i,int o,int *arr,struct T *p,struct T s){int a=arr[@i++];int b=p->x+@o++;int c=s.x+@o--;}");
    check(Cpp, "int f(int i,int *a){int v=a[@i++];}");
    check(
        Java,
        "class T{void f(int i,int[] a,String s){int v=a[@i++];char c=s.charAt(@i++);}}",
    );
}

#[test]
fn xread_s5_initializer_bodies_define() {
    check(C, "int f(int o){int a=0,b=({@o++;o;});}");
    check(
        Cpp,
        "int f(int o){int a=0,b=[&](){return @o++;}(); F x=[](){},y=[&](){@o++;};}",
    );
    check(
        Java,
        "class T{void f(){F a=()->0,b=()->{int k=1;return @k++;}; F c=()->{int i=0;@i++;};}}",
    );
}

#[test]
fn xread_s5_inner_carrier_inside_method_defines() {
    for (lang,src) in [
        (Cpp,"int f(){int a=0,b=[](){struct L{int m(int n){int x=0,y=@n--;return y;}};return 1;}();}"),
        (Java,"class T{void f(){Object a=null,b=new Object(){int m(int n){int x=0,y=@n--;return y;}};}}"),
    ] { assert_eq!(check_lines(lang,src,None),3); }
}

#[test]
fn xread_s5_bare_member_defines() {
    check(Cpp, "struct T{int m;void f(){int a=0,b=@m++;}};");
    check(Java, "class T{int field;void f(){int a=0,b=@field++;}}");
}

#[test]
fn xread_s5_evaluated_bounds_define() {
    check(C, "int f(int o){int a[@o++];int n=sizeof(int[@o++]);}");
    let original = include_str!("../../../tests/xread_tools/s4b/operands.c");
    assert_eq!(&original.as_bytes()[524..527], b"n++");
    let mut marked = original.to_owned();
    marked.insert(524, '@');
    check_lines(C, &marked, Some(16));
    check(C, "int f(int o){__typeof__(int[@o++]) v;}");
    check(C, "void f(int o){int a=0,b=sizeof(int (*)[o++]);}");
    check(C, "void f(int o){int a=0,b=sizeof(int *[@o++]);}");
    check(C, "void f(int o){__typeof__(int (*)[@o++]) p;}");
    check(C, "void f(int o){__typeof__(int (*)[@o++]) p = 0;}");
    check(C, "void f(int o){__typeof__(int (*)[@o++]) p = 0, q = 0;}");
    check(
        Cpp,
        "int f(int o){int v[@o++]; int *q=nullptr,*p=new int[@o++]; const int a=0,b=@o++;}",
    );
}

#[test]
fn xread_s5_no_gain_outside_declarations() {
    for lang in [C, Cpp] {
        check(
            lang,
            "void f(int o,int i,int *a){o++;use(a[i++]);o=a[i--];for(;o;i++){} }",
        );
    }
    check(Cpp, "int f(int o){use([&](){return o++;});}");
    check(
        Java,
        "class T{void f(int o,int i,int[] a){o++;g(a[i++]);o=a[i--];for(;i<5;i++){}g(()->o++);}}",
    );
}

#[test]
fn xread_s5_path_updates_keep_today() {
    for lang in [C, Cpp] {
        check(
            lang,
            "void f(int *a,int i){++a[i];int b=++a[i];int c=0,d=++a[i];}",
        );
    }
    check(
        Cpp,
        "struct T{int m;void f(){this->m++; int a=this->m++;int b=0,c=this->m++;}};",
    );
    check(
        Java,
        "class T{int v;void f(){this.v++;int a=this.v++;int b=0,c=this.v++;}}",
    );
}

#[test]
fn xread_s5_later_uninitialized_sibling_gets_nothing() {
    for (lang, src) in [
        (C, "void f(int o){int k=0,m=o++,z;}"),
        (Cpp, "void f(int o){int k=0,m=o++,z;}"),
        (Java, "class T{void f(int o){int k=0,m=o++,z;}}"),
    ] {
        let p = parse(lang, src);
        let z = src.find(",z;").unwrap() + 1;
        for route in [AssignmentSpanRoute::Query, AssignmentSpanRoute::Manual] {
            let obs = p.observe_assignment_lvalue_spans(
                &p.tree.root_node(),
                &[1].into_iter().collect(),
                route,
                &CMacroCensus::of_file(&p),
            );
            assert!(!obs
                .iter()
                .any(|r| r.span.start_byte <= z && z < r.span.end_byte && r.span.path.base == "z"));
        }
    }
}

#[test]
fn xread_s5_carrier_stops_at_method_boundary() {
    check(
        Cpp,
        "int f(){int a=0,b=[](){struct L{int m(int n){return n++;}};return 1;}();}",
    );
    check(
        Java,
        "class T{void f(){Object a=null,b=new Object(){int m(int v){v++;return v;}};}}",
    );
}

#[test]
fn xread_s5_evaluation_gate() {
    check(C,"int f(int o,int n,int (*vp)[n]){int a=0,b=sizeof(o++),c=sizeof(*vp++),d=_Generic(o++,int:1,default:0);int e=sizeof(o++);int g=sizeof(*vp++);}");
    check(Cpp,"struct P{virtual ~P();};void f(int o,P *pb){int a=0,b=sizeof(o++),c=noexcept(o++);auto *p=&typeid(o++),*q=&typeid(*pb++);auto *t=&typeid(*pb++);int d=sizeof([](){int v=0,w=o++;});}");
    check(C,"int f(int o){int a=0,b=sizeof(int (*)[o++]),c=_Alignof(int[o++]),d=sizeof(sizeof(int[o++]));}");
    check(
        C,
        "int f(int k,int o){int a=0,b=_Generic(k,int:1,default:o++);}",
    );
    check(C, "int f(int o){int a=0,b=_Generic(1,int:@o++,default:1);}");
    check(C, "int f(int o){int a=0,b=_Generic(1,int:1,default:o++);}");
    check(Cpp, "void h(int o){int b=f<(o++>0)>();}");
    let later = "void h(int o){int a=0,b=f<(o++>0)>();}";
    let parsed = parse(Cpp, later);
    assert!(!at(&parsed, "o++", "template_argument_list").has_error());
    check(Cpp, later);
}

#[test]
fn xread_s5_macro_invocations_gain_nothing() {
    check(C,"#define NEXT(p) (*(p)++)\n#define ID(x) (x)\nint f(int *p,int o){int a=0,b=NEXT(p),c=ID(o++);int d=0,e=ID(sizeof(int[o++]));}");
}

#[test]
fn xread_s5_unknown_callee_argument_defines() {
    check(C, "int g(int);int f(int o){int a=0,b=g(@o++);}");
    for header in ["", "#include <stddef.h>\n"] {
        for lang in [C, Cpp] {
            for expr in [
                "__builtin_expect(@p++,0)",
                "__builtin_expect(0,@p++)",
                "__builtin_expect_with_probability(@p++,0,0.5)",
                "__builtin_expect_with_probability(0,@p++,0.5)",
                "__builtin_expect_with_probability(0,0,@p++)",
                "((__extension__ g))(@p++)",
                "_g(@p++)",
                "(__extension__ __builtin_expect)(@p++,0)",
            ] {
                check(lang, &format!("{header}int f(long p){{int a=0,b={expr};}}"));
            }
            let selected = if header.is_empty() { "@p++" } else { "p++" };
            for expr in [
                format!("__builtin_choose_expr(1,{selected},0)"),
                format!("__builtin_choose_expr(1,{selected},p++)"),
                format!("__builtin_choose_expr(0,p++,{selected})"),
                "__builtin_choose_expr(p++,p++,p++)".into(),
                "(__extension__ __builtin_choose_expr)(1,p++,0)".into(),
            ] {
                check(lang, &format!("{header}int f(int p){{int a=0,b={expr};}}"));
            }
        }
        for expr in [
            "ns::g(@p++)",
            "(::__builtin_expect)(@p++,0)",
            "(::__builtin_choose_expr)(1,p++,0)",
        ] {
            check(Cpp, &format!("{header}int f(int p){{int a=0,b={expr};}}"));
        }
        check(
            Cpp,
            &format!("{header}int f(int p){{int a=0,b=__reserved([&](){{return p++;}});}}"),
        );
        check(
            Cpp,
            &format!("{header}int f(int p){{int a=0,b=__reserved([&](){{return p++;}}());}}"),
        );
    }
}

#[test]
fn xread_s5_deferred_lambda_arguments() {
    for header in ["", "#include <stddef.h>\n"] {
        let selected = if header.is_empty() { "@p++" } else { "p++" };
        for expr in [
            "__builtin_object_size([&](){return p++;},0)",
            "__builtin_dynamic_object_size([&](){return p++;},0)",
            "(::__builtin_object_size)([&](){return p++;},0)",
            "__builtin_classify_type([&](){return p++;})",
            "__builtin_object_size(([&]{int q=0,r=p++;return r;}),0)",
            "__my_func([&]{return p++;},0)",
            "g([&]{return @p++;})",
            "__builtin_expect([&]{return @p++;}(),0)",
            "__builtin_expect([&]{return @p++;},0)",
            "__builtin_expect_with_probability([&]{for(;p<5;@p++){}return p;},0,0.5)",
            // The plain choose call is already a deferred host. On the global
            // spelling, decision 34 needs S4's proof for the particular arm.
            "__builtin_choose_expr(1,[&]{return p++;},0)",
            &format!("::__builtin_choose_expr(1,[&]{{return {selected};}},[&]{{return p++;}})"),
        ] {
            check(
                Cpp,
                &format!("{header}long f(long p){{int a=0,\n b={expr};\n return p;}}"),
            );
        }
    }
}

#[test]
fn xread_s5_reserved_call_arguments() {
    for header in ["", "#include <stddef.h>\n"] {
        for lang in [C, Cpp] {
            for expr in [
                "(__extension__ __builtin_object_size)(p++,0)",
                "((__extension__ (__builtin_dynamic_object_size)))(p++,0)",
                "(__extension__ __builtin_classify_type)(p++)",
                "(__extension__ __builtin_constant_p)(p++)",
                "((__extension__ __builtin_assume)(p++ != 0),0)",
                "__atomic_always_lock_free(4,p++)",
                "__builtin_os_log_format_buffer_size(\"%p\",p++)",
                "__builtin_has_attribute(*p++,aligned)",
                "(__assume(p++ != 0),0)",
                "__reserved(g(__builtin_expect(*p++,0)))",
            ] {
                check(
                    lang,
                    &format!("{header}int f(char *p){{int a=0,b={expr};}}"),
                );
            }
            check(lang, &format!("{header}typedef int vec __attribute__((vector_size(16)));\nint f(vec *p){{int a=0,b=__builtin_vectorelements(*(p++));}}"));
        }
        check(Cpp, &format!("{header}int f(char *p){{int a=0,b=((__extension__ ::__builtin_object_size))(p++,0);}}"));
    }
}

#[test]
fn xread_s5_reserved_calls_in_initialized_typeof() {
    for header in ["", "#include <stddef.h>\n"] {
        for lang in [C, Cpp] {
            for expr in [
                "((__extension__ __builtin_constant_p)(p++))",
                "__atomic_always_lock_free(4,p++)",
                "__builtin_os_log_format_buffer_size(\"%p\",p++)",
                "__builtin_vectorelements(*(p++))",
            ] {
                let (ty, decl) = if expr.contains("vectorelements") {
                    ("vec", "typedef int vec __attribute__((vector_size(16)));\n")
                } else {
                    ("char", "")
                };
                check(lang, &format!("{header}{decl}int f({ty} *p,int n) {{\n {ty} *start=p;\n __typeof__(int (*)[1 + {expr}]) q=0;\n return p-start;\n}}"));
            }
        }
    }
}

#[test]
fn xread_s5_cast_macro_gain_refusal() {
    for header in ["", "#include <stddef.h>\n"] {
        check(Cpp, &format!("{header}#define OBJSZ __builtin_object_size\nint f(char *p){{int a=0,b=(::OBJSZ)(p++,0);return b+*p;}}"));
        check(
            Cpp,
            &format!(
                "{header}#define DROP g\nint f(int p){{int a=0,b=(::DROP)([&](){{return p++;}});}}"
            ),
        );
        for lang in [C, Cpp] {
            check(lang, &format!("{header}#define __builtin_expect __builtin_object_size\nint f(char *p){{int a=0,b=(__extension__ __builtin_expect)(p++,0);}}"));
        }
    }
}

#[test]
fn xread_s5_decision34_known_limits() {
    for header in ["", "#include <stddef.h>\n"] {
        // known-limit (decision 34): forming the variably modified type can increment n.
        for lang in [C, Cpp] {
            check(lang, &format!("{header}int f(char *p,int n){{int a=0,b=__builtin_dynamic_object_size((char (*)[n++])p,0);return n;}}"));
        }
        // known-limit (decision 34): unqualified lookup can call a namespace or class function.
        for decl in ["namespace N", "struct N"] {
            check(Cpp, &format!("{header}{decl} {{int __builtin_object_size(char *,int);int f(char *p){{char *start=p; int a=0,b=__builtin_object_size(p++,0);return p-start;}}}};"));
        }
    }
}

#[test]
fn xread_s5_builtin_gain_refusals() {
    for header in ["", "#include <stddef.h>\n"] {
        for lang in [C, Cpp] {
            for expr in [
                "__builtin_object_size(p++,0)",
                "__builtin_dynamic_object_size(p++,0)",
                "__builtin_classify_type(p++)",
                "(__builtin_assume(p++ != 0),1)",
                "__builtin_constant_p(p++)",
                "(__builtin_object_size)(p++,0)",
            ] {
                check(
                    lang,
                    &format!("{header}int f(char *p){{int a=0,b={expr};return b;}}"),
                );
            }
            check(
                lang,
                &format!("{header}int g(char *);int f(char *p){{int a=0,b=g(@p++);}}"),
            );
        }
        for expr in [
            "(::__builtin_object_size)(p++,0)",
            "((::__builtin_object_size))(p++,0)",
            "ns::__builtin_object_size(@p++,0)",
            "(::ns::__builtin_object_size)(@p++,0)",
            "(const ::__builtin_object_size *)(@p++,0)",
        ] {
            check(Cpp, &format!("{header}int f(char *p){{int a=0,b={expr};}}"));
        }
        check(Cpp, &format!("{header}int f(char *p){{int a=0,b=__builtin_object_size([&](){{return p++;}}(),0);}}"));
        check(C, &format!("{header}int f(char *p){{int a=0,b=__builtin_types_compatible_p(__typeof__(p++), char *);}}"));
    }
}

#[test]
fn xread_s5_parenthesized_java_alias() {
    for expr in ["(u)++", "((u))++", "++(u)", "arr[(u)++]"] {
        let src = format!("class T{{int f(int o,int[] arr){{\nint u = o;\nint a = 0, b = {expr};\nreturn o;\n}}}}");
        let byte = src.find(expr).unwrap() + expr.find('u').unwrap();
        let graph = DataFlowGraph::build(&BTreeMap::from([(
            filename(Java).into(),
            parse(Java, &src),
        )]));
        let defs: Vec<_> = graph
            .defs()
            .flat_map(|(_, locs)| locs.iter())
            .filter(|d| d.start_byte == byte && d.end_byte == byte + 1)
            .map(|d| d.var_name())
            .collect();
        assert!(
            !defs.contains(&"u") && !defs.contains(&"o"),
            "{expr}: {defs:?}"
        );
        check(Java, &src);
    }
    for lang in [C, Cpp] {
        check(lang, "int f(int u){int a=0,b=((@u))++;}");
    }
}

#[test]
fn xread_s5_already_represented_is_not_duplicated() {
    for lang in [C, Cpp] {
        check(
            lang,
            "int f(int o,int *p){int n=o++;int c=*p++;int d=g(o++);}",
        );
    }
    check(Cpp, "void f(int o){auto l=[&](){o++;};}");
    check(Java, "class T{int f(int o){int n=o++;return n;}}");
}

#[test]
fn xread_s5_routes_and_owners_agree() {
    let src = "class T{void f(){new T(){void g(int o){int a=0,b=@o++;}};}}";
    assert_eq!(check_lines(Java, src, None), 3);
}

#[test]
fn xread_s5_line_selection() {
    let src = "void f(int o){\nint a=0,b=\n@o++;\n}";
    assert_eq!(check_lines(C, src, Some(2)), 0);
}

#[test]
fn xread_s5_damage_and_spelling_keep_baseline() {
    check(Java, "class T{void f(int o){int a=,b=o++;}}");
    check(
        Java,
        r"class T{void f(int o){ /* \u002a\u002f */ int a=0,b=o++;}}",
    );
    check(C, "void f(int o){int a=0,b=(o++ + );}");
}

#[test]
fn xread_s5_phase_hazard_keeps_baseline() {
    for lang in [C, Cpp] {
        check(lang, "int f(int o){\n// continued \\\n;\nint a=0,b=o++;\n}");
    }
}

#[test]
fn xread_s5_structured_binding_and_prototype_gain_nothing() {
    check(
        Cpp,
        "void f(int o){auto [a,b]=h.get(o++);int g(int v=o++);struct L{int n=o++;};}",
    );
    check(Cpp, "void f(int o){F a=[](){}, b=[x=o++](){};}");
}

#[test]
fn xread_s5_gain_kills_stale_edge() {
    for (lang, src, earlier, gain, use_line) in [
        (C, "int f(int o){\nint a=0,b=o++;\nreturn o;\n}", 1, 2, 3),
        (
            Java,
            "class T{int f(){\nint o=1;\nint a=0,b=o++;\nreturn o;\n}}",
            2,
            3,
            4,
        ),
    ] {
        let p = parse(lang, src);
        let graph = DataFlowGraph::build(&BTreeMap::from([(filename(lang).into(), p)]));
        let labels = graph
            .labels()
            .filter(|(e, _)| {
                e.from.var_name() == "o" && e.to.var_name() == "o" && e.to.line == use_line
            })
            .map(|(e, label)| (e.from.line, label))
            .collect::<Vec<_>>();
        assert!(
            labels.contains(&(
                earlier,
                FlowConfidence::NameOnly(FlowDoubt::Killed {
                    kill_line: u32::try_from(gain).unwrap()
                })
            )),
            "{labels:?}"
        );
        assert!(
            labels.contains(&(gain, FlowConfidence::Exact)),
            "{labels:?}"
        );
    }
}

#[test]
fn xread_s5_alias_witnesses() {
    let mut failures = Vec::new();
    let c = include_str!("../../../tests/xread_tools/s5/alias.c");
    let cpp = include_str!("../../../tests/xread_tools/s5/alias.cpp");
    let java = include_str!("../../../tests/xread_tools/s5/Alias.java");
    let masked = "class T{int f(int o,int[] a){\nint u=o;\nint n=a[u++];\nreturn n+o;\n}}";
    for (lang, src, byte, name, target, twin) in [
        (Java, java, 86, "u", "o", false),
        (Java, java, 308, "u", "o", false),
        (Java, java, 519, "i", "off", false),
        (C, c, 71, "u", "o", false),
        (C, c, 227, "u", "o", true),
        (C, c, 419, "u", "o", false),
        (Cpp, cpp, 83, "u", "o", false),
        (Cpp, cpp, 275, "u", "o", true),
        (Java, masked, masked.find("u++").unwrap(), "u", "o", false),
    ] {
        assert_eq!(&src[byte..byte + name.len()], name);
        let file = parse(lang, src);
        let graph = DataFlowGraph::build(&BTreeMap::from([(filename(lang).into(), file)]));
        let line = 1 + src[..byte].bytes().filter(|&b| b == b'\n').count();
        let defs: Vec<_> = graph
            .defs()
            .flat_map(|(_, locs)| locs.iter())
            .filter(|d| d.line == line)
            .collect();
        let binding = defs.iter().any(|d| {
            d.var_name() == name && d.start_byte == byte && d.end_byte == byte + name.len()
        });
        let has_twin = defs.iter().any(|d| d.var_name() == target);
        println!("alias {lang:?}@{byte} {name}->{target} binding={binding} twin={has_twin}");
        if !binding || has_twin != twin {
            failures.push((lang, byte, binding, has_twin));
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}

fn at<'a>(file: &'a ParsedFile, text: &str, kind: &str) -> Node<'a> {
    let start = file.source.find(text).unwrap();
    let leaf = file
        .tree
        .root_node()
        .descendant_for_byte_range(start, start + text.len())
        .unwrap();
    std::iter::successors(Some(leaf), |n| n.parent())
        .find(|n| n.kind() == kind)
        .unwrap_or_else(|| {
            panic!(
                "missing {kind} at {text} in {}",
                file.tree.root_node().to_sexp()
            )
        })
}

fn children(n: Node<'_>) -> Vec<Node<'_>> {
    n.named_children(&mut n.walk())
        .filter(|n| !n.is_extra())
        .collect()
}

#[test]
fn xread_s5_grammar_update_shapes() {
    for (name, source) in [
        (
            "Updates.java",
            include_str!("../../../tests/xread_tools/s5/Updates.java"),
        ),
        (
            "Alias.java",
            include_str!("../../../tests/xread_tools/s5/Alias.java"),
        ),
        (
            "Paren.java",
            include_str!("../../../tests/xread_tools/s5/Paren.java"),
        ),
    ] {
        let file = ParsedFile::parse(name, source, Java).unwrap();
        assert_eq!(
            file.parse_error_count,
            0,
            "{name}: {}",
            file.tree.root_node().to_sexp()
        );
    }
    for lang in [C, Cpp, Java] {
        let body = "o++; --o; ++ /*c*/ o; o /*d*/ ++; (o)++;";
        let src = if lang == Java {
            format!("class T{{void f(int o){{{body}}}}}")
        } else {
            format!("void f(int o){{{body}}}")
        };
        let p = parse(lang, &src);
        for (text, prefix) in [
            ("o++", false),
            ("--o", true),
            ("++ /*c*/ o", true),
            ("o /*d*/ ++", false),
        ] {
            let u = at(&p, text, "update_expression");
            let child = children(u);
            assert_eq!(child.len(), 1);
            let ident = child[0];
            assert_eq!(ident.kind(), "identifier");
            if lang == Java {
                assert!(
                    u.child_by_field_name("argument").is_none()
                        && u.child_by_field_name("operand").is_none()
                );
                if text == "++ /*c*/ o" {
                    assert!(u.named_children(&mut u.walk()).next().unwrap().is_extra());
                }
            } else {
                assert_eq!(u.child_by_field_name("argument"), Some(ident));
                let op = u.child_by_field_name("operator").unwrap();
                assert_eq!(p.node_text(&op), if text == "--o" { "--" } else { "++" });
                assert_eq!(op.start_byte() < ident.start_byte(), prefix);
            }
        }
        let paren = at(&p, "(o)++", "update_expression");
        println!("G-6 {lang:?} {}", paren.to_sexp());
        assert!(!paren.has_error());
        let nested = children(paren);
        assert_eq!(nested.len(), 1);
        assert_eq!(nested[0].kind(), "parenthesized_expression");
        assert_eq!(children(nested[0])[0].kind(), "identifier");
    }
    let c=parse(C,"int f(int o,int *p){int a=0,b=o++;int c=*p++;int d=({o--;o;});int w[++o];int n=sizeof(int[o--]);}");
    let u = at(&c, "p++", "update_expression");
    assert_eq!(u.parent().unwrap().kind(), "pointer_expression");
    assert_eq!(u.parent().unwrap().child_by_field_name("argument"), Some(u));
    assert_eq!(
        c.node_text(&u.child_by_field_name("argument").unwrap()),
        "p"
    );
    let later = at(&c, "b=o++", "init_declarator");
    assert_eq!(
        later
            .parent()
            .unwrap()
            .children_by_field_name("declarator", &mut later.walk())
            .nth(1),
        Some(later)
    );
    assert_eq!(
        later.child_by_field_name("value").unwrap().kind(),
        "update_expression"
    );
    let block = at(&c, "({o--;o;})", "parenthesized_expression");
    assert_eq!(children(block)[0].kind(), "compound_statement");
    for (text, kind) in [
        ("w[++o]", "array_declarator"),
        ("[o--]", "abstract_array_declarator"),
    ] {
        assert_eq!(
            at(&c, text, kind)
                .child_by_field_name("size")
                .unwrap()
                .kind(),
            "update_expression"
        );
    }
    let cpp=parse(Cpp,"void f(int o){if(int v=o++){}auto l=[&](){o--;};auto g=[x=++o](){};struct L{int m(int n){n++;return n;}};}");
    let decl = at(&cpp, "int v=o++", "declaration");
    assert_eq!(decl.parent().unwrap().kind(), "condition_clause");
    assert_eq!(
        decl.parent().unwrap().child_by_field_name("value"),
        Some(decl)
    );
    assert_eq!(
        decl.child_by_field_name("value").unwrap().kind(),
        "update_expression"
    );
    assert_eq!(
        at(&cpp, "[&]", "lambda_expression")
            .child_by_field_name("body")
            .unwrap()
            .kind(),
        "compound_statement"
    );
    assert_eq!(
        at(&cpp, "x=++o", "lambda_capture_initializer")
            .child_by_field_name("right")
            .unwrap()
            .kind(),
        "update_expression"
    );
    assert_eq!(
        at(&cpp, "n++", "function_definition")
            .parent()
            .unwrap()
            .kind(),
        "field_declaration_list"
    );
    let java=parse(Java,"class T{void f(int o){Object t=new Object(){int m(int v){v++;return v;}};int[] a=new int[o++],b=new int[]{o--};}}");
    let class_body = at(&java, "v++", "method_declaration").parent().unwrap();
    assert_eq!(class_body.kind(), "class_body");
    assert_eq!(
        class_body.parent().unwrap().kind(),
        "object_creation_expression"
    );
    for (text, kind) in [("o++", "dimensions_expr"), ("o--", "array_initializer")] {
        assert_eq!(
            children(at(&java, text, kind))[0].kind(),
            "update_expression"
        );
    }
}
