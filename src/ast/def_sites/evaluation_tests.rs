//! Span-local probes for conservative decisions. These use the production tree and census.
use super::*;
use crate::access_path::AccessPath;

fn at(language: Language, source: &str, marker: &str) -> Option<&'static str> {
    let file = ParsedFile::parse("probe", source, language).unwrap();
    let census = CMacroCensus::of_file(&file);
    let start_byte = source.find(marker).unwrap();
    let target = PathSpan {
        path: AccessPath::simple("o"),
        line: source[..start_byte].lines().count().max(1),
        start_byte,
        end_byte: start_byte + 1,
    };
    rule(
        &Request {
            file: &file,
            owner: file.tree.root_node(),
            lines: &BTreeSet::from([target.line]),
            route: AssignmentSpanRoute::Query,
            census: &census,
        },
        &target,
        &mut BTreeMap::new(),
    )
}

#[test]
fn xread_s6w_lookup_isolation() {
    let fixed = Some("fixed-evaluation");
    // The pointer is local to the lambda. Only the tag would need to cross.
    for (body, marker) in [
        ("return sizeof(x++);", "x++"),
        ("struct S *p; return sizeof(*p++);", "p++"),
    ] {
        let prefix = "struct S{int v;}; int f(int x)";
        let outside = format!("{prefix}{{ {body} }}");
        let inside = format!("{prefix}{{ return [&]{{ {body} }}(); }}");
        assert_eq!(at(Language::Cpp, &outside, marker), fixed, "{outside}");
        assert_eq!(at(Language::Cpp, &inside, marker), None, "{inside}");
    }
    // Only the C grammar emits macro_type_specifier. Exercise suppress's
    // type_identifier lookup with and without an intervening if.
    for (body, expected) in [
        ("__typeof__(x) y;", fixed),
        ("if (1) { __typeof__(x) y; }", None),
    ] {
        let src = format!("void f(int x){{ {body} }}");
        let p = ParsedFile::parse("probe.c", &src, Language::C).unwrap();
        let pos = src.find("x) y").unwrap();
        let t = p
            .tree
            .root_node()
            .descendant_for_byte_range(pos, pos + 1)
            .unwrap();
        assert_eq!(t.kind(), "type_identifier");
        assert_eq!(
            t.parent().unwrap().parent().unwrap().kind(),
            "macro_type_specifier"
        );
        assert_eq!(at(Language::C, &src, "x) y"), expected, "{src}");
    }
    // Ask both lookups about the very same x. Only the S6 proof can cross
    // an empty header, and neither can cross the variadic one.
    for (params, crosses) in [("()", true), ("(...)", false)] {
        let src = format!("int f(int x){{return [&]{params}{{return sizeof(x++);}}();}}");
        assert_eq!(at(Language::Cpp, &src, "x++"), None);
        let file = ParsedFile::parse("probe.cpp", &src, Language::Cpp).unwrap();
        let pos = src.find("x++").unwrap();
        let owner = file.tree.root_node();
        let x = owner.descendant_for_byte_range(pos, pos + 1).unwrap();
        let request = Request {
            file: &file,
            owner,
            lines: &BTreeSet::from([1]),
            route: AssignmentSpanRoute::Query,
            census: &CMacroCensus::of_file(&file),
        };
        assert_eq!(
            visible_value(&request, x, "x").into_iter().next().is_some(),
            crosses,
            "{src}"
        );
    }
}

#[test]
fn xread_s4a_context_unproved_choose_and_ordinary_calls_keep_writes() {
    for condition in ["0U", "01", "32768", "(1 + 1)", "a", "(2 < a)"] {
        let source =
            format!("int f(int o,int a){{return __builtin_choose_expr({condition},o=1,o=2);}}");
        for marker in ["o=1", "o=2"] {
            assert_eq!(
                at(Language::C, &source, marker),
                None,
                "{condition} {marker}"
            );
        }
    }
    for (language, source) in [
        (Language::C, "int f(int o){return noexcept(o=1);}"),
        (
            Language::Cpp,
            "int f(int o){return ns::__builtin_constant_p(o=1);}",
        ),
        (
            Language::Cpp,
            "int f(int o){[[vendor::assume(o=1)]];return o;}",
        ),
        (
            Language::C,
            "#define __builtin_constant_p(x) (x)\nint f(int o){return __builtin_constant_p(o=1);}",
        ),
        (
            Language::C,
            "#define PICK(x) (x)\nint f(int o){return PICK(__builtin_constant_p(o=1));}",
        ),
        (
            Language::C,
            "typedef int T; int f(int o){return _Generic(0,T:0,default:(o=1));}",
        ),
        (Language::C, "int f(int o){return _Alignof(o=1 + );}"),
    ] {
        assert_eq!(at(language, source, "o=1"), None, "{source}");
    }
}

#[test]
fn xread_s4a_context_comments_selection_and_nested_method() {
    for (comparison, truth) in [
        ("2==2", true),
        ("2!=2", false),
        ("2<3", true),
        ("2<=1", false),
        ("3>2", true),
        ("2>=3", false),
        ("/*leading*/ (/*inside*/ 0)", false),
    ] {
        let source = format!("int f(int o){{return __builtin_choose_expr({comparison},o=1,o=2);}}");
        assert_eq!(
            at(Language::C, &source, if truth { "o=2" } else { "o=1" }),
            Some("never-evaluated")
        );
        assert_eq!(
            at(Language::C, &source, if truth { "o=1" } else { "o=2" }),
            None
        );
    }
    let generic = "int f(int o){return _Generic(/*lead*/ 0, /*label*/ int:(o=1), default:(o=2));}";
    assert_eq!(at(Language::C, generic, "o=1"), None);
    assert_eq!(at(Language::C, generic, "o=2"), Some("never-evaluated"));
    let source = include_str!("../../../tests/xread_tools/s4a/contexts.cpp");
    for (marker, expected) in [
        ("k = 48", true),
        ("v = 49", false),
        ("v = 50", true),
        ("k = 52", false),
    ] {
        assert_eq!(
            at(Language::Cpp, source, marker),
            expected.then_some("never-evaluated")
        );
    }
}

#[test]
fn xread_s4a_context_whole_operand_boundaries() {
    let typed = "int f(int o){return sizeof(decltype(o++));}";
    assert_eq!(at(Language::Cpp, typed, "o++"), Some("never-evaluated"));
    // The outer subscript keeps its geometry. Its independently captured index store is dead.
    let source =
        "int f(int o,int *p){p[0 ? (o=1) : 0]=2; return __builtin_constant_p(p[0 ? (o=3) : 0]=2);}";
    assert_eq!(at(Language::C, source, "o=1"), Some("never-evaluated"));
    assert_eq!(at(Language::C, source, "o=3"), Some("never-evaluated"));
}

#[test]
fn xread_s4a_context_s4b_operand_precedence() {
    // Ordinary cleanup of the selected arm must also preserve the typeof operand.
    let selected = "int f(int o){int k=_Generic(0,int:((__typeof__(int[__builtin_classify_type(o+1)])*)0 != 0),default:0);return k;}";
    assert_eq!(at(Language::C, selected, "o+1"), None);
    for (language, source) in [
        (Language::Cpp, "int f(int o){return sizeof(noexcept(o=1));}"),
        (
            Language::Cpp,
            "#include <typeinfo>\nint f(int o){return typeid(noexcept(o=1)).hash_code();}",
        ),
        (
            Language::Cpp,
            "int f(int o,int n){return sizeof(decltype(+(o=1))[n]);}",
        ),
        (
            Language::C,
            "int f(int o,int n){return sizeof(int[n+_Generic((o=1),int:1,default:0)]);}",
        ),
        (
            Language::C,
            "int f(int o,int n){__typeof__(int[n+_Generic((o=1),int:1,default:0)]) a;return 0;}",
        ),
    ] {
        assert_eq!(at(language, source, "o=1"), None, "{source}");
    }
    for (language, source) in [
        (Language::C, "int f(int o){return _Alignof(int[sizeof(_Generic((o=1),int:1,default:0))]);}"),
        (Language::C, "int f(int o,int n){return _Alignof(__typeof__(int[n+_Generic((o=1),int:1,default:0)]));}"),
        (Language::C, "int typeid(int); int f(int o){return typeid(_Generic((o=1),int:1,default:0));}"),
        (Language::Cpp, "int f(int o){using T=__typeof__(decltype(+(o=1)));return 0;}"),
        (Language::Cpp, "int f(int o){__typeof__(decltype(+(o=1))) a;return 0;}"),
        (Language::Cpp, "int f(int o){return noexcept(sizeof(noexcept(o=1)));}"),
    ] {
        assert_eq!(at(language, source, "o=1"), Some("never-evaluated"), "{source}");
    }
}

#[test]
fn xread_s4a_context_every_w032_emitter_reaches_the_final_filter() {
    let source = include_str!("../../../tests/fixtures/dfg_xread/cpp/w32_noexcept_update.cpp");
    let file = ParsedFile::parse("witness.cpp", source, Language::Cpp).unwrap();
    let census = CMacroCensus::of_file(&file);
    let lines = (1..=source.lines().count()).collect();
    for owner in std::iter::once(file.tree.root_node()).chain(file.all_functions()) {
        for route in [AssignmentSpanRoute::Query, AssignmentSpanRoute::Manual] {
            let request = Request {
                file: &file,
                owner,
                lines: &lines,
                route,
                census: &census,
            };
            let input = cpp::collect(&request, true);
            let ids = |records: &[AssignmentSpanContribution]| {
                records
                    .iter()
                    .filter(|c| c.span.start_byte == 60 && c.span.end_byte == 61)
                    .map(|c| c.baseline_id.clone())
                    .collect::<Vec<_>>()
            };
            let before = ids(&input.1.emitted);
            assert!(!before.is_empty());
            if route == AssignmentSpanRoute::Query {
                assert_eq!(before.len(), 2);
            }
            let (_, observation) = finish(&request, input, true);
            assert!(ids(&observation.emitted).is_empty());
            let removed: Vec<_> = observation
                .removed
                .into_iter()
                .filter(|r| r.rule_id == "never-evaluated")
                .collect();
            assert_eq!(ids(&removed), before);
        }
    }
}

#[test]
fn xread_s4a_context_keyword_shadow_and_default_grammar() {
    for (lang, name, expression) in [
        (Language::Cpp, "decltype", "using A=decltype(o=1)"),
        (Language::Cpp, "noexcept", "(void)noexcept(o=1)"),
        (Language::Cpp, "requires", "(void)requires {o=1;}"),
        (Language::Cpp, "alignof", "(void)alignof(int[(o=1)])"),
        (Language::C, "_Generic", "(void)_Generic((o=1),int:0)"),
        (Language::Cpp, "assume", "[[assume((o=1))]]"),
    ] {
        let source = format!("#define {name} {name}\nvoid f(int o){{{expression};}}");
        assert_eq!(at(lang, &source, "o=1"), None, "{name}");
    }
    let source = "int f(){return _Generic(0,float:1,/*comment*/default:2);}";
    let file = ParsedFile::parse("probe.c", source, Language::C).unwrap();
    let start = source.find("default").unwrap();
    let label = file
        .tree
        .root_node()
        .named_descendant_for_byte_range(start, start + 7)
        .unwrap();
    assert_eq!(label.kind(), "type_identifier");
    assert_eq!(label.parent().unwrap().kind(), "type_descriptor");
}

#[path = "evaluation_type_tests.rs"]
mod s4b;

#[path = "evaluation_lookup_tests.rs"]
mod lookup_tests;
