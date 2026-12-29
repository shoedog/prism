//! Bodies of operators and of destructors outside of their class (#529): what the calls in them
//! give. The first file of a case holds the call; `!` marks a certain target.

use super::super::member_calls::tests::{targets, written_targets};
use crate::ast::ParsedFile;
use crate::languages::Language;

type Case<'a> = (&'a str, &'a [(&'a str, &'a str)], &'a str, &'a [&'a str]);

fn check(cases: &[Case<'_>]) {
    let failures: Vec<_> = cases
        .iter()
        .filter_map(|(name, files, call, expected)| {
            let found = targets(files, call);
            (found != *expected).then(|| format!("{name}: {found:?} != {expected:?}"))
        })
        .collect();
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// Name and owner of every function of `text`.
fn functions(path: &str, text: &str) -> Vec<(Option<String>, Option<String>)> {
    let language = Language::from_path(path).unwrap();
    let parsed = ParsedFile::parse(path, text, language).unwrap();
    let written = |node: Option<tree_sitter::Node<'_>>| node.map(|n| parsed.node_text(&n).into());
    let all = parsed.all_functions().into_iter();
    all.map(|f| {
        let owner = parsed.language.method_owner(&f);
        (written(parsed.language.function_name(&f)), written(owner))
    })
    .collect()
}

#[test]
fn operators_and_destructors_have_names() {
    let failures: Vec<_> = [
        (
            "bool S::operator==(const S& r) const { return true; }",
            Some("operator=="),
            Some("S"),
        ),
        (
            "struct S { int operator()() { return 1; } };",
            Some("operator()"),
            Some("S"),
        ),
        (
            "struct S { char& operator[](int i) { return d[i]; } };",
            Some("operator[]"),
            Some("S"),
        ),
        (
            "S& S::operator=(const S& r) { return *this; }",
            Some("operator="),
            Some("S"),
        ),
        (
            "S* S::operator->() { return this; }",
            Some("operator->"),
            Some("S"),
        ),
        (
            "bool operator<(S a, S b) { return true; }",
            Some("operator<"),
            None,
        ),
        (
            "void* operator new(size_t n) { return 0; }",
            Some("operator new"),
            None,
        ),
        (
            "template <class T> bool V<T>::operator!() { return true; }",
            Some("operator!"),
            Some("V<T>"),
        ),
        ("S::~S() { f(); }", Some("~S"), Some("S")),
        ("inline S::~S() { f(); }", Some("~S"), Some("S")),
        // As before.
        ("S::S() { f(); }", Some("S"), Some("S")),
        ("struct S { ~S() { f(); } };", Some("S"), Some("S")),
        ("int S::f(int a) { return a; }", Some("f"), Some("S")),
        (
            "int operators(int a) { return a; }",
            Some("operators"),
            None,
        ),
        // A conversion operator, and names with several qualifiers.
        ("S::operator bool() const { return true; }", None, Some("S")),
        (
            "struct S { operator int() { return 1; } };",
            None,
            Some("S"),
        ),
        ("int a::b::f() { return 1; }", None, Some("a")),
        ("void L<K>::I::next() { f(); }", None, Some("L<K>")),
        ("a::S::~S() { f(); }", None, Some("a")),
        (
            "bool a::S::operator==(const S& r) { return true; }",
            None,
            Some("a"),
        ),
    ]
    .into_iter()
    .filter_map(|(text, name, owner)| {
        let found = functions("a.cc", text);
        let expected = vec![(name.map(String::from), owner.map(String::from))];
        (found != expected).then(|| format!("{text}: {found:?}"))
    })
    .collect();
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
    // C has neither; `operator` is an ordinary name.
    assert_eq!(
        functions("a.c", "int operator(int a) { return a; }"),
        [(Some("operator".into()), None)]
    );
}

#[test]
fn a_call_in_a_new_body_is_certain_only_without_a_rival() {
    const X: &str = "struct X { int operator()() { return f(1); } };\n";
    let with = |head: &str| format!("{head}{X}");
    let plain = with("int f(int a) { return a; }\n");
    let double = with("int f(int);\nint f(double) { return 1; }\n");
    let declared = with("int f(int);\nint f(int a) { return a; }\n");
    let two = with("int f(int a) { return a; }\nint f(int, int);\n");
    let hidden = "int f(int a) { return a; }\nstruct X { int operator()() { auto f = [](int) { return 2; }; return f(1); } };\n";
    let elsewhere =
        with("int f(int a) { return a; }\nint g() { int f = 1; return f; }\nint h(int f);\n");
    let space = with("int f(int a) { return a; }\nnamespace N { int f(int a) { return a; } }\n");
    let macros = with("int f(int a) { return a; }\n#define f g\n");
    check(&[
        ("the only one", &[("a.cc", &plain)], "f(1)", &["a.cc:1!"]),
        (
            "the definition of the other overload stands in another file",
            &[("a.cc", &double), ("b.cc", "int f(int) { return 2; }\n")],
            "f(1)",
            &["a.cc:2", "b.cc:1"],
        ),
        ("only declared", &[("a.cc", &double)], "f(1)", &["a.cc:2"]),
        (
            "its own declaration",
            &[("a.cc", &declared)],
            "f(1)",
            &["a.cc:2!"],
        ),
        (
            "too few arguments are no proof",
            &[("a.cc", &two)],
            "f(1)",
            &["a.cc:1"],
        ),
        (
            "a lambda of the name",
            &[("a.cc", hidden)],
            "f(1)",
            &["a.cc:1"],
        ),
        (
            "locals of other functions",
            &[("a.cc", &elsewhere)],
            "f(1)",
            &["a.cc:1!"],
        ),
        (
            "another namespace",
            &[("a.cc", &space)],
            "f(1)",
            &["a.cc:1", "a.cc:2"],
        ),
        ("a macro", &[("a.cc", &macros)], "f(1)", &["a.cc:1"]),
        (
            "a class in a header",
            &[
                ("a.cc", &plain),
                (
                    "h.h",
                    "class C { public: int f(double d) { return 1; } };\n",
                ),
            ],
            "f(1)",
            &["a.cc:1", "h.h:1"],
        ),
    ]);
}

/// What declares the target once more, brings it in or names a class is no rival.
#[test]
fn a_declaration_of_the_target_is_no_rival() {
    let failures: Vec<_> = [
        ("template <class T> int f(T a);\ntemplate <class T> int f(T a) { return 1; }", "a.cc:2!"),
        ("template <class T> int f(T* a);\ntemplate <class T> int f(T a) { return 1; }", "a.cc:2"),
        ("using N::f;\nnamespace N { int f(int a) { return a; } }", "a.cc:2!"),
        ("using M::f;\nnamespace N { int f(int a) { return a; } }", "a.cc:2"),
        ("struct f;\nint f(int a) { return a; }", "a.cc:2!"),
        ("namespace N { struct f; }\nint f(int a) { return a; }", "a.cc:2"),
        ("EXPORT T f(int a);\nT f(int a) { return a; }", "a.cc:2!"),
        ("EXPORT T f(long a);\nT f(int a) { return a; }", "a.cc:2"),
        ("EXPORT n::T f(int a);\nn::T f(int a) { return a; }", "a.cc:2!"),
        ("int f(const char *);\nint f(const char* a) { return 1; }", "a.cc:2!"),
        ("int f(unsigned int);\nint f(int a) { return 1; }", "a.cc:2"),
        // A definition that has no name in the graph.
        ("namespace N { namespace M { int f(int a); } } int N::M::f(int a) { return 2; }\nnamespace M { int f(int a) { return a; } }", "a.cc:2"),
    ]
    .into_iter()
    .filter_map(|(head, expected)| {
        let text = format!("{head}\nstruct X {{ int operator()() {{ return f(1); }} }};\n");
        let found = targets(&[("a.cc", &text)], "f(1)");
        (found != [expected]).then(|| format!("{head}: {found:?} != {expected}"))
    })
    .collect();
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
    let empty = "int f() UNUSED;\ninline int f() { return 1; }\nstruct X { int operator()() { return f(); } };\n";
    let text = "namespace M { int f(int a) { return a; } }\nstruct X { int operator()() { return f(1); } };\n";
    let broken = format!("{text})\n");
    let outer = ("h.hpp", "namespace N { namespace M { int f(int a); } }\n");
    check(&[
        ("a macro behind it", &[("a.cc", empty)], "f()", &["a.cc:2!"]),
        (
            "another namespace",
            &[("a.cc", text), outer],
            "f(1)",
            &["a.cc:1"],
        ),
        (
            "a file with errors",
            &[("a.cc", &broken), outer],
            "f(1)",
            &["a.cc:1!"],
        ),
        (
            "a statement outside of its function",
            &[("a.cc", &format!("{text}return f(2);\n"))],
            "f(1)",
            &["a.cc:1!"],
        ),
        (
            "an inner namespace that ended",
            &[
                ("a.cc", &broken),
                ("h.hpp", "namespace M { namespace N { int f(int a); } }\n"),
            ],
            "f(1)",
            &["a.cc:1!"],
        ),
    ]);
}

#[test]
fn a_method_of_the_own_class_hides_the_others() {
    const HEAD: &str = "struct S { ~S(); void close(); };\nstruct T { void close() {} };\n";
    let same = format!("{HEAD}void S::close() {{}}\nS::~S() {{ close(); }}\n");
    let overload = same.replace("void close(); };", "void close(); void close(int); };");
    let fits = same.replace("void close(); };", "void close(); void close(int = 0); };");
    let more = "struct S { ~S(); void close(int a) {} void close(); };\nS::~S() { close(1); }\n";
    let free = format!("{same}void close(int a, int b) {{}}\n");
    let qualified = "struct S { static int get() { return 1; } };\nstruct T { static int get() { return 2; } };\nbool operator<(T a, T b) { return S::get(); }\n";
    let field = "struct S { ~S(); int close; };\nvoid close() {}\nS::~S() { close(); }\n";
    check(&[
        ("a method", &[("a.cc", &same)], "close()", &["a.cc:3!"]),
        (
            "a default could come",
            &[("a.cc", &overload)],
            "close()",
            &["a.cc:3"],
        ),
        ("a default", &[("a.cc", &fits)], "close()", &["a.cc:3"]),
        (
            "the arguments leave one",
            &[("a.cc", more)],
            "close(1)",
            &["a.cc:1!"],
        ),
        (
            "today the free function comes first",
            &[("a.cc", &free)],
            "close()",
            &["a.cc:2", "a.cc:3", "a.cc:5"],
        ),
        ("a field", &[("a.cc", field)], "close()", &["a.cc:2"]),
        (
            "a qualified call",
            &[("a.cc", qualified)],
            "S::get()",
            &["a.cc:1!"],
        ),
    ]);
}

/// Two programs of the review; both came with a wrong certain target.
#[test]
fn several_qualifiers_give_no_target() {
    let text = "namespace a { namespace b { int f() { return 1; } } }\nnamespace c { namespace b { int f(); } }\nint c::b::f() { return 2; }\nint main() { return a::b::f(); }\n";
    assert_eq!(targets(&[("a.cc", text)], "a::b::f()"), [""; 0]);
    let body = "int f(int a) { return a; }\nint a::b::g() { return f(1); }\n";
    assert_eq!(written_targets(&[("a.cc", body)], "f(1)"), None);
}

/// The destructor is `~S`: a call of the class cannot mean it.
#[test]
fn a_destructor_is_no_constructor() {
    let text = "struct S {\n  S(int a) {}\n  ~S();\n  S copy() { return S(1); }\n};\nS::~S() {}\nS make() { return S(2); }\n";
    let before = text.replace("S::~S() {}", "");
    assert_eq!(targets(&[("a.cc", text)], "S(1)"), ["a.cc:2!"]);
    for call in ["S(1)", "S(2)"] {
        let expected = targets(&[("a.cc", &before)], call);
        assert_eq!(targets(&[("a.cc", text)], call), expected, "{call}");
    }
}

/// The forms in which a file can write the name, each before one call of `f` in an operator.
#[test]
fn every_written_form_of_the_name_is_read() {
    const F: &str = "int f(int a) { return a; }";
    let failures: Vec<_> = [
        // Names that end before the call.
        ("int g(int f = 1) { return f; }", "a.cc:1!"),
        ("int g(int a = f(2));", "a.cc:1!"),
        ("template <int f> int g() { return f; }", "a.cc:1!"),
        (
            "int g() { auto h = [](int f) { return f; }; return h(1); }",
            "a.cc:1!",
        ),
        (
            "int g() { auto h = [] { int f = 1; return f; }; return h(); }",
            "a.cc:1!",
        ),
        (
            "int g() { struct L { int f(long a) { return 1; } }; return 1; }",
            "a.cc:1!",
        ),
        ("void g() { goto f; f: return; }", "a.cc:1!"),
        // Declarations that the call can mean.
        ("namespace { int f(long a); }", "a.cc:1"),
        ("class C { friend int f(long a); };", "a.cc:1"),
        ("extern int (*f)(long);", "a.cc:1"),
        ("template <> int f<char>(char a);", "a.cc:1"),
        ("int (f)(long a);", "a.cc:1"),
        // Members, which a bare call outside of the class does not mean.
        (
            "struct C { int f(long a) const; int g() { return this->f(1); } };",
            "a.cc:1!",
        ),
    ]
    .into_iter()
    .filter_map(|(form, expected)| {
        let call = "bool operator<(S a, S b) { return f(1); }";
        let text = format!("{F}\nstruct S {{}};\n{form}\n{call}\n");
        let found = targets(&[("a.cc", &text)], "f(1)");
        (found != [expected]).then(|| format!("{form}: {found:?} != {expected}"))
    })
    .collect();
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// Methods that differ in what stands behind the parameters, and calls with a receiver.
#[test]
fn a_method_is_compared_as_a_whole() {
    let class =
        "struct S { ~S(); void go(void) const; HERE };\nvoid S::go() const {}\nS::~S() { go(); }\n";
    let one = class.replace("HERE", "");
    let two = class.replace("HERE", "void go();");
    let this = "struct T { void run() {} };\nstruct S { ~S(); void run() {} };\nS::~S() { this->run(); }\n";
    let free = format!("{this}void run() {{}}\n");
    check(&[
        ("(void) is ()", &[("a.cc", &one)], "go()", &["a.cc:2!"]),
        ("without const", &[("a.cc", &two)], "go()", &["a.cc:2"]),
        ("a receiver", &[("a.cc", this)], "this->run()", &["a.cc:2!"]),
        (
            "and a function",
            &[("a.cc", &free)],
            "this->run()",
            &["a.cc:2!"],
        ),
    ]);
}

/// A local name hides the function where it reaches, and nowhere else.
#[test]
fn a_local_name_hides_the_function_in_its_block() {
    const HEAD: &str = "struct F { int operator()(int a); };\nint f(int a) { return a; }\n";
    let bodies = [
        ("for (auto f : all) return f(1);", false),
        ("for (F f : all) return f(1);", false),
        ("for (auto& f : all) return f(1);", false),
        ("for (auto [f, g] : all) return f(1);", false),
        ("for (auto g : all) return f(1);", true),
        ("for (auto f : all) { (void)f; } return f(1);", true),
        (
            "int n = f(1); for (auto f : all) { (void)f; } return n;",
            true,
        ),
        ("for (auto f : make(f(1))) { (void)f; }", true),
        ("for (F f; f.ok(); ) return f(1);", false),
        ("for (F f; f.ok(); ) {} return f(1);", true),
        ("if (F f = get()) return f(1);", false),
        ("if (F f = get()) {} return f(1);", true),
        ("{ F f; } return f(1);", true),
        ("F f; { return f(1); }", false),
        ("F f; return [&] { return f(1); }();", false),
        ("return [](F f) { return f(1); }(F{});", false),
        ("return [](auto f) { return f(1); }(F{});", false),
        ("return []<class T>(T f) { return f(1); }(F{});", false),
        ("auto g = [](F f) { return 0; }; return f(1);", true),
        ("try { g(); } catch (F& f) { return f(1); }", false),
        ("try { g(); } catch (F& f) {} return f(1);", true),
        // Behind an error the whole function counts.
        ("{ F f; } return f(1); = ;", false),
    ];
    let mut failures = Vec::new();
    for (body, certain) in bodies {
        for (class, head) in [("", "int operator()()"), ("struct X { ~X(); };", "X::~X()")] {
            let function = format!("{head} {{ {body} return 0; }}");
            let text = match class {
                "" => format!("{HEAD}struct X {{ F all[2]; {function} }};\n"),
                class => format!("{HEAD}{class} {function}\n"),
            };
            let expected = if certain { "a.cc:2!" } else { "a.cc:2" };
            let found = targets(&[("a.cc", &text)], "f(1)");
            if found != [expected] {
                failures.push(format!("{head}: {body}: {found:?} != {expected}"));
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// Owners are known by their last name: `f` of `A::X` is no certain target in `B::X`.
#[test]
fn a_class_of_the_same_name_is_another_class() {
    let of = |class: &str, scope: &str| {
        format!(
            "struct Base {{ int f(int a) {{ return 2; }} }};\n\
             namespace {class} {{ struct X {{ int f(int a) {{ return 1; }} }}; }}\n\
             namespace {scope} {{ struct Y; struct X : Base {{ X& operator=(const X& o); }}; }}\n\
             namespace {scope} {{ X& X::operator=(const X& o) {{ CALL; return *this; }} }}\n"
        )
    };
    let same = "namespace A { struct X { int f(int a); X& operator=(const X& o); };\n\
                int X::f(int a) { return 1; }\n\
                X& X::operator=(const X& o) { CALL; return *this; } }\n";
    let mut failures = Vec::new();
    for call in ["f(1)", "this->f(1)"] {
        // The parser finds an error in the explicit call.
        let damaged = of("A", "B") + "void go(B::X& x) { x.operator=(x); }\n";
        for (text, certain) in [
            (of("A", "B"), false),
            (damaged, false),
            (same.to_string(), true),
        ] {
            let found = targets(&[("a.cc", &text.replace("CALL", call))], call);
            if found.iter().any(|t| t.ends_with('!')) != certain {
                failures.push(format!("{call}: {found:?}: {text}"));
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// Every call of `f` in `text`: who calls, and whether the target is certain.
fn callers_of_f(text: &str) -> Vec<(String, bool)> {
    let parsed = ParsedFile::parse("a.cc", text, Language::Cpp).unwrap();
    let files = std::collections::BTreeMap::from([("a.cc".to_string(), parsed)]);
    let graph = crate::call_graph::CallGraph::build(&files);
    let sites = graph.calls.values().flatten();
    let mut found: Vec<_> = sites
        .filter(|site| site.callee_name == "f")
        .map(|site| {
            let outcome = graph.resolve_call_site_full(site);
            let exact = |c: &crate::resolution::ResolvedCallee<'_>| {
                c.confidence == crate::resolution::ResolutionConfidence::Exact
            };
            (site.caller.name.clone(), outcome.resolved.iter().any(exact))
        })
        .collect();
    found.sort();
    found
}

/// A method of a class in the body is a function of its own, and the brake is for one caller.
#[test]
fn a_call_in_a_local_class_keeps_its_answer() {
    let f = "int f(int n) { return n; }\nnamespace N { int f(int n); }\n";
    let local = "struct L { int run(int v) { return f(v); } }; return L{}.run(n);";
    let row = |caller: &str, certain: bool| (caller.to_string(), certain);
    let within = |head: &str| callers_of_f(&format!("{f}struct X {{ {head} {{ {local} }} }};\n"));
    assert_eq!(within("int operator()(int n)"), [row("run", true)]);
    let outer = "int go(int n) { struct L { int operator()(int v) { return f(v); } }; return 0; }";
    let outer = callers_of_f(&format!("{f}{outer}\n"));
    assert_eq!(outer, [row("go", true), row("operator()", false)]);
}

/// What a signature names is not called by the function.
#[test]
fn a_signature_calls_nothing() {
    let rows = [
        "struct X { auto operator+(int a) -> decltype(f()) { BODY } };",
        "struct X { decltype(f()) operator-(int a) { BODY } };",
        "struct X { int operator()(int a = f()) { BODY } };",
        "struct X { int operator()(int a) noexcept(noexcept(f())) { BODY } };",
        "struct X { template <int N = sizeof(f())> int operator()(int a) { BODY } };",
        "template <class T> struct X { int operator()(int a) requires (f() > 0) { BODY } };",
        "struct X { ~X(); };\nX::~X() try { BODY } catch (...) {}",
        "struct X { ~X(); };\nX::~X() noexcept(noexcept(f())) { BODY }",
    ];
    for row in rows {
        let of = |body: &str| {
            let row = row.replace("BODY", body);
            callers_of_f(&format!("int f() {{ return 7; }}\n{row}\n")).len()
        };
        assert_eq!((of(""), of("f();")), (0, 1), "{row}");
    }
}

/// Such calls have no target, as before: the name alone does not say of which class it is.
#[test]
fn an_explicit_call_of_an_operator_or_destructor_has_no_target() {
    let text = "namespace N { struct A { ~A() {} }; }\n\
                namespace M { struct A { ~A(); int operator+(int n) { return n; } }; A::~A() {} }\n\
                void run(N::A* p, M::A& m) { p->~A(); p->A::~A(); m.operator+(1); done(); }\n\
                void done() {}\n";
    for call in ["p->~A()", "p->A::~A()", "m.operator+(1)"] {
        assert_eq!(targets(&[("a.cc", text)], call), [""; 0], "{call}");
    }
    assert_eq!(targets(&[("a.cc", text)], "done()"), ["a.cc:4!"]);
}

/// The contract: as in an ordinary method, or less certain. In each program C++ takes another
/// function than the certain one, and an ordinary method has the same answer (#1374).
#[test]
fn known_limit_a_rival_that_is_not_seen_is_missed_in_every_body() {
    let class = "struct X { int BODY { return CALL; } };\n";
    let cases: [(&str, &str, &str); 6] = [
        ("int f(long a) { return 1; }\n#define DECLARE(N) int N(int)\nDECLARE(f);\n", "f(1)", ""),
        ("int f(long a) { return 1; }\n#define JOIN(A, B) int A##B(int)\nJOIN(, f);\n", "f(1)", ""),
        ("struct f { int v; };\n", "f(2)", "int f(int a) { return 1; }\n"),
        ("template <class T> int f(T a) { return 1; }\ntemplate <class T> requires (sizeof(T) > 1) int f(T a);\n", "f(1)", ""),
        ("#define ARG long\nint f(ARG a) { return 1; }\n#undef ARG\n#define ARG int\nint f(ARG a);\n", "f(1)", ""),
        ("namespace R { struct S { static int f(int a) { return 1; } }; }\nstruct B { static int f(int a) { return 2; } };\nusing S = B;\n", "S::f(1)", ""),
    ];
    for (head, call, tail) in cases {
        let of = |body: &str| {
            let class = class.replace("BODY", body).replace("CALL", call);
            targets(&[("a.cc", &format!("{head}{class}{tail}"))], call)
        };
        let ordinary = of("go()");
        assert!(
            ordinary.iter().any(|t| t.ends_with('!')),
            "{head}: {ordinary:?}"
        );
        assert_eq!(of("operator()()"), ordinary, "{head}");
    }
}
