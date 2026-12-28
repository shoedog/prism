use super::{check, S};

#[test]
fn java_super_call_finds_local_and_member_types() {
    let local = "package a;\nclass Outer {\n  void make() {\n    class Base { int run() { return 1; } }\n    class Child extends Base { int run() { return super.run(); } }\n  }\n}\n";
    let local_after_use = "package a;\nclass Base { int run() { return 1; } }\nclass Outer {\n  void make() {\n    class Child extends Base { int run() { return super.run(); } }\n    class Base { int run() { return 2; } }\n  }\n}\n";
    let inherited = "package a;\nclass Outer extends Parent {\n  static class Child extends Base { int run() { return super.run(); } }\n}\nclass Parent {\n  static class Base { int run() { return 1; } }\n}\n";
    let qualified = "package a;\nclass Outer {\n  static class Base { int run() { return 1; } }\n}\nclass Child extends Outer.Base { int run() { return super.run(); } }\n";
    check(&[
        // The enclosing function also lists the call, at the weaker grade.
        ("local class", &[("src/a/Outer.java", local)], S, &["src/a/Outer.java:4", "src/a/Outer.java:4!"]),
        // A local class enters scope at its declaration.
        ("later local class", &[("src/a/Outer.java", local_after_use)], S, &["src/a/Outer.java:2", "src/a/Outer.java:2!"]),
        ("inherited member", &[("src/a/Outer.java", inherited)], S, &["src/a/Outer.java:6!"]),
        ("qualified member", &[("src/a/Outer.java", qualified)], S, &["src/a/Outer.java:3!"]),
        ("enum member", &[("src/a/Outer.java", &qualified.replace("class Outer {", "enum Outer { VALUE;"))], S, &["src/a/Outer.java:3!"]),
        ("record member", &[("src/a/Outer.java", &qualified.replace("class Outer {", "record Outer(int value) {"))], S, &["src/a/Outer.java:3!"]),
        // An unloaded parent could have a member type that hides the package type.
        ("unloaded enclosing base", &[("src/a/Outer.java", "package a;\nclass Outer extends Missing {\n  static class Child extends Base { int run() { return super.run(); } }\n}\nclass Base { int run() { return 1; } }\n")], S, &["src/a/Outer.java:5"]),
    ]);
}

#[test]
fn java_super_call_follows_single_and_on_demand_imports() {
    let outer = ("src/a/b/Outer.java", "package a.b;\npublic class Outer {\n  public static class Inner { protected int run() { return 1; } }\n  public static void Base() {}\n}\n");
    let inherited = (
        "src/a/b/Derived.java",
        "package a.b; public class Derived extends Outer {}\n",
    );
    let base = (
        "src/a/b/Base.java",
        "package a.b;\npublic class Base { protected int run() { return 1; } }\n",
    );
    let child = |import: &str, base: &str| {
        format!("package c;\n{import}\nclass Child extends {base} {{ int call() {{ return super.run(); }} }}\n")
    };
    let file = "src/c/Child.java";
    check(&[
        (
            "single member import",
            &[(file, &child("import a.b.Outer.Inner;", "Inner")), outer],
            S,
            &["src/a/b/Outer.java:3!"],
        ),
        (
            "static inherited type import",
            &[
                (file, &child("import static a.b.Derived.Inner;", "Inner")),
                inherited,
                outer,
            ],
            S,
            &["src/a/b/Outer.java:3!"],
        ),
        (
            "type import on demand",
            &[(file, &child("import a.b.Outer.*;", "Inner")), outer],
            S,
            &["src/a/b/Outer.java:3!"],
        ),
        (
            "static type import on demand",
            &[(file, &child("import static a.b.Outer.*;", "Inner")), outer],
            S,
            &["src/a/b/Outer.java:3!"],
        ),
        (
            "package import on demand",
            &[
                (file, &child("import java.util.*;\nimport a.b.*;", "Base")),
                base,
            ],
            S,
            &["src/a/b/Base.java:2!"],
        ),
        // The static method and the imported type are in different namespaces.
        (
            "unrelated static method import",
            &[
                (
                    file,
                    &child("import static a.b.Outer.Base;\nimport a.b.*;", "Base"),
                ),
                outer,
                base,
            ],
            S,
            &["src/a/b/Base.java:2!"],
        ),
    ]);
}

#[test]
fn java_super_call_stops_at_platform_or_unreadable_types() {
    let file = "src/a/Child.java";
    let interfaces = "package a;\ninterface I extends AutoCloseable, Missing {}\nclass Child implements I { int run() { return I.super.run(); } }\n";
    let child = "package a;\nclass Child extends a.Base { int call() { return super.run(); } }\n";
    let base = "package a;\nclass Base { int run() { return 1; } }\n";
    check(&[
        ("enum superclass", &[(file, "package a;\nenum E { VALUE; String label() { return super.toString(); } }\n")], "super.toString(", &[]),
        ("record superclass", &[(file, "package a;\nrecord R(int value) { Class<?> type() { return super.getClass(); } }\n")], "super.getClass(", &[]),
        ("non-super receiver", &[(file, "package a;\nclass Child { int run() { return 1; } int call(Child supervisor) { return supervisor.run(); } }\n")], "supervisor.run(", &["src/a/Child.java:2"]),
        ("anonymous interface has Object as its base", &[(file, "package a;\ninterface I {}\nclass Child { Object make() { return new I() { public String toString() { return super.toString(); } }; } }\n")], "super.toString(", &[]),
        ("platform default", &[(file, "package a;\nimport java.util.Iterator;\ninterface I extends Iterator<Object> {}\nabstract class Child implements I { void call() { I.super.remove(); } }\n")], "I.super.remove(", &[]),
        ("platform qualifier", &[(file, "package a;\nimport java.util.Iterator;\nabstract class Child implements Iterator<Object> { void call() { Iterator.super.remove(); } }\n")], "Iterator.super.remove(", &[]),
        ("unloaded qualifier", &[(file, "package a;\nclass Child implements Missing { int run() { return Missing.super.run(); } }\n")], "Missing.super.run(", &[]),
        ("unloaded superinterface", &[(file, interfaces)], "I.super.run(", &[]),
        ("ambiguous source roots", &[(file, child), ("one/a/Base.java", base), ("two/a/Base.java", base)], S, &["one/a/Base.java:2", "two/a/Base.java:2"]),
        // An abstract redeclaration blocks the concrete implementation above it.
        ("abstract redeclaration", &[(file, "package a;\nclass Root { int run() { return 1; } }\nabstract class Base extends Root { abstract int run(); }\nclass Child extends Base { int run() { return super.run(); } }\n")], S, &[]),
        ("different abstract overload", &[(file, "package a;\nclass Root { int run(String s) { return 1; } }\nabstract class Base extends Root { abstract int run(int x); }\nabstract class Child extends Base { int call() { return super.run(\"s\"); } }\n")], S, &["src/a/Child.java:2!"]),
        // `add(E..)` hands on its array: not the abstract method that takes one element.
        ("variadic beside an abstract overload", &[(file, "package a;\nabstract class Base<E> {\n  abstract void run(E e);\n  void run(E... es) {}\n}\nclass Child<E> extends Base<E> {\n  void run(E e) {}\n  void run(E... es) { super.run(es); }\n}\n")], S, &["src/a/Child.java:4!"]),
        ("native declaration", &[(file, "package a;\nclass Base { native int run(); }\nclass Child extends Base { int run() { return super.run(); } }\n")], S, &["src/a/Child.java:2!"]),
    ]);
}

#[test]
fn java_super_call_keeps_uncertainty_from_an_incomplete_hierarchy() {
    let file = "src/a/Child.java";
    check(&[
        // A parent from another source root could have a member that hides Base.
        ("uncertain inherited member", &[(file, "package a;\nclass Outer extends Parent {\n  static class Child extends Base { int run() { return super.run(); } }\n}\nclass Base { int run() { return 1; } }\n"), ("other/a/Parent.java", "package a; public class Parent {}\n")], S, &["src/a/Child.java:5"]),
        ("platform member interface", &[(file, "package a;\nabstract class Mid implements Iterable<Object>, Thread.UncaughtExceptionHandler {}\nabstract class Child extends Mid { void call() { super.forEach(x -> {}); } }\n")], "super.forEach(", &[]),
        // The unloaded interface supplies run(String).
        ("unloaded interface beside a default", &[(file, "package a;\ninterface J { default int run(int x) { return x; } }\ninterface I extends J, Missing {}\nclass Child implements I { int call() { return I.super.run(\"s\"); } }\n")], "I.super.run(", &[]),
        ("unloaded interface above a class with a default", &[(file, "package a;\ninterface J { default int run(int x) { return x; } }\nclass Parent implements Missing {}\nclass Mid extends Parent implements J {}\nclass Child extends Mid { int call() { return super.run(\"s\"); } }\n")], S, &[]),
        // The unloaded parent supplies Middle and its nested Base.
        ("unloaded part of a qualified name", &[(file, "package a;\nclass Outer extends dep.Parent {}\nclass Child extends a.Outer.Middle.Base { int run() { return super.run(); } }\n")], S, &[]),
        ("primitive in unfinished superclass clause", &[(file, "package a;\nclass Child extends int { void run() { super.run(); } }\n")], S, &[]),
    ]);
}

#[test]
fn java_super_call_bounds_long_hierarchies() {
    use std::fmt::Write;

    let file = "src/a/Child.java";
    let mut classes = String::from("package a;\nclass C0 {}\n");
    let mut interfaces = String::from("package a;\ninterface I0 extends Iterable<Object> {}\n");
    for n in 1..=34 {
        writeln!(classes, "class C{n} extends a.C{} {{}}", n - 1).unwrap();
        writeln!(interfaces, "interface I{n} extends a.I{} {{}}", n - 1).unwrap();
    }
    let inherited = format!(
        "{classes}class Child extends C34 {{ String label() {{ return super.toString(); }} }}"
    );
    let member = format!("{classes}class Outer extends C34 {{\n  static class Child extends Base {{ String label() {{ return super.toString(); }} }}\n}}\nclass Base {{}}");
    interfaces.push_str(
        "abstract class Child implements I34 { void call() { I34.super.forEach(x -> {}); } }",
    );
    check(&[
        (
            "long superclass chain",
            &[(file, &inherited)],
            "super.toString(",
            &[],
        ),
        (
            "member lookup across a long superclass chain",
            &[(file, &member)],
            "super.toString(",
            &[],
        ),
        (
            "long superinterface chain",
            &[(file, &interfaces)],
            "I34.super.forEach(",
            &[],
        ),
    ]);
}
