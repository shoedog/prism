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
