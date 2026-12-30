use super::is_cpp;
use crate::languages::Language;

fn wrong(expected: bool, texts: &[&'static str]) -> Vec<&'static str> {
    let texts = texts.iter().copied();
    texts.filter(|text| is_cpp(text) != expected).collect()
}

#[test]
fn cpp_constructs_make_a_header_cpp() {
    let none: [&str; 0] = [];
    assert_eq!(
        wrong(
            true,
            &[
                "namespace a { int f(); }",
                "namespace {\nint f();\n}",
                "namespace a::b { }",
                "inline namespace v1 { }",
                "namespace [[deprecated]] a { }",
                "class X { int a; };",
                "class X final : public B<int, 2>, C { };",
                "class EXPORT X { };",
                "class EXPORT(1) X : B { };",
                "class __declspec(dllexport) X { };",
                "class __attribute__((packed)) X { };",
                "class N::X { };",
                "template <typename T> T f(T a);",
                "template <class T, int N> struct A;",
                "template <> struct A<int> { };",
                "template <int N> void f();",
                "INLINE template <typename T> void f();",
                "template <std::size_t N> struct A;",
                "template <std::integral T> int f(T a);",
                "template <int* P> int f();",
                "template <int> struct A;",
                "template <int... N> struct A;",
                "namespace a VISIBLE(1) { }",
                "struct EXPORT(1) S { int f() { return 1; } };",
                "struct S { decltype(v) f() { return v; } };",
                "struct S { explicit(false) S(int a) { } };",
                "struct S { struct S *next() { return a; } struct S *a; };",
                "typedef class { int a; } T;",
                "#if A\nstruct S {\n int a;\n#else\nstruct S {\n#endif\n int f() { return 1; }\n};",
                // An example in `#if 0` says what the header is for.
                "#if 0\nclass X { };\n#endif\n#define TEST(a) class a",
                "struct S { int f(int a) { return a; } };",
                "struct S { int a; S() : a(1) { } };",
                "struct S { S() : a{1} { } int a; };",
                "struct S { ~S() { } };",
                "union U { int a; int f() const { return a; } };",
                "struct S : B { bool operator==(S a) { return 1; } };",
                "typedef struct { int a; int f() { return a; } } T;",
                "struct EXPORT S { virtual void f() { } };",
                // Other conditions hide nothing.
                "#if FEATURE\nnamespace a { }\n#endif",
                "#ifdef _WIN32\n#else\nclass X { };\n#endif",
                "#ifndef A_H\n#define A_H\nnamespace a { }\n#endif",
                "#if __cplusplus < 201103L\n#error old\n#endif\nnamespace a { }",
                "#ifdef __cplusplus\n#define V 1\n#endif\n#if W\nnamespace a { }\n#endif",
                "#error don't\nnamespace a { }",
                "const char* s = R\"x(\" )x\"; namespace a { }",
                "int a = 1'000; class X { };",
                "// a \\\n class Y {\nclass X { };",
            ]
        ),
        none
    );
}

#[test]
fn undecided_stays_c() {
    let none: [&str; 0] = [];
    assert_eq!(
        wrong(
            false,
            &[
                "int f(int a);",
                "",
                // Words of C++ that are names in C.
                "typedef int using;\nusing value;\nint f(int x) {\n if (x) goto private;\n return value;\nprivate: return x;\n}",
                "struct class { int a; };",
                "enum class { A };",
                "struct namespace { int a; };",
                "typedef int class; class x; class f(int a) { return a; }",
                "int template; int g(int a) { return template < a; }",
                "int g(int a) { return x->template < a && b > (c); }",
                "struct s { int class; int namespace; };",
                "struct s a = { .class = { 1 }, .namespace = { 2 } };",
                "int a = 1; using namespace std;",
                "public: int a;",
                "int a = b::c;",
                "class X;",
                "namespace a = b;",
                "extern \"C\" { int f(); }",
                // A struct of C.
                "struct s { int (*f)(int); void (*g)(void); };",
                "struct s { int a; struct { int b; } c; union { int d; }; };",
                "struct s { struct t { int a; } (*f)(int); };",
                "struct s { MACRO(x) { int a; } y; };",
                "struct s { struct __attribute__((packed)) { int a; } b; };",
                "struct s { enum { A = F(1), B } e; };",
                "struct s f(int a) { if (a) { g(a); } else if (a) { h(); } }",
                "struct s f(int a) MACRO { if (a) { g(a); } else if (a) { h(); } }",
                "struct s *f(struct t *a) { while (a) { g(a); } }",
                "struct s a = { f(1), { 2 } };",
                "typedef struct s { int a; } s; static inline int f(s a) { return a.a; }",
                "struct s { struct t PACKED(4) { int a; } b; };",
                "struct s { struct PACKED(4) { int a; } b; };",
                "int g(int template, int class) { return template < class; }",
                "int g(int template, struct r typename) { return template < typename.n; }",
                // Each branch opens the struct, one `}` closes it.
                "#ifdef _MSC_VER\nstruct s {\n#else\nstruct __attribute__((packed)) s {\n#endif\n int a;\n};\nstatic inline int f(const struct s *a) { return a->a; }",
                "#if A\nstruct s {\n long a;\n#elif B\nstruct s {\n int a;\n#else\nstruct s {\n#endif\n int b;\n};\nstatic inline int f(struct s *a) { return a->b; }",
                "union u {\n#if LITTLE\n struct { int a; int b;\n#else\n struct { int b; int a;\n#endif\n } c;\n};\nstatic inline int f(union u *a) { return a->c.a; }",
                // Comments, literals, attributes, directives.
                "// class X { };\n/* namespace a { } */ int a;",
                "// \\\nclass X { };",
                "const char *s = \"class X { };\";",
                "const char *s = \"\\\"class X { };\";",
                "const char *s = \"a\\\nclass X { };\";",
                "const char *s = R\"(\nclass X { };\n)\";",
                "const char *s = u8R\"a(\n)\" class X { };\n)a\";",
                "[[gnu::always_inline]] int f(void);",
                "[[clang::annotate(\"x\", class X { })]] int f(void);",
                "#define F class X { };\nint a;",
                "#define F \\\n class X { };\nint a;",
                "@class X;\n@interface Y : NSObject {\n int a;\n}\n- (void)namespace:(int)a;\n@end",
                "@protocol P <Q>\n@property (class) int a;\n@end",
                // What only a C++ compiler reads.
                "#ifdef __cplusplus\nclass X { };\n#endif",
                "#if defined(__cplusplus) && !defined(Y)\nnamespace a { }\n#endif",
                "#ifndef __cplusplus\nint a;\n#else\nclass X { };\n#endif",
                "#if A\nint a;\n#elif defined(__cplusplus) && !defined(B)\nclass X { private: int a; };\n#else\nint b;\n#endif",
                "#ifdef __cplusplus\n#if A\nclass X { };\n#endif\n#endif",
                "#ifdef __cplus\\\nplus\nclass X { };\n#endif",
                "#if defined(__cplusplus) && __cplusplus >= 201103L\n#define USES_CXX 1\n#else\n#define USES_CXX 0\n#endif\n#if USES_CXX\nnamespace os { }\n#endif",
                "#define CXX defined(__cplusplus)\n#if CXX\nnamespace os { }\n#endif",
                "#ifdef __cplusplus\n#define A 1\n#endif\n#ifdef A\n#define B 1\n#endif\n#if B\nclass X { };\n#endif",
                "#define HAVE_CPP ABI_CPP\n#ifdef __cplusplus\n#define ABI_CPP 1\n#else\n#define ABI_CPP 0\n#endif\n#if HAVE_CPP\nclass X { };\n#endif",
                // Text that does not add up.
                "/* class X { };",
                "#if A\nclass X { };",
                "class X { };\n#endif",
                "const char *s = \"a\nclass X { };",
                "const char *s = R\"(class X { };",
            ]
        ),
        none
    );
}

#[test]
fn only_h_files_ask_for_the_text() {
    let class = "class X { };";
    for (path, language) in [
        ("a/x.h", Some(Language::Cpp)),
        ("x.c", Some(Language::C)),
        ("x.cc", Some(Language::Cpp)),
        ("x.hpp", Some(Language::Cpp)),
        ("x.py", Some(Language::Python)),
        ("x.H", Language::from_path("x.H")),
        ("x.txt", None),
        ("h", Language::from_path("h")),
    ] {
        assert_eq!(Language::detect(path, class), language, "{path}");
    }
    assert_eq!(Language::detect("x.h", "int a;"), Some(Language::C));
    assert_eq!(Language::detect("x.hpp", "int a;"), Some(Language::Cpp));
}

#[test]
fn cpp_header_alignment_and_cpp_conditions() {
    let plain = [
        "struct s { const _Alignas(64) struct { int a; } b; };",
        "struct s { const __attribute__((aligned(64))) struct inner { int a; } b; };",
        "struct s { const alignas(64) union inner { int a; } b; };",
        "#define ALIGN(x) _Alignas(x)\nstruct s { const ALIGN(64) struct { int a; } b; };",
        "typedef int namespace; static inline namespace f(int a) { return a; }",
        "%:ifdef __cplusplus\nnamespace n {}\n%:endif",
        "#define JOIN(a, b) a %:%: b\n%:if __cpp_constexpr\nclass X {};\n%:endif",
        "#if A\nint a;\n#elif defined(__GNUG__)\nclass X {};\n#endif",
        "#if __has_feature(cxx_constexpr)\nnamespace n {}\n#endif",
        "#define CXX __has_extension(cxx_constexpr)\n#if CXX\nclass X {};\n#endif",
    ];
    let cpp = [
        "struct s { const int f(int a) { return a; } };",
        "struct s { struct inner *f(int a) { return 0; } };",
        "#define API(n)\nstruct Value; struct S { const API(64) struct Value *get() { return nullptr; } };",
        "namespace n VISIBLE(1) {}",
        "#if __has_feature(address_sanitizer)\nclass X {};\n#endif",
        "#if cxx_constexpr\nclass X {};\n#endif",
        "%:%:define A class X {};\n",
    ];
    assert_eq!((wrong(false, &plain), wrong(true, &cpp)), (vec![], vec![]));
}
