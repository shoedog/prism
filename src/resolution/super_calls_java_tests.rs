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
    let app = ("app/Child.java", "package app;\nimport java.util.*;\nimport internal.*;\nclass Child extends Date {\n  long go() { super.setTime(42L); return super.getTime(); }\n  public static void main(String[] args) { System.out.println(new Child().go()); }\n}");
    let date = "package internal;\nclass Date {\n  public void setTime(long value) {}\n  public long getTime() { return -1L; }\n}";
    let marker = (
        "internal/Marker.java",
        "package internal; public class Marker {}",
    );
    let single = app.1.replace("import internal.*;", "import internal.Date;");
    let public = date.replace("class Date", "public class Date");
    let wildcard_control = app.1.replace("import java.util.*;\n", "");
    let nested = app
        .1
        .replace("import internal.*;", "import internal.Holder.*;");
    let nested_control = nested.replace("import java.util.*;\n", "");
    let holder = |outer: &str, date: &str| {
        format!("package internal;\n{outer} Holder {{\n  {date} class Date {{ public long getTime() {{ return -1L; }} }}\n}}")
    };
    let hidden =
        ["static", "private static", "protected static"].map(|date| holder("public class", date));
    let hidden_outer = holder("class", "public static");
    let public_nested = holder("public class", "public static");
    let of_interface = holder("public interface", "static");
    let inside = |holder| [(app.0, nested.as_str()), ("internal/Holder.java", holder)];
    let seen = |holder| {
        [
            (app.0, nested_control.as_str()),
            ("internal/Holder.java", holder),
        ]
    };
    check(&[
        (
            "package-private nested type",
            &inside(&hidden[0]),
            "super.getTime(",
            &["internal/Holder.java:3"],
        ),
        (
            "private nested type",
            &inside(&hidden[1]),
            "super.getTime(",
            &["internal/Holder.java:3"],
        ),
        (
            "protected nested type",
            &inside(&hidden[2]),
            "super.getTime(",
            &["internal/Holder.java:3"],
        ),
        (
            "nested type of a hidden class",
            &inside(&hidden_outer),
            "super.getTime(",
            &["internal/Holder.java:3"],
        ),
        (
            "public nested type",
            &seen(&public_nested),
            "super.getTime(",
            &["internal/Holder.java:3!"],
        ),
        (
            "nested type of an interface",
            &seen(&of_interface),
            "super.getTime(",
            &["internal/Holder.java:3!"],
        ),
        (
            "wildcard hides package-private Date for singleton proof",
            &[app, ("internal/Date.java", date), marker],
            "super.setTime(",
            &["internal/Date.java:3"],
        ),
        (
            "public Date for singleton proof",
            &[(app.0, &wildcard_control), ("internal/Date.java", &public)],
            "super.setTime(",
            &["internal/Date.java:3!"],
        ),
        (
            "wildcard hides package-private Date for zero-argument proof",
            &[app, ("internal/Date.java", date), marker],
            "super.getTime(",
            &["internal/Date.java:4"],
        ),
        (
            "public Date for zero-argument proof",
            &[(app.0, &wildcard_control), ("internal/Date.java", &public)],
            "super.getTime(",
            &["internal/Date.java:4!"],
        ),
        (
            "inaccessible single import",
            &[(app.0, &single), ("internal/Date.java", date)],
            "super.getTime(",
            &["internal/Date.java:4"],
        ),
        (
            "public single import",
            &[(app.0, &single), ("internal/Date.java", &public)],
            "super.getTime(",
            &["internal/Date.java:4!"],
        ),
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
        ("different abstract overload", &[(file, "package a;\nclass Root { int run(String s) { return 1; } }\nabstract class Base extends Root { abstract int run(int x); }\nabstract class Child extends Base { int call() { return super.run(\"s\"); } }\n")], S, &["src/a/Child.java:2"]),
        // Forwarding alone cannot certify a variadic target.
        ("variadic beside an abstract overload", &[(file, "package a;\nabstract class Base<E> {\n  abstract void run(E e);\n  void run(E... es) {}\n}\nclass Child<E> extends Base<E> {\n  void run(E e) {}\n  void run(E... es) { super.run(es); }\n}\n")], S, &["src/a/Child.java:4"]),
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
        ("unloaded interface beside a default", &[(file, "package a;\ninterface J { default int run(int x) { return x; } }\ninterface I extends J, Missing {}\nclass Child implements I { int call() { return I.super.run(\"s\"); } }\n")], "I.super.run(", &["src/a/Child.java:2"]),
        ("unloaded interface above a class with a default", &[(file, "package a;\ninterface J { default int run(int x) { return x; } }\nclass Parent implements Missing {}\nclass Mid extends Parent implements J {}\nclass Child extends Mid { int call() { return super.run(\"s\"); } }\n")], S, &["src/a/Child.java:2"]),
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

#[test]
fn java_super_call_review_overloads() {
    let zero = r#"class Base {
  <T extends Number> T read() { System.out.println("fixed"); return null; }
  <T> T read(Object... options) { System.out.println("varargs"); return null; }
}
class Child extends Base {
  String relay() { return super.<String>read(); }
  public static void main(String[] args) { new Child().relay(); }
}"#;
    let zero_control = zero.replace(
        "String relay() { return super.<String>",
        "Number relay() { return super.",
    );
    let forwarding = r#"class Base {
  <T extends Number> T decode(String text) { System.out.println("string"); return null; }
  <T> T decode(CharSequence text) { System.out.println("sequence"); return null; }
}
class Child extends Base {
  String relay(String text) { return super.<String>decode(text); }
  public static void main(String[] args) { new Child().relay("42"); }
}"#;
    let forward_control = forwarding.replace(
        "String relay(String text) { return super.<String>",
        "Number relay(String text) { return super.",
    );
    let singleton = r#"class Base {
  <T> T decode(CharSequence text) { System.out.println("sequence"); return null; }
}
class Child extends Base {
  String relay(String text) { return super.<String>decode("42"); }
  public static void main(String[] args) { new Child().relay("42"); }
}"#;
    check(&[
        (
            "explicit type arguments with no value arguments",
            &[("Case.java", zero)],
            "super.<String>read(",
            &["Case.java:2", "Case.java:3"],
        ),
        (
            "ordinary call with no arguments",
            &[("Case.java", &zero_control)],
            "super.read(",
            &["Case.java:2!"],
        ),
        (
            "explicit type arguments with forwarding",
            &[("Case.java", forwarding)],
            "super.<String>decode(",
            &["Case.java:2", "Case.java:3"],
        ),
        (
            "ordinary call with forwarding",
            &[("Case.java", &forward_control)],
            "super.decode(",
            &["Case.java:2!"],
        ),
        (
            "explicit type arguments with one candidate",
            &[("Case.java", singleton)],
            "super.<String>decode(",
            &["Case.java:2!"],
        ),
        (
            "java-array",
            &[(
                "p/Case.java",
                r#"package p;
class Base {
  int m(String arg) { return 1; }
  int m(String[] arg) { return 2; }
}
class Child extends Base {
  int go(String arg[]) { return super.m(arg); }
}
"#,
            )],
            "super.m(",
            &["p/Case.java:4!"],
        ),
        (
            "java-token",
            &[(
                "p/Case.java",
                r#"package p;
class Base {
  static class Token {}
  int m(Token arg) { return 1; }
  int m(Object arg) { return 2; }
}
class Child extends Base {
  static class Token {}
  int go(Token arg) { return super.m(arg); }
}
"#,
            )],
            "super.m(",
            &["p/Case.java:4", "p/Case.java:5"],
        ),
        (
            "java-generic-bridge",
            &[(
                "p/Case.java",
                r#"package p;
class Base<T> {
  int m(T arg) { return 1; }
  int m(Number arg) { return 2; }
}
class Child<T extends Number> extends Base<String> {
  int go(T arg) { return super.m(arg); }
}
"#,
            )],
            "super.m(",
            &["p/Case.java:3", "p/Case.java:4"],
        ),
        (
            "java-boxing",
            &[(
                "p/Case.java",
                r#"package p;
class A {
  int m(long arg) { return 1; }
}
class B extends A {
  int m(Integer arg) { return 2; }
}
class Child extends B {
  int go(int arg) { return super.m(arg); }
}
"#,
            )],
            "super.m(",
            &["p/Case.java:3", "p/Case.java:6"],
        ),
        (
            "java-varargs-phase",
            &[(
                "p/Case.java",
                r#"package p;
class Base {
  int m(Object arg) { return 1; }
}
class Mid extends Base {
  int m(String... arg) { return 2; }
}
class Child extends Mid {
  int go(String arg) { return super.m(arg); }
}
"#,
            )],
            "super.m(",
            &["p/Case.java:3", "p/Case.java:6"],
        ),
        (
            "java-default-class",
            &[(
                "p/Case.java",
                r#"package p;
interface I {
  default int m(String arg) { return 1; }
}
class Base implements I {
  int m(Integer arg) { return 2; }
}
class Child extends Base {
  int go(String arg) { return super.m(arg); }
}
"#,
            )],
            "super.m(",
            &["p/Case.java:3", "p/Case.java:6"],
        ),
        (
            "java-default-interface",
            &[(
                "p/Case.java",
                r#"package p;
interface A {
  default int m(String arg) { return 1; }
}
interface B extends A {
  default int m(Integer arg) { return 2; }
}
class Child implements B {
  int go(String arg) { return B.super.m(arg); }
}
"#,
            )],
            "B.super.m(",
            &["p/Case.java:3", "p/Case.java:6"],
        ),
        (
            "java-interface-specificity",
            &[(
                "p/Case.java",
                r#"package p;
interface A {
  default int m() { return 1; }
}
interface B extends A {
  default int m() { return 2; }
}
interface C extends A, B {}
class Child implements C {
  int go() { return C.super.m(); }
}
"#,
            )],
            "C.super.m(",
            &["p/Case.java:6!"],
        ),
        (
            "java-default-object",
            &[(
                "p/Case.java",
                r#"package p;
interface I {
  default int m() { return 1; }
}
class Base extends Object implements I {}
class Child extends Base {
  int go() { return super.m(); }
}
"#,
            )],
            "super.m(",
            &["p/Case.java:3!"],
        ),
        (
            "java-default-object-name",
            &[(
                "p/Case.java",
                r#"package p;
interface I {
  default int toString(int i) { return i; }
}
class Base implements I {}
class Child extends Base {
  int go() { return super.toString(1); }
}
"#,
            )],
            "super.toString(",
            &["p/Case.java:3!"],
        ),
        (
            "java-private-same-file",
            &[(
                "p/Case.java",
                r#"package p;
class Grand {
  int m(Object arg) { return 1; }
}
class Base extends Grand {
  private int m(String arg) { return 2; }
}
class Child extends Base {
  int go(String arg) { return super.m(arg); }
}
"#,
            )],
            "super.m(",
            &["p/Case.java:3!"],
        ),
        (
            "java-package-access",
            &[
                (
                    "p/Case.java",
                    r#"package p;
class Child extends q.Base {
  int go(String arg) { return super.m(arg); }
}
"#,
                ),
                (
                    "q/Base.java",
                    r#"package q;
public class Base extends Grand {
  int m(String arg) { return 1; }
}
"#,
                ),
                (
                    "q/Grand.java",
                    r#"package q;
public class Grand {
  protected int m(Object arg) { return 2; }
}
"#,
                ),
            ],
            "super.m(",
            &["q/Grand.java:3!"],
        ),
        (
            "java-local-switch",
            &[(
                "p/Case.java",
                r#"package p;
class Base {
  int m() { return 1; }
}
class Outer {
  int go(int flag) {
    switch (flag) {
      case 0:
        class Base { int m() { return 2; } }
        class Child extends Base {
          int m() { return super.m(); }
        }
        return new Child().m();
      default: return 0;
    }
  }
}
"#,
            )],
            "super.m(",
            &["p/Case.java:9", "p/Case.java:9!"],
        ),
    ]);
}

#[test]
fn java_super_call_review_qualified_cycle() {
    check(&[(
        "java-qualified-cycle",
        &[(
            "p/Case.java",
            r#"package p;
class Loop extends p.Loop.Missing {}
class Child extends p.Loop.Missing {
  int go() { return super.m(); }
}
"#,
        )],
        "super.m(",
        &[],
    )]);
}

#[test]
fn java_super_call_review_diamond() {
    use std::fmt::Write;
    let mut source = String::new();
    for i in 0..30 {
        for side in ["L", "R"] {
            let next = i + 1;
            writeln!(source, "interface {side}{i} extends L{next}, R{next} {{}}").unwrap();
        }
    }
    source.push_str("interface L30 {}\ninterface R30 {}\n");
    let default = format!("{source}interface Good {{ default int m() {{ return 1; }} }}\ninterface Root extends L0, Good {{}}\nclass Child implements Root {{ int go() {{ return Root.super.m(); }} }}");
    let member = format!("{source}class Base {{ int m() {{ return 1; }} }}\nclass Outer implements L0 {{ static class Child extends Base {{ int go() {{ return super.m(); }} }} }}");
    let overrides = (0..30).flat_map(|i| ["L", "R"].map(move |side| {
        let next = i + 1;
        format!("interface {side}{i} extends L{next}, R{next} {{ default int m() {{ return 1; }} }}\n")
    })).collect::<String>()
        + "interface L30 {}\ninterface R30 {}\ninterface Root extends L0, R0 { default int m() { return 2; } }\nclass Child implements Root { int go() { return Root.super.m(); } }";
    check(&[
        (
            "overrides through a diamond",
            &[("Case.java", &overrides)],
            "Root.super.m(",
            &["Case.java:63!"],
        ),
        (
            "default diamond",
            &[("Case.java", &default)],
            "Root.super.m(",
            &["Case.java:63!"],
        ),
        (
            "member diamond",
            &[("Case.java", &member)],
            "super.m(",
            &["Case.java:63!"],
        ),
    ]);
}

#[test]
fn java_super_call_review_partial_proof() {
    check(&[
        ("unread ancestor and forwarded primitive", &[("Case.java", "class Base extends Missing { void m(int x) {} }\nclass Child extends Base { void go(int x) { super.m(x); } }")],
            "super.m(", &["Case.java:1!"]),
        ("unread qualified ancestor", &[("Case.java", "class Outer {}\nclass Base extends Outer.Missing { void m(int x) {} }\nclass Child extends Base { void go() { super.m(1); } }")],
            "super.m(", &["Case.java:2"]),
        ("unread ancestor and argument expression", &[("Case.java", "class Base extends Missing { void m(int x) {} }\nclass Child extends Base { void go() { super.m(1); } }")],
            "super.m(", &["Case.java:1"]),
        ("platform ancestor and forwarded type parameter", &[("Case.java", "class Base<E> extends java.util.ArrayList<E> {\n  void m(int x) {}\n  void m(E x) {}\n}\nclass Child<E> extends Base<E> { void go(E x) { super.m(x); } }")],
            "super.m(", &["Case.java:3!"]),
        ("platform ancestor and argument expression", &[("Case.java", "class Base extends java.util.ArrayList<String> { void m(int x) {} }\nclass Child extends Base { void go() { super.m(1); } }")],
            "super.m(", &["Case.java:1"]),
        ("abstract redeclaration with unread ancestor", &[("Case.java", "abstract class Parent extends Missing { void m(int x) {} }\nabstract class Base extends Parent { abstract void m(int x); }\nabstract class Child extends Base { void go() { super.m(1); } }")],
            "super.m(", &[]),
        ("private method inside its top-level type", &[("Case.java", "class Outer {\n  static class Base { private void m() {} }\n  static class Child extends Base { void go() { super.m(); } }\n}")],
            "super.m(", &["Case.java:2!"]),
    ]);
}

/// Shapes of guava. Each has one proof that the platform or another file can not take away.
#[test]
fn java_super_call_keeps_what_is_proved_beside_the_platform() {
    let file = "src/a/Child.java";
    let base = |imports: &str| {
        format!("package a;\n{imports}\nabstract class Base<E> extends AbstractCollection<E> {{\n  int run(Iterable<? extends E> es, List<String> x) {{ return 1; }}\n  int run(E e, String s) {{ return 2; }}\n}}\n")
    };
    let child = "package a;\nimport java.util.List;\nabstract class Child<E> extends Base<E> {\n  int run(Iterable<? extends E> es, List<String> x) { return super.run(es, x); }\n}\n";
    let same =
        base("import java.util.AbstractCollection; import java.util.List; import java.util.Set;");
    let other = base("import java.util.AbstractCollection; import dep.List;");
    let on_demand = base("import java.util.*;");
    check(&[
        // Without arguments no overload competes, whatever the platform has.
        ("no arguments below a platform class", &[(file, "package a;\nimport java.util.AbstractCollection;\nabstract class Base<E> extends AbstractCollection<E> { int run() { return 1; } }\nabstract class Mid<E> extends Base<E> { int run() { return 2; } }\nabstract class Child<E> extends Mid<E> { int run() { return super.run(); } }\n")], S, &["src/a/Child.java:4!"]),
        ("a member of a class below a platform class", &[(file, "package a;\nimport java.util.AbstractCollection; import java.util.Map;\nabstract class Outer<E> extends AbstractCollection<E> implements Map<E, E> {\n  static class Child extends Base { int run(int x) { return super.run(1); } }\n}\nclass Base { int run(int x) { return 1; } }\n")], S, &["src/a/Child.java:6!"]),
        // `Entry` can be the one of `Map`.
        ("a name that the platform passes on", &[(file, "package a;\nimport java.util.Map;\nabstract class Outer<E> implements Map<E, E> {\n  static class Child extends Entry { int run() { return super.run(); } }\n}\nclass Entry { int run() { return 1; } }\n")], S, &["src/a/Child.java:6"]),
        ("types of two files with other imports beside", &[(file, child), ("src/a/Base.java", &same)], S, &["src/a/Base.java:4!"]),
        ("the same name from another package", &[(file, child), ("src/a/Base.java", &other)], S, &["src/a/Base.java:4", "src/a/Base.java:5"]),
        ("an import on demand", &[(file, child), ("src/a/Base.java", &on_demand)], S, &["src/a/Base.java:4", "src/a/Base.java:5"]),
        ("a class that implements a platform interface", &[(file, "package a;\nimport java.util.Map;\nabstract class Base<K, V> implements Map<K, V> { public V put(K k, V v) { return null; } }\nabstract class Child<K, V> extends Base<K, V> { V add(K k) { return super.put(k, null); } }\n")], "super.put(", &["src/a/Child.java:3"]),
        ("a default beside a platform interface", &[(file, "package a;\ninterface I extends Iterable<Object> { default int run(int x) { return 1; } }\nclass Child implements I { int call() { return I.super.run(1); } }\n")], "I.super.run(", &["src/a/Child.java:2"]),
        ("an error in the body of another method", &[(file, "package a;\nclass Base {\n  int run(int x) { return 1; }\n  void broken() { int = ; }\n}\nclass Child extends Base { int run(int x) { return super.run(1); } }\n")], S, &["src/a/Child.java:3!"]),
        ("an error among the members", &[(file, "package a;\nclass Base {\n  int run(int x) { return 1; }\n  int broken(int, ) { return 1; }\n}\nclass Child extends Base { int run(int x) { return super.run(1); } }\n")], S, &["src/a/Child.java:3"]),
    ]);
}

#[test]
fn java_super_call_fold_fixed_forwarding() {
    let source = "class Base {\n  void m(Object x) {}\n  void m(String... xs) {}\n}\nclass Child extends Base { void go(String[] xs) { super.m(xs); } }";
    let control = source.replace("String... xs", "String[] xs");
    check(&[
        (
            "varargs target",
            &[("Case.java", source)],
            "super.m(",
            &["Case.java:2", "Case.java:3"],
        ),
        (
            "fixed target",
            &[("Case.java", &control)],
            "super.m(",
            &["Case.java:3!"],
        ),
    ]);
}

#[test]
fn java_super_call_fold_platform_overload() {
    let source = "import java.util.Iterator;\nabstract class Base implements Iterator<String> {\n  public void remove(Object... xs) {}\n}\nabstract class Child extends Base { void go() { super.remove(); } }";
    let control = source.replace("Object... xs", "");
    check(&[
        (
            "unread default",
            &[("Case.java", source)],
            "super.remove(",
            &["Case.java:3"],
        ),
        (
            "nearest zero-parameter method",
            &[("Case.java", &control)],
            "super.remove(",
            &["Case.java:3!"],
        ),
    ]);
}

#[test]
fn java_super_call_fold_nearer_spelling() {
    let source = "class A { void m(String x) {} }\nclass B extends A { void m(java.lang.String x) {} }\nclass Child extends B { void go(String x) { super.m(x); } }";
    let control = source.replace("m(java.lang.String x)", "m(int x, int y)");
    check(&[
        (
            "possible override",
            &[("Case.java", source)],
            "super.m(",
            &["Case.java:1", "Case.java:2"],
        ),
        (
            "different arity",
            &[("Case.java", &control)],
            "super.m(",
            &["Case.java:1!"],
        ),
    ]);
}

#[test]
fn java_super_call_fold_member_types() {
    let platform = "import java.awt.geom.Point2D;\nabstract class Outer extends Point2D {\n  static class Child extends Double { double go() { return super.getX(); } }\n}\nclass Double { double getX() { return 1; } }";
    let empty = platform.replace("extends Point2D", "implements java.io.Serializable");
    let hidden = "class Hidden { private static class Base { void m() {} } }\nclass Outer extends Hidden { static class Child extends Base { void go() { super.m(); } } }\nclass Base { void m() {} }";
    let inherited = hidden.replace("private static", "protected static");
    let loader = "import java.net.URLClassLoader;\nimport org.lib.TestCase;\nclass Outer extends TestCase {\n  static class Child extends URLClassLoader { Class<?> go(String name) { return super.loadClass(name); } }\n}";
    let other = "class Other { Class<?> loadClass(String name) { return null; } }";
    let child = ("p/Case.java", "package p; class Outer extends q.Hidden { static class Child extends Base { void go() { super.m(); } } }\nclass Base { void m() {} }");
    let package = (
        "q/Hidden.java",
        "package q; public class Hidden { static class Base { public void m() {} } }",
    );
    let future = r#"class State {}
class Base {
  String choose(State value) { return "local"; }
  String choose(Object value) { return "object"; }
}
abstract class Outer implements java.util.concurrent.Future<String> {
  static class Child extends Base {
    String relay(State value) { return super.choose(value); }
  }
  public static void main(String[] args) {
    System.out.println(new Child().relay(State.SUCCESS));
  }
}"#;
    let no_future = future
        .replace(" implements java.util.concurrent.Future<String>", "")
        .replace("State.SUCCESS", "new State()");
    let external_base = ("p/Base.java", "package p;\nimport com.example.State;\nclass Base {\n  void m(State s) {}\n  void m(Object o) {}\n}");
    let external_child = "package p;\nimport com.example.State;\nimport java.util.concurrent.Future;\nabstract class Outer implements Future<String> {\n  static class Child extends Base {\n    void go(State s) { super.m(s); }\n  }\n}";
    let external_control = external_child.replace(" implements Future<String>", "");
    check(&[
        (
            "Future.State hides local State",
            &[("Case.java", future)],
            "super.choose(",
            &["Case.java:3", "Case.java:4"],
        ),
        (
            "local State without Future",
            &[("Case.java", &no_future)],
            "super.choose(",
            &["Case.java:3!"],
        ),
        (
            "Future.State hides imported State",
            &[("p/Outer.java", external_child), external_base],
            "super.m(",
            &["p/Base.java:4", "p/Base.java:5"],
        ),
        (
            "imported State without Future",
            &[("p/Outer.java", &external_control), external_base],
            "super.m(",
            &["p/Base.java:4!"],
        ),
        (
            "unknown platform members",
            &[("Case.java", platform)],
            "super.getX(",
            &["Case.java:5"],
        ),
        (
            "known empty platform members",
            &[("Case.java", &empty)],
            "super.getX(",
            &["Case.java:5!"],
        ),
        (
            "private member is not inherited",
            &[("Case.java", hidden)],
            "super.m(",
            &["Case.java:3!"],
        ),
        (
            "protected member is inherited",
            &[("Case.java", &inherited)],
            "super.m(",
            &["Case.java:1!"],
        ),
        (
            "a class of the platform inside a class with an unread base",
            &[("Case.java", loader), ("Other.java", other)],
            "super.loadClass(",
            &[],
        ),
        (
            "package member across packages",
            &[child, package],
            "super.m(",
            &["p/Case.java:2!"],
        ),
    ]);
}

#[test]
fn java_super_call_fold_external_types() {
    let child = "import static java.security.KeyStore.*;\nclass Child extends Base { void go(Entry x) { super.m(x); } }";
    let base = "import static java.util.Map.*;\nclass Base {\n  void m(Entry x) {}\n  void m(Object x) {}\n}";
    let child_control = child.replace(
        "import static java.security.KeyStore.*",
        "import java.util.Map.Entry",
    );
    let base_control = base.replace(
        "import static java.util.Map.*",
        "import java.util.Map.Entry",
    );
    let entry_base = ("p/Base.java", "package p;\nimport java.security.KeyStore.Entry;\nclass Base {\n  void m(Entry x) {}\n  void m(Object x) {}\n}");
    let anonymous = r#"package p;
import java.security.KeyStore.Entry;
import java.util.AbstractMap;
import java.util.Set;
class Test {
  Object make() {
    return new AbstractMap<String, String>() {
      class Child extends Base {
        void go(Entry x) { super.m(x); }
      }
      @Override public Set<java.util.Map.Entry<String, String>> entrySet() { return null; }
    };
  }
}"#;
    let anonymous_control = anonymous.replace("new AbstractMap<String, String>()", "new Object()").replace("      @Override public Set<java.util.Map.Entry<String, String>> entrySet() { return null; }\n", "");
    let constant = r#"package p;
import java.security.KeyStore.Entry;
enum Test {
  VALUE {
    class Entry {}
    class Child extends Base {
      void go(Entry x) { super.m(x); }
    }
  };
}"#;
    let enum_control = constant
        .replace("VALUE {\n    class Entry {}", "VALUE;")
        .replace("  };\n", "");
    check(&[
        (
            "anonymous class inherits Entry",
            &[("p/Test.java", anonymous), entry_base],
            "super.m(",
            &["p/Base.java:4", "p/Base.java:5"],
        ),
        (
            "anonymous class without member Entry",
            &[("p/Test.java", &anonymous_control), entry_base],
            "super.m(",
            &["p/Base.java:4", "p/Base.java:4!"],
        ),
        (
            "enum constant body shadows Entry",
            &[("p/Test.java", constant), entry_base],
            "super.m(",
            &["p/Base.java:4", "p/Base.java:5"],
        ),
        (
            "enum without constant body",
            &[("p/Test.java", &enum_control), entry_base],
            "super.m(",
            &["p/Base.java:4!"],
        ),
        (
            "static on-demand imports",
            &[("Child.java", child), ("Base.java", base)],
            "super.m(",
            &["Base.java:3", "Base.java:4"],
        ),
        (
            "matching single-type imports",
            &[("Child.java", &child_control), ("Base.java", &base_control)],
            "super.m(",
            &["Base.java:3!"],
        ),
    ]);
}

#[test]
fn java_super_call_fold_hiding_before_arity() {
    let source = "class A {\n  void m(String... xs) {}\n  void m(Object... xs) {}\n}\nclass B extends A { void m(String[] xs) {} }\nclass Child extends B { void go() { super.m(); } }";
    let control = source.replace("m(String[] xs)", "m()");
    check(&[
        (
            "array override hides varargs",
            &[("Case.java", source)],
            "super.m(",
            &["Case.java:3!"],
        ),
        (
            "zero-parameter override beats varargs",
            &[("Case.java", &control)],
            "super.m(",
            &["Case.java:5!"],
        ),
    ]);
}

#[test]
fn java_super_call_fold_swallowed_member() {
    let source = "class Parent { int run(int x) { return 1; } }\nclass Base extends Parent {\n  void broken() {\n    if (true) {\n  }\n  int run(int x) { return 2; }\n  }\n}\nclass Child extends Base { int run(int x) { return super.run(x); } }";
    let control = "class Parent { int run(int x) { return 1; } }\nclass Base extends Parent { void broken() { int = ; } }\nclass Child extends Base { int run(int x) { return super.run(x); } }";
    check(&[
        (
            "broken body with a swallowed method",
            &[("Case.java", source)],
            S,
            &["Case.java:1"],
        ),
        (
            "ordinary body error",
            &[("Case.java", control)],
            S,
            &["Case.java:1!"],
        ),
    ]);
}
