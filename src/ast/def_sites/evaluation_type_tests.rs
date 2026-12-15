use super::*;

#[test]
fn xread_s4b_context_scope_and_type() {
    for (src, fixed) in [
        ("int f(int o){return sizeof(/* a */ o++);}", true),
        (
            "int f(int o){int (*p)[o];return sizeof(/* a */ o++);}",
            true,
        ),
        (
            "int f(int o){typedef int T;{T o;return sizeof(/* a */ o++);}}",
            false,
        ),
        ("int f(int o){int ar[o];return sizeof(/* a */ ar);}", false),
        (
            "int f(int o){struct S{int v[3];} *p;return sizeof(/* a */ *p++);}",
            true,
        ),
        (
            "int f(int o){struct S{int v[o];} *p;return sizeof(/* a */ *p++);}",
            false,
        ),
        (
            "struct S{int v;};int f(){struct S;struct S *p;return sizeof(/* a */ *p);}",
            false,
        ),
        (
            "struct S{int v;};int f(){struct S *p;{struct S;return sizeof(/* a */ *p);}}",
            true,
        ),
        (
            "int f(){struct S *p;int k=sizeof(/* a */ *p);struct S{int v;};return k;}",
            false,
        ),
        (
            "int f(){struct S{Unknown v;} *p;return sizeof(/* a */ *p);}",
            false,
        ),
        ("int f(int o){return sizeof(int[(/* a */ o=1)]);}", false),
        ("int f(int o){return sizeof(int (*)[(/* a */ o=1)]);}", true),
        ("int f(int o){return sizeof(int[/* a */ o]);}", true),
        ("int f(int o){return sizeof(int *[/* a */ o++]);}", false),
        ("int f(int o){return sizeof(int *[/* a */ o]);}", true),
        ("int f(int o,int n){return sizeof(/* a */ o=n);}", true),
        ("int f(int o){return sizeof(/* a */ o=unknown());}", false),
        (
            "#define o dynamic\nint f(int o){return sizeof(/* a */ o++);}",
            false,
        ),
        ("int f(int o){return sizeof(unknown(/* a */ o++));}", false),
    ] {
        let marker = src.split("/* a */ ").nth(1).unwrap();
        assert_eq!(
            at(Language::C, src, marker),
            fixed.then_some("fixed-evaluation"),
            "{src}"
        );
    }
}

#[test]
fn xread_s4b_context_unresolved_trace() {
    let source = "typedef int Alias; int typeof(int); int f(Alias o){int k=sizeof(o++);typeof(o=3);return k;}";
    let file = ParsedFile::parse("trace.c", source, Language::C).unwrap();
    let census = CMacroCensus::of_file(&file);
    let byte = source.find("o++").unwrap();
    for route in [AssignmentSpanRoute::Manual, AssignmentSpanRoute::Query] {
        let emitted = file.observe_assignment_lvalue_spans(
            &file.tree.root_node(),
            &BTreeSet::from([1]),
            route,
            &census,
        );
        let mut matches = emitted.iter().filter(|c| c.span.start_byte == byte);
        assert_eq!(matches.next().unwrap().disposition, "unresolved-evaluation");
        assert!(matches.all(|c| c.disposition == "unresolved-evaluation"));
        let ordinary = source.find("o=3").unwrap();
        let mut calls = emitted.iter().filter(|c| c.span.start_byte == ordinary);
        assert_ne!(calls.next().unwrap().disposition, "unresolved-evaluation");
        assert!(calls.all(|c| c.disposition != "unresolved-evaluation"));
    }
}

#[test]
fn xread_s4b_context_typeof_dialect() {
    for (src, fixed) in [
        ("void f(int o){typeof_unqual(/* a */ o=1) x;}", true),
        // The same declaration can be recovered as two statements separated by
        // a missing semicolon. A physical semicolon makes it an ordinary call.
        (
            "void f(int o){typeof_unqual(/* a */ o=1) unqualified;}",
            true,
        ),
        (
            "void f(int o){typeof_unqual(/* a */ o=1) /* gap */ unqualified;}",
            true,
        ),
        (
            "void f(int o){typeof_unqual(/* a */ o=1); unqualified;}",
            false,
        ),
        (
            "int typeof_unqual(int);void f(int o){typeof_unqual(/* a */ o=1) unqualified;}",
            false,
        ),
        ("void f(int o){typeof_unqual(/* a */ o=1) x+y;}", false),
        (
            "#define x +1\nvoid f(int o){typeof_unqual(/* a */ o=1) x;}",
            false,
        ),
        (
            "void f(int n,int (*p)[n]){typeof_unqual(*/* a */ p++) unqualified;}",
            false,
        ),
        ("void f(int o){typeof(/* a */ o=1) x;}", true),
        ("void f(int o){__typeof__(/* a */ o=1) x;}", true),
        ("void f(int o){typeof_unqual(/* a */ o=1);}", false),
        ("void f(int o){typeof(/* a */ o=1);}", false),
        ("int typeof(int);void f(int o){typeof(/* a */ o=1);}", false),
        ("void f(int o){__typeof__(/* a */ o) x;}", true),
        (
            "void f(int n,int (*p)[n]){__typeof__(/* a */ *p++) x;}",
            false,
        ),
        (
            "void f(int o){int n=_Alignof(__typeof__(/* a */ o++));}",
            true,
        ),
        (
            "void f(int n,int (*p)[n]){int k=_Alignof(__typeof__(*/* a */ p++));}",
            true,
        ),
    ] {
        let marker = src.split("/* a */ ").nth(1).unwrap();
        assert_eq!(
            at(Language::C, src, marker),
            fixed.then_some("fixed-evaluation"),
            "{src}"
        );
    }
}

#[test]
fn xread_s4b_context_cpp_category_and_deferred_body() {
    for (src, fixed) in [
        ("int f(int o){return sizeof(int (*)[(/* a */ o=1)]);}",true),

        ("int f(int o){return typeid(/* a */ o++).hash_code();}",true),
        ("int f(int o){return typeid(++/* a */ o).hash_code();}",false),
        ("int o; int S::f(){return typeid(/* a */ o++).hash_code();}",false),
        ("int f(A o){return typeid(/* a */ o++).hash_code();}",false),
        ("int f(int o){return sizeof(({auto l=[&]{/* a */ o=5;};0;}));}",false),
        ("int f(int o){return sizeof(({struct L{int f(int o){return sizeof(/* a */ o++);}};0;}));}",true),
        ("int f(int o){return sizeof(({struct L{int f(int o){/* a */ o=5;return 1;}};0;}));}",false),
        ("int o;int f(){return sizeof(({struct L { int n=(/* a */ o=5); };0;}));}",false),
        ("int o;int f(){return sizeof(({struct L { int f(int n=(/* a */ o=5)); };0;}));}",false),
        ("int o;int f(){return sizeof(({auto l=[](this auto& self){/* a */ o=5;};0;}));}",false),
        ("int f(int o){return sizeof(unknown([](int o){return sizeof(/* a */ o++);}));}",false),
    ] {
        let marker=src.split("/* a */ ").nth(1).unwrap();
        assert_eq!(at(Language::Cpp,src,marker),fixed.then_some("fixed-evaluation"),"{src}");
    }
}

fn check_r1_lookup(source: &str, fixed: bool) {
    let byte = source.find("p++").unwrap();
    let file = ParsedFile::parse("probe.c", source, Language::C).unwrap();
    let census = CMacroCensus::of_file(&file);
    let lines = (1..=source.lines().count()).collect();
    for route in [AssignmentSpanRoute::Manual, AssignmentSpanRoute::Query] {
        let observation =
            file.observe_assignment_lvalue_spans(&file.tree.root_node(), &lines, route, &census);
        let target = |c: &AssignmentSpanContribution| {
            c.span.start_byte == byte && c.span.end_byte == byte + 1
        };
        assert_eq!(observation.emitted.iter().any(target), !fixed, "{route:?}");
        assert_eq!(
            observation
                .removed
                .iter()
                .any(|c| target(c) && c.rule_id == "fixed-evaluation"),
            fixed,
            "{route:?}"
        );
    }
}

#[test]
fn xread_s4b_r1_stop_recovered_scope() {
    let source = include_str!("../../../tests/xread_tools/s4b/lookup_scope.c");
    let local = source.replace("int k = sizeof", "int x[2]; int *p = x; int k = sizeof");
    check_r1_lookup(&local, true);
    check_r1_lookup(source, false);
}

#[test]
fn xread_s4b_r1_stop_intervening_directive() {
    let stmt = "#if FLAG\n(void)0;\n#endif\n";
    let binding = "int *p = a;\n";
    let check = |prefix: String, fixed| {
        let source = format!("int f(int *a) {{\n{prefix}int k = sizeof(*p++); return k; }}");
        check_r1_lookup(&source, fixed);
    };
    check(format!("{stmt}{binding}"), true);
    check(format!("{binding}{stmt}"), false);
}

// Exercise the span rule on both production routes even for a grammar leaf
// (e.g. a type_identifier) for which a collector has no exact contribution.
fn review_site(language: Language, source: &str, marker: &str, fixed: bool) {
    let byte = source.rfind(marker).unwrap();
    let token = marker
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .next()
        .unwrap();
    let file = ParsedFile::parse("probe", source, language).unwrap();
    let census = CMacroCensus::of_file(&file);
    let lines = (1..=source.lines().count()).collect();
    for route in [AssignmentSpanRoute::Manual, AssignmentSpanRoute::Query] {
        let owner = file.tree.root_node();
        let target = PathSpan {
            path: AccessPath::simple(token),
            line: source[..byte].bytes().filter(|&b| b == b'\n').count() + 1,
            start_byte: byte,
            end_byte: byte + token.len(),
        };
        let req = Request {
            file: &file,
            owner,
            lines: &lines,
            route,
            census: &census,
        };
        assert_eq!(
            rule(&req, &target, &mut BTreeMap::new()),
            fixed.then_some("fixed-evaluation"),
            "{route:?} {source}"
        );
        let observed = file.observe_assignment_lvalue_spans(&owner, &lines, route, &census);
        let exact = |c: &AssignmentSpanContribution| {
            c.span.start_byte == byte && c.span.end_byte == target.end_byte
        };
        if source.contains("int k=sizeof(*p++);") {
            assert!(
                observed.emitted.iter().chain(&observed.removed).any(exact),
                "missing baseline contribution on {route:?}: {source}"
            );
        }
        if fixed {
            assert!(!observed.emitted.iter().any(exact), "{route:?} {source}");
        } else {
            assert!(
                !observed
                    .removed
                    .iter()
                    .any(|c| exact(c) && c.rule_id == "fixed-evaluation"),
                "{route:?} {source}"
            );
        }
    }
}

macro_rules! review_pair {
    ($id:ident, $langs:expr, $bad:expr, $good:expr, $marker:expr) => {
        #[test]
        fn $id() {
            for lang in $langs {
                review_site(lang, $good, $marker, true);
                review_site(lang, $bad, $marker, false);
            }
        }
    };
}

const BOTH: [Language; 2] = [Language::C, Language::Cpp];
const LOCAL: &str = "void f(){int *p; int k=sizeof(*p++);}";
review_pair!(xread_s4b_r1_label, BOTH, "int *p; void f(int n,int (*q)[n]){typedef int V[n];\nlab: int (*p)[n];\nint k=sizeof(*p++);}", "int *p; void f(int n,int (*q)[n]){typedef int V[n];\nlab: int (*p)[n];\n{int *p; int k=sizeof(*p++);}}", "p++");
review_pair!(
    xread_s4b_r1_call,
    BOTH,
    "int *p; void f(int n,int (*q)[n]){typedef int V[n];\nV (*p);\nint k=sizeof(*p++);}",
    "int *p; void f(int n,int (*q)[n]){typedef int V[n];\nV (*p);\n{int *p; int k=sizeof(*p++);}}",
    "p++"
);
review_pair!(xread_s4b_r1_assign_call, BOTH, "int *p; void f(int n,int (*q)[n]){typedef int V[n];\nV (*p)=q;\nint k=sizeof(*p++);}", "int *p; void f(int n,int (*q)[n]){typedef int V[n];\nV (*p)=q;\n{int *p; int k=sizeof(*p++);}}", "p++");
review_pair!(xread_s4b_r1_comma, BOTH, "int *p; void f(int n,int (*q)[n]){typedef int V[n];\nV (*p), *other;\nint k=sizeof(*p++);}", "int *p; void f(int n,int (*q)[n]){typedef int V[n];\nV (*p), *other;\n{int *p; int k=sizeof(*p++);}}", "p++");
review_pair!(xread_s4b_r1_binary, BOTH, "int *p; void f(int n,int (*q)[n]){typedef int V[n];\n__typeof__(*q) *p=q;\nint k=sizeof(*p++);}", "int *p; void f(int n,int (*q)[n]){typedef int V[n];\n__typeof__(*q) *p=q;\n{int *p; int k=sizeof(*p++);}}", "p++");
review_pair!(xread_s4b_r1_include, BOTH, "int *p; void f(int n,int (*q)[n]){typedef int V[n];\n#include \"inner.h\"\nint k=sizeof(*p++);}", "int *p; void f(int n,int (*q)[n]){typedef int V[n];\n#include \"inner.h\"\n{int *p; int k=sizeof(*p++);}}", "p++");
review_pair!(xread_s4b_r1_directive, BOTH, "int *p; void f(int n,int (*q)[n]){typedef int V[n];\n#pragma push_macro(\"p\")\nint k=sizeof(*p++);}", "int *p; void f(int n,int (*q)[n]){typedef int V[n];\n#pragma push_macro(\"p\")\n{int *p; int k=sizeof(*p++);}}", "p++");
review_pair!(
    xread_s4b_r1_ucn,
    BOTH,
    "int *p; void f(int n,int (*q)[n]){typedef int V[n];\nint *caf\\u00e9;\nint k=sizeof(*p++);}",
    "int *p; void f(){int *caf\\u00e9; int *p; int k=sizeof(*p++);}",
    "p++"
);
review_pair!(
    xread_s4b_r1_nonascii,
    BOTH,
    "int *p; void f(int n,int (*q)[n]){typedef int V[n];\nint *café;\nint k=sizeof(*p++);}",
    "int *p; void f(){int *café; int *p; int k=sizeof(*p++);}",
    "p++"
);
review_pair!(
    xread_s4b_r1_c23_auto,
    [Language::C],
    "int *p; void f(int n,int (*q)[n]){auto p=q;int k=sizeof(*p++);}",
    LOCAL,
    "p++"
);
review_pair!(
    xread_s4b_r1_c23_recovered,
    [Language::C],
    "int *p; void f(int n,int (*q)[n]){typeof_unqual(q++) p;int k=sizeof(*p++);}",
    LOCAL,
    "p++"
);
review_pair!(xread_s4b_r1_c23_split, [Language::C], "int *unqualified; void f(int n,int (*q)[n]){typeof_unqual(q++) unqualified;int k=sizeof(*unqualified++);}", "void f(){int *unqualified; int k=sizeof(*unqualified++);}", "unqualified++");
review_pair!(
    xread_s4b_r1_knr,
    [Language::C],
    "int *p; int f(n,p) int n; int (*(*p)[n])[4]; {int k=sizeof(*p++);return k;}",
    LOCAL,
    "p++"
);
review_pair!(
    xread_s4b_r1_parameter_bound,
    BOTH,
    "int *p; void f(int n,int (*p)[n],int a[sizeof(*p++)]){}",
    LOCAL,
    "p++"
);
review_pair!(
    xread_s4b_r1_using,
    [Language::Cpp],
    "struct P{virtual ~P();}; struct A{P& operator++(int);}; namespace N{A p;} int p; void f(){using N::p; auto &k=typeid(p++);}",
    "void f(){int p; auto &k=typeid(p++);}",
    "p++"
);
review_pair!(
    xread_s4b_r1_using_namespace,
    [Language::Cpp],
    "int p; namespace N{int x;} void f(){using namespace N; auto &k=typeid(p++);}",
    "void f(){int p; auto &k=typeid(p++);}",
    "p++"
);
review_pair!(
    xread_s4b_r1_using_enum,
    [Language::Cpp],
    "struct P{virtual ~P();}; enum class E{p}; P& operator++(E,int); int p; void f(){using enum E; auto &k=typeid(p++);}",
    "void f(){int p; auto &k=typeid(p++);}",
    "p++"
);
review_pair!(
    xread_s4b_r1_optional_parameter,
    [Language::Cpp],
    "struct P{virtual ~P();}; struct A{P& operator++(int);}; int p; void f(A p=A{}){auto &k=typeid(p++);}",
    "void f(int p){auto &k=typeid(p++);}",
    "p++"
);
review_pair!(
    xread_s4b_r1_variadic_parameter,
    BOTH,
    "int *p; void f(int n,...){int k=sizeof(*p++);}",
    LOCAL,
    "p++"
);
review_pair!(
    xread_s4b_r1_parameter_pack,
    [Language::Cpp],
    "int *p; template<class... T> void f(T... p){int k=sizeof(*p++);}",
    LOCAL,
    "p++"
);
review_pair!(xread_s4b_r1_tag_member, [Language::C], "typedef int Alias; struct S{int a;}; void f(){struct Outer {struct S {Alias a;} item;};struct S *p; int k=sizeof(*p++);}", "struct S{int a;}; void f(){struct S *p; int k=sizeof(*p++);}", "p++");
review_pair!(xread_s4b_r1_tag_typename, BOTH, "typedef int Alias; struct S{int a;}; void f(){(void)sizeof(struct S{Alias a;});struct S *p; int k=sizeof(*p++);}", "struct S{int a;}; void f(){struct S *p; int k=sizeof(*p++);}", "p++");
review_pair!(xread_s4b_r1_tag_initializer, BOTH, "typedef int Alias; struct S{int a;}; void f(){int x=sizeof(struct S{Alias a;});struct S *p; int k=sizeof(*p++);}", "struct S{int a;}; void f(){struct S *p; int k=sizeof(*p++);}", "p++");
review_pair!(xread_s4b_r1_tag_bound, BOTH, "typedef int Alias; struct S{int a;}; void f(){int x[sizeof(struct S{Alias a;})];struct S *p; int k=sizeof(*p++);}", "struct S{int a;}; void f(){struct S *p; int k=sizeof(*p++);}", "p++");
review_pair!(xread_s4b_r1_tag_with_object, BOTH, "typedef int Alias; struct S{int a;}; void f(){struct S{Alias a;} x;struct S *p; int k=sizeof(*p++);}", "struct S{int a;}; void f(){struct S *p; int k=sizeof(*p++);}", "p++");
review_pair!(
    xread_s4b_r1_tag_forward,
    BOTH,
    "typedef int Alias; struct S{int a;}; void f(){struct S;struct S *p; int k=sizeof(*p++);}",
    "struct S{int a;}; void f(){struct S *p; int k=sizeof(*p++);}",
    "p++"
);
review_pair!(
    xread_s4b_r1_tag_parameter,
    BOTH,
    "typedef int A; struct S{int a;}; void f(struct S{A a;} x){struct S *p;int k=sizeof(*p++);}",
    "struct S{int a;}; void f(struct S x){struct S *p;int k=sizeof(*p++);}",
    "p++"
);
review_pair!(
    xread_s4b_r1_spelling_bool_c,
    [Language::C],
    "void f(int n){typedef int bool[n]; bool *p;int k=sizeof(*p++);}",
    LOCAL,
    "p++"
);
review_pair!(
    xread_s4b_r1_spelling_bool_type,
    BOTH,
    "void f(int n){_Bool *p;int k=sizeof(*p++);}",
    LOCAL,
    "p++"
);
review_pair!(
    xread_s4b_r1_spelling_wchar_t_type,
    BOTH,
    "void f(int n){wchar_t *p;int k=sizeof(*p++);}",
    LOCAL,
    "p++"
);
review_pair!(
    xread_s4b_r1_spelling_char8_t_type,
    BOTH,
    "void f(int n){typedef int char8_t[n]; char8_t *p;int k=sizeof(*p++);}",
    LOCAL,
    "p++"
);
review_pair!(
    xread_s4b_r1_spelling_char16_t_type,
    BOTH,
    "void f(int n){typedef int char16_t[n]; char16_t *p;int k=sizeof(*p++);}",
    LOCAL,
    "p++"
);
review_pair!(
    xread_s4b_r1_spelling_char32_t_type,
    BOTH,
    "void f(int n){typedef int char32_t[n]; char32_t *p;int k=sizeof(*p++);}",
    LOCAL,
    "p++"
);
review_pair!(
    xread_s4b_r1_unreserved_typeof,
    [Language::C],
    "void f(int p,int q){typeof(p) * q;}",
    "void f(int p){typeof(p) q;}",
    "p)"
);
review_pair!(
    xread_s4b_r1_unreserved_typeof_unqual,
    [Language::C],
    "void f(int p,int q){typeof_unqual(p) * q;}",
    "void f(int p){typeof_unqual(p) q;}",
    "p)"
);

#[test]
fn xread_s4b_r1_lookup_budget() {
    let source = |padding: &str| format!("void f(){{int *p; {padding} int k=sizeof(*p++);}}");
    for language in BOTH {
        review_site(language, &source(";"), "p++", true);
        review_site(language, &source(&";".repeat(4096)), "p++", false);
    }
}

#[test]
fn xread_s4b_r1_recovery_budget() {
    let source =
        |padding: &str| format!("void f(int p){{int k=_Alignof(__typeof__({padding}p++));}}");
    review_site(Language::C, &source("/*one*/"), "p++", true);
    review_site(Language::C, &source(&"/*many*/".repeat(256)), "p++", false);
}

#[test]
fn xread_s4b_r1_cpp98_character_typedefs() {
    for word in ["char8_t", "char16_t", "char32_t"] {
        let src = format!("#include <typeinfo>\nstruct P{{virtual ~P();}}; struct A{{P& operator++(int);}}; void f(){{typedef A {word}; {word} p; const std::type_info &k=typeid(p++);}}");
        review_site(
            Language::Cpp,
            "void f(){int p; auto &k=typeid(p++);}",
            "p++",
            true,
        );
        review_site(Language::Cpp, &src, "p++", false);
    }
}

#[test]
fn xread_s4b_r1_completed_scopes() {
    for language in BOTH {
        review_site(
            language,
            "void f(){int *p; block:{int unknown; int *p;} int k=sizeof(*p++);}",
            "p++",
            true,
        );
    }
    review_site(
        Language::Cpp,
        "struct S{int a;}; void f(){struct T{struct S{A a;};};struct S *p;int k=sizeof(*p++);}",
        "p++",
        true,
    );
    review_site(
        Language::Cpp,
        "void f(){bool *p; int k=sizeof(*p++);}",
        "p++",
        true,
    );
}

review_pair!(xread_s4b_r1_tag_typedef, BOTH, "struct S{int x;}; typedef int A; void f(){typedef struct S{A x;} T;struct S *p;int k=sizeof(*p++);}", "struct S{int x;}; void f(){struct S *p;int k=sizeof(*p++);}", "p++");
review_pair!(xread_s4b_r1_tag_return, [Language::C], "typedef int A;struct S{int x;};void f(){struct S{A x;} declare(void); struct S *p;int k=sizeof(*p++);}", "struct S{int x;};void f(){struct S declare(void);struct S *p;int k=sizeof(*p++);}", "p++");

review_pair!(
    xread_s4b_r1_subscript_declarator,
    BOTH,
    "int *p; void f(int n){typedef int V; V (*p)[n]; int k=sizeof(*p++);}",
    LOCAL,
    "p++"
);

#[test]
fn xread_s4b_r1_tag_type_names() {
    // In C a tag definition in one of these type-name slots can introduce
    // the tag in the enclosing block. Alias members need an unknown proof.
    let check = |language, stmt| {
        let lead = "typedef int A; struct S{int a;}; void f(){";
        let tail = "struct S *p; int k=sizeof(*p++);}";
        review_site(language, &format!("{lead}{stmt}{tail}"), "p++", false);
        review_site(language, &format!("{lead}{{{stmt}}}{tail}"), "p++", true);
    };
    for language in BOTH {
        for stmt in [
            "(void)alignof(struct S{A x;});",
            "(void)(struct S{A x;} *)0;",
            "(void)(struct S{A x;}){0};",
            "(void)_Generic(0, struct S{A x;}: 1, default: 0);",
            "(void)offsetof(struct S{A x;}, x);",
            "alignas(struct S{A x;}) int aligned;",
            "__typeof__(struct S{A x;}) witness;",
        ] {
            check(language, stmt);
        }
    }
    for stmt in [
        "using U=struct S{A x;};",
        "Box<struct S{A x;}> instance;",
        "Box<struct S{A x;}...> pack;",
        "void inner() throw(struct S{A x;});",
        "auto inner()->struct S{A x;};",
    ] {
        check(Language::Cpp, stmt);
    }
}

#[test]
fn xread_s4b_r1_template_parameters() {
    for params in [
        "typename T",
        "typename T=int",
        "typename... T",
        "template<class> class T",
        "int n",
        "int n=1",
        "int... ns",
    ] {
        let make =
            |local| format!("int *p; template<{params}> void f(){{{local} int k=sizeof(*p++);}}");
        review_site(Language::Cpp, &make("int *p;"), "p++", true);
        review_site(Language::Cpp, &make(""), "p++", false);
    }
}

#[test]
fn xread_s4b_r1_dialect_type_slots() {
    for language in BOTH {
        for word in [
            "bool", "_Bool", "wchar_t", "char8_t", "char16_t", "char32_t",
        ] {
            let fixed = word == "bool" && language == Language::Cpp;
            let member = |ty| {
                format!("struct S{{{ty} value;}}; void f(){{struct S *p; int k=sizeof(*p++);}}")
            };
            review_site(language, &member("int"), "p++", true);
            review_site(language, &member(word), "p++", fixed);
            // A type descriptor contributes its carrier even without an update.
            let descriptor = |ty| format!("int f(){{int k=sizeof({ty});return k;}}");
            review_site(language, &descriptor("int"), "int)", true);
            review_site(language, &descriptor(word), &format!("{word})"), fixed);
        }
    }
}

#[test]
fn xread_s4b_r1_unreserved_suffixes() {
    for word in ["typeof", "typeof_unqual"] {
        let make = |suffix| format!("void f(int p,int q){{{word}(p){suffix};}}");
        review_site(Language::C, &make(" fresh"), "p)", true);
        for suffix in [" * q", "(q)", "[q]"] {
            review_site(Language::C, &make(suffix), "p)", false);
        }
    }
}

#[test]
fn xread_s4b_r1_qualified_declaration_in_same_statement() {
    // The grammar parses ns::T(o) as a call. Clang declares the inner o
    // before v's initializer and evaluates its polymorphic postfix result.
    let source = "#include <typeinfo>\nstruct P{virtual ~P();};
        namespace ns{struct T{T(); T(const std::type_info&); P& operator++(int);};}
        void f(int o){{ns::T(o), v=typeid(o++);}}";
    review_site(Language::Cpp, source, "o++", false);
    let fixed = "#include <typeinfo>\nnamespace ns{int step();}
        void f(int o){int k=ns::step() + typeid(o++).hash_code();}";
    review_site(Language::Cpp, fixed, "o++", true);
}
