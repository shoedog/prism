//! `super.m()` in Java, JavaScript and TypeScript (#1331). The first file of a case holds the
//! call; `!` marks a certain target. Each group has a control that must stay as it was.

use crate::ast::ParsedFile;
use crate::call_graph::CallGraph;
use crate::languages::Language;
use crate::resolution::ResolutionConfidence;
use std::collections::BTreeMap;

type Files<'a> = &'a [(&'a str, &'a str)];

#[path = "super_calls_java_tests.rs"]
mod java;

#[path = "super_calls_js_review_tests.rs"]
mod js_review;

/// The targets of the calls whose source starts with `call`, as `file:line` with `!` if certain.
fn targets(files: Files<'_>, call: &str) -> Vec<String> {
    let parsed: BTreeMap<String, ParsedFile> = files
        .iter()
        .map(|(path, text)| {
            let language = Language::from_path(path).unwrap();
            let file = ParsedFile::parse(path, text, language).unwrap();
            (path.to_string(), file)
        })
        .collect();
    let graph = CallGraph::build(&parsed);
    let (first, text) = files[0];
    let sites: Vec<_> = graph
        .calls
        .values()
        .flatten()
        .filter(|s| s.caller.file == first && text[s.start_byte..s.end_byte].starts_with(call))
        .collect();
    assert!(!sites.is_empty(), "no call `{call}` in {first}");
    let mut out = Vec::new();
    for site in sites {
        for callee in graph.resolve_call_site_full(site).resolved {
            let mark = match callee.confidence {
                ResolutionConfidence::Exact => "!",
                _ => "",
            };
            let target = callee.target;
            out.push(format!("{}:{}{mark}", target.file, target.start_line));
        }
    }
    out.sort();
    out.dedup();
    out
}

fn check(cases: &[(&str, Files<'_>, &str, &[&str])]) {
    let failures: Vec<_> = cases
        .iter()
        .filter_map(|(name, files, call, expected)| {
            let found = targets(files, call);
            (found != *expected).then(|| format!("{name}: {found:?} != {expected:?}"))
        })
        .collect();
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

const BASE: (&str, &str) = (
    "base.ts",
    "export class Base {\n  run(x) { return x; }\n  static run(x) { return x; }\n}\n",
);
const A: &str =
    "import { Base } from \"./base\";\nclass A extends Base {\n  run(x) { return super.run(x); }\n}\n";
const S: &str = "super.run(";

#[test]
fn js_super_call_goes_to_the_method_of_the_base() {
    let root =
        "import { Base } from \"./base\";\nexport class Mid extends Base {\n  other() {}\n}\n";
    check(&[
        ("imported", &[("a.ts", A), BASE], S, &["base.ts:2!"]),
        (
            "same file",
            &[("a.js", "class Base {\n  run(x) { return x; }\n}\nclass A extends Base {\n  run(x) { return super.run(x); }\n}\n")],
            S,
            &["a.js:2!"],
        ),
        (
            "inherited",
            &[
                ("a.ts", "import { Mid as M } from \"./mid\";\nclass A extends M<string> {\n  run(x) { return super.run(x); }\n}\n"),
                ("mid.ts", root),
                BASE,
            ],
            S,
            &["base.ts:2!"],
        ),
        (
            "through an index file",
            &[
                ("a.ts", "import { Base } from \"./lib\";\nclass A extends Base {\n  run(x) { return super.run(x); }\n}\n"),
                ("lib/index.ts", "export * from \"./more\";\n"),
                ("lib/more.ts", "export { Base } from \"../base\";\n"),
                BASE,
            ],
            S,
            &["base.ts:2!"],
        ),
        (
            "abstract default export",
            &[
                ("a.ts", "import Base from \"./abs\";\nclass A extends Base {\n  run(x) { return super.run(x); }\n}\n"),
                ("abs.ts", "export default abstract class Base {\n  abstract go(): void;\n  run(x) { return x; }\n}\n"),
            ],
            S,
            &["abs.ts:3!"],
        ),
        (
            "static",
            &[
                ("a.ts", "import { Base } from \"./base\";\nclass A extends Base {\n  static run(x) { return super.run(x); }\n}\n"),
                BASE,
            ],
            S,
            &["base.ts:3!"],
        ),
        (
            "class expression",
            &[
                ("a.ts", "import { Base } from \"./base\";\nconst A = class extends Base {\n  run(x) { return super.run(x); }\n};\n"),
                BASE,
            ],
            S,
            &["base.ts:2!"],
        ),
        (
            "from another method, in an arrow function",
            &[
                ("a.ts", "import { Base } from \"./base\";\nclass A extends Base {\n  run(x) { return x; }\n  go(xs) { return () => super.run(xs); }\n}\n"),
                BASE,
            ],
            S,
            &["base.ts:2!"],
        ),
        // Control: `this.run()` stays with the own method.
        (
            "this",
            &[
                ("a.ts", "import { Base } from \"./base\";\nclass A extends Base {\n  run(x) { return x; }\n  go(x) { return this.run(x); }\n}\n"),
                BASE,
            ],
            "this.run(",
            &["a.ts:3!"],
        ),
    ]);
}

#[test]
fn js_super_call_without_a_readable_base_has_no_own_method() {
    let own = |header: &str| format!("{header} {{\n  run(x) {{ return super.run(x); }}\n}}\n");
    let mixin = own("import { Base } from \"./base\";\nclass A extends mix(Base)");
    let package = own("import { Outside } from \"outside\";\nclass A extends Outside");
    let field = "import { Outside } from \"outside\";\nclass A extends Outside {\n  run = (x) => super.run(x);\n}\n";
    let shadowed =
        own("import { Base } from \"./base\";\nfunction f(Base) { return class extends Base")
            + "}\n";
    let none = own("class A");
    let computed = "const run = \"run\";\nclass Base {\n  [run](x) {}\n  run(x) {}\n}\nclass A extends Base {\n  run(x) { return super.run(x); }\n}\n";
    check(&[
        ("mixin", &[("a.ts", &mixin)], S, &[]),
        ("package", &[("a.ts", &package)], S, &[]),
        ("field", &[("a.ts", field)], S, &[]),
        // The parameter can be anything; methods of other classes stay possible.
        (
            "shadowed",
            &[("a.ts", &shadowed), BASE],
            S,
            &["base.ts:2", "base.ts:3"],
        ),
        ("no base", &[("a.ts", &none)], S, &[]),
        ("computed key", &[("a.ts", computed)], S, &["a.ts:4"]),
        // No method to call: an accessor and a declaration without a body.
        (
            "accessor",
            &[
                ("a.ts", A),
                (
                    "base.ts",
                    "export class Base {\n  get run() { return f; }\n}\n",
                ),
            ],
            S,
            &[],
        ),
        (
            "abstract method",
            &[
                ("a.ts", A),
                (
                    "base.ts",
                    "export abstract class Base {\n  abstract run(x): void;\n}\n",
                ),
            ],
            S,
            &[],
        ),
        // Control: an object literal is no class; such a call has no target, as before.
        (
            "object literal",
            &[(
                "a.js",
                "const o = {\n  run(x) { return super.run(x); },\n};\n",
            )],
            S,
            &[],
        ),
    ]);
}

#[test]
fn js_super_call_is_only_possible_where_the_base_can_be_replaced() {
    let decorated = "@sealed\nexport class Base {\n  run(x) { return x; }\n}\n";
    let patched = "export class Base {\n  run(x) { return x; }\n}\nBase.prototype.run = other;\n";
    check(&[
        (
            "decorated",
            &[("a.ts", A), ("base.ts", decorated)],
            S,
            &["base.ts:3"],
        ),
        (
            "patched",
            &[("a.ts", A), ("base.ts", patched)],
            S,
            &["base.ts:2"],
        ),
        ("control", &[("a.ts", A), BASE], S, &["base.ts:2!"]),
    ]);
}

const JAVA_BASE: (&str, &str) = (
    "src/a/Base.java",
    "package a;\npublic class Base {\n  int run(int x) { return x; }\n  protected int run() { return 0; }\n}\n",
);
const CHILD: &str =
    "package a;\nclass Child extends Base {\n  int run(int y) { return super.run(y); }\n}\n";

#[test]
fn java_super_call_goes_to_the_method_of_the_base() {
    check(&[
        ("same package", &[("src/a/Child.java", CHILD), JAVA_BASE], S, &["src/a/Base.java:3!"]),
        (
            "imported and inherited",
            &[
                ("src/b/Child.java", "package b;\nimport a.Mid;\nclass Child extends Mid<String> {\n  int run() { return super.run(); }\n}\n"),
                ("src/a/Mid.java", "package a;\npublic class Mid<T> extends a.Base { void other() {} }\n"),
                JAVA_BASE,
            ],
            S,
            &["src/a/Base.java:4!"],
        ),
        (
            "nested class before the package",
            &[
                ("src/a/Child.java", "package a;\nclass Child {\n  static class Base {\n    int run(int x) { return x; }\n  }\n  static class In extends Base {\n    int run(int x) { return super.run(x); }\n  }\n}\n"),
                JAVA_BASE,
            ],
            S,
            &["src/a/Child.java:4!"],
        ),
        (
            "nested class beside a type of java.lang",
            &[
                ("src/a/Child.java", "package a;\nclass Child implements Comparable<Child> {\n  static class In extends Base {\n    int run(int x) { return super.run(x); }\n  }\n}\n"),
                JAVA_BASE,
            ],
            S,
            &["src/a/Base.java:3!"],
        ),
        (
            "anonymous class",
            &[
                ("src/a/Child.java", "package a;\nclass Child {\n  int run(int x) { return x; }\n  Object o = new Base() {\n    int run(int x) { return super.run(x); }\n  };\n}\n"),
                JAVA_BASE,
            ],
            S,
            &["src/a/Base.java:3!"],
        ),
        (
            "enum constant",
            &[("src/a/E.java", "package a;\nenum E {\n  X { int run(int x) { return super.run(x); } };\n  int run(int x) { return x; }\n}\n")],
            S,
            &["src/a/E.java:4!"],
        ),
        (
            "class around the call",
            &[
                ("src/a/Child.java", "package a;\nclass Child extends Base {\n  int run() { return 1; }\n  Object o = new Object() {\n    int run() { return Child.super.run(); }\n  };\n}\n"),
                JAVA_BASE,
            ],
            "Child.super.run(",
            &["src/a/Base.java:4!"],
        ),
        (
            "interface",
            &[
                ("src/a/Child.java", "package a;\nclass Child implements I {\n  public int run() { return I.super.run(); }\n}\n"),
                ("src/a/I.java", "package a;\ninterface I extends J { }\n"),
                ("src/a/J.java", "package a;\ninterface J { default int run() { return 1; } }\n"),
            ],
            "I.super.run(",
            &["src/a/J.java:2!"],
        ),
        (
            "interface of the base",
            &[
                ("src/a/Child.java", "package a;\nclass Child extends Mid {\n  public int run() { return super.run(); }\n}\n"),
                ("src/a/Mid.java", "package a;\nclass Mid implements J { }\n"),
                ("src/a/J.java", "package a;\ninterface J { default int run() { return 1; } }\n"),
            ],
            S,
            &["src/a/J.java:2!"],
        ),
        // Control: a call without `super` stays with the own method.
        (
            "this",
            &[
                ("src/a/Child.java", "package a;\nclass Child extends Base {\n  int run(int x) { return x; }\n  int go() { return this.run(1); }\n}\n"),
                JAVA_BASE,
            ],
            "this.run(",
            &["src/a/Child.java:3!"],
        ),
    ]);
}

#[test]
fn java_super_call_picks_the_overload_only_with_proof() {
    let base = (
        "src/a/Base.java",
        "package a;\nclass Base {\n  void run(int x) {}\n  void run(String x) {}\n  void go(Object... xs) {}\n}\n",
    );
    let child = |body: &str| format!("package a;\nclass Child extends Base {{\n  {body}\n}}\n");
    let handed_on = child("void run(String s) { super.run(s); }");
    let other = child("void run(String s) { super.run(s + 1); }");
    let variadic = child("void go(Object x) { super.go(x, 1); }");
    let above = child("void run(Object x) { super.run(f(x)); }");
    let mid = "package a;\nclass Base extends Top {\n  void run(String x) {}\n}\n";
    let top = "package a;\nclass Top {\n  void run(Object x) {}\n}\n";
    let file = "src/a/Child.java";
    check(&[
        (
            "handed on",
            &[(file, &handed_on), base],
            S,
            &["src/a/Base.java:4!"],
        ),
        (
            "same number",
            &[(file, &other), base],
            S,
            &["src/a/Base.java:3", "src/a/Base.java:4"],
        ),
        (
            "variadic",
            &[(file, &variadic), base],
            "super.go(",
            &["src/a/Base.java:5!"],
        ),
        (
            "another overload above",
            &[
                (file, &above),
                ("src/a/Base.java", mid),
                ("src/a/Top.java", top),
            ],
            S,
            &["src/a/Base.java:3", "src/a/Top.java:3"],
        ),
    ]);
}

#[test]
fn java_super_call_without_a_readable_base_has_no_own_method() {
    let own = |head: &str, base: &str| {
        format!("package a;\n{head}\nclass Child extends {base} {{\n  int run(int x) {{ return super.run(x); }}\n}}\n")
    };
    let platform = own("import java.util.ArrayList;", "ArrayList<String>");
    let unknown = own("import org.other.Thing;", "Thing");
    let file = "src/a/Child.java";
    let anonymous = "package a;\nclass Child {\n  int run(int x) { return x; }\n  Object o = new Runnable() {\n    int run(int x) { return super.run(x); }\n  };\n}\n";
    check(&[
        ("platform", &[(file, &platform)], S, &[]),
        ("unknown", &[(file, &unknown)], S, &[]),
        (
            "private",
            &[
                (file, CHILD),
                (
                    "src/a/Base.java",
                    "package a;\nclass Base {\n  private int run(int x) { return x; }\n}\n",
                ),
            ],
            S,
            &[],
        ),
        // Known without an import.
        (
            "thread",
            &[(file, "package a;\nclass Child extends Thread {\n  int run(int x) { return super.run(x); }\n}\n"), JAVA_BASE],
            S,
            &[],
        ),
        // `super` asks the class above, not the interfaces of the class itself.
        (
            "own interface",
            &[
                (file, "package a;\nclass Child implements I {\n  public int run(int x) { return super.run(x); }\n}\n"),
                ("src/a/I.java", "package a;\ninterface I { default int run(int x) { return x; } }\n"),
            ],
            S,
            &[],
        ),
        ("anonymous", &[(file, anonymous)], S, &[]),
        // Limit: nothing says that `Other` is not below `Child`, whose method stays possible.
        (
            "anonymous, unknown",
            &[(file, &anonymous.replace("Runnable", "Other"))],
            S,
            &["src/a/Child.java:3"],
        ),
    ]);
}

#[test]
fn java_type_from_another_source_folder_is_only_possible() {
    let mirror = ("android/src/a/Base.java", JAVA_BASE.1);
    let from_test = ("test/a/Child.java", CHILD);
    let from_mirror = ("android/test/a/Child.java", CHILD);
    check(&[
        (
            "own folder",
            &[("src/a/Child.java", CHILD), JAVA_BASE, mirror],
            S,
            &["src/a/Base.java:3!"],
        ),
        (
            "nearest",
            &[from_test, JAVA_BASE, mirror],
            S,
            &["src/a/Base.java:3"],
        ),
        (
            "nearest in the mirror",
            &[from_mirror, JAVA_BASE, mirror],
            S,
            &["android/src/a/Base.java:3"],
        ),
        (
            "the only one",
            &[from_test, mirror],
            S,
            &["android/src/a/Base.java:3"],
        ),
        (
            "interface",
            &[
                ("test/a/Child.java", "package a;\nclass Child implements I {\n  public int run() { return I.super.run(); }\n}\n"),
                ("src/a/I.java", "package a;\ninterface I { default int run() { return 1; } }\n"),
            ],
            "I.super.run(",
            &["src/a/I.java:2"],
        ),
    ]);
}

#[test]
fn js_super_call_reads_the_effective_member() {
    let child = "class Child extends Base { call() { return super.run(); } }";
    let static_child = "class Child extends Base { static call() { return super.run(); } }";
    let quoted = format!("class Base {{\n  'run'() {{ return 1; }}\n}}\n{child}");
    let escaped = quoted.replace("'run'", r"'r\u0075n'");
    let private =
        format!("class Base {{\n  run() {{ return 1; }}\n  #run() {{ return 2; }}\n}}\n{child}");
    let duplicate =
        format!("class Base {{\n  run() {{ return 1; }}\n  run() {{ return 2; }}\n}}\n{child}");
    let accessor =
        format!("class Base {{\n  run() {{ return 1; }}\n  get run() {{ return 2; }}\n}}\n{child}");
    let field = format!(
        "class Base {{\n  static run = 2;\n  static run() {{ return 1; }}\n}}\n{static_child}"
    );
    let other_field = format!(
        "class Base {{\n  static other = 2;\n  static run() {{ return 1; }}\n}}\n{static_child}"
    );
    check(&[
        ("quoted name", &[("a.js", &quoted)], S, &["a.js:2!"]),
        ("escaped name", &[("a.js", &escaped)], S, &["a.js:2!"]),
        ("private name", &[("a.js", &private)], S, &["a.js:2!"]),
        // Later method and accessor definitions replace earlier ones.
        ("duplicate method", &[("a.js", &duplicate)], S, &["a.js:3!"]),
        ("accessor after method", &[("a.js", &accessor)], S, &[]),
        // Static fields initialize after methods are installed.
        ("static field and method", &[("a.js", &field)], S, &["a.js:3"]),
        ("unrelated static field", &[("a.js", &other_field)], S, &["a.js:3!"]),
        ("overload signature before implementation", &[("a.ts", "class Base {\n  run(): number;\n  run() { return 1; }\n}\nclass Child extends Base { call() { return super.run(); } }\n")], S, &["a.ts:3!"]),
    ]);
}

#[test]
fn js_super_call_ignores_unreadable_module_exports() {
    let child = ("a.ts", A);
    check(&[
        ("value export", &[child, ("base.ts", "export const Base = class {};")], S, &[]),
        ("function export", &[("a.js", A), ("base.js", "export function Base() {}")], S, &[]),
        ("conflicting export in an unfinished module", &[child, ("base.ts", "class B {} class C {}\nexport { B as Base, C as Base };")], S, &[]),
        ("unexported class", &[child, ("base.ts", "class Other {}")], S, &[]),
        ("type import", &[("a.ts", "import type { Base } from './base';\nclass A extends Base { run() { return super.run(); } }"), BASE], S, &[]),
        ("namespace import", &[("a.ts", "import * as Base from './base';\nclass A extends Base { run() { return super.run(); } }"), BASE], S, &[]),
    ]);
}

#[test]
fn js_super_call_bounds_a_long_class_chain() {
    use std::fmt::Write;

    let mut source = String::from("class C0 {}\n");
    for n in 1..=34 {
        writeln!(source, "class C{n} extends C{} {{}}", n - 1).unwrap();
    }
    source.push_str("class Child extends C34 { label() { return super.toString(); } }");
    check(&[(
        "Object method beyond the walk limit",
        &[("a.js", &source)],
        "super.toString(",
        &[],
    )]);
}

#[test]
fn js_super_call_respects_the_site_of_lookup() {
    check(&[
        // The heritage expression uses the enclosing method's super.
        ("in nested heritage", &[("a.js", "class Base { run() { return class {}; } }\nclass Child extends Base { make() { return class extends super.run() {}; } }")], S, &["a.js:1!"]),
        ("unfinished top-level call", &[("a.js", "super.run();")], S, &[]),
        ("implements without extends", &[("a.ts", "interface I { run(): void; }\nclass Child implements I { run() { super.run(); } }")], S, &[]),
    ]);
}
