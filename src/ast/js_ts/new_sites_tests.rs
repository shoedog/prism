//! The syntax of `new C()` (#892), one condition at a time.

use super::*;
use crate::languages::Language;

fn parse(source: &str) -> ParsedFile {
    ParsedFile::parse("a.ts", source, Language::TypeScript).expect("parse")
}

/// Per site in byte order: `not_a_plain_name`, the refusal, `local` or `import`.
fn bindings(source: &str) -> Vec<&'static str> {
    let parsed = parse(source);
    let mut cache = JsBindingCache::for_sites();
    parsed
        .js_ts_new_expressions()
        .into_iter()
        .map(|site| {
            let Some(ident) = parsed.js_ts_new_class_name(site) else {
                return NewRefusal::NotAPlainName.as_str();
            };
            match parsed.js_ts_new_binding(ident, &mut cache) {
                Ok(NewBinding::Local(_)) => "local",
                Ok(NewBinding::Import) => "import",
                Err(refusal) => refusal.as_str(),
            }
        })
        .collect()
}

/// Per site: the line of the function that holds it, 0 for the module, or the refusal.
fn callers(source: &str) -> Vec<Result<usize, &'static str>> {
    let parsed = parse(source);
    parsed
        .js_ts_new_expressions()
        .into_iter()
        .map(|site| match parsed.js_ts_new_caller(site) {
            Ok(owner) if owner.kind() == "program" => Ok(0),
            Ok(owner) => Ok(parsed.node_line_range(&owner).0),
            Err(refusal) => Err(refusal.as_str()),
        })
        .collect()
}

#[test]
fn a_plain_name_is_a_module_class_or_an_import() {
    let source = "import B from './b';\nclass A {}\nexport class C {}\nnew A; new B(); new C();\n";
    assert_eq!(bindings(source), ["local", "import", "local"]);
}

#[test]
fn other_constructor_forms_and_bindings_are_refused() {
    let cases = [
        ("new a.B();", "not_a_plain_name"),
        ("new (B)();", "not_a_plain_name"),
        ("new Error();", "outside_name"),
        ("function f() { class A {} new A(); }", "not_module_level"),
        ("function f(A) { new A(); }", "not_a_class"),
        ("const A = class {}; new A();", "not_a_class"),
        ("abstract class A {} new A();", "not_a_class"),
        ("class A {} A = other; new A();", "unclear_binding"),
        ("class A {} class A {} new A();", "unclear_binding"),
    ];
    for (source, expected) in cases {
        assert_eq!(bindings(source), [expected], "{source}");
    }
}

#[test]
fn the_caller_is_the_nearest_callable_or_the_module() {
    let source = "new A();\nfunction f() {\n  [1].map(() => new A());\n}\n\
                  class K {\n  m() {\n    run(() => new A());\n  }\n}\n\
                  run(class { m() { return 1; } }, new A());\n";
    // The arrow owns its site; inside a class the named method around it does.
    assert_eq!(callers(source), [Ok(0), Ok(3), Ok(6), Ok(0)]);
}

#[test]
fn a_callback_climbs_past_other_callbacks_and_class_bodies() {
    let nested = "class K {\n  m() {\n    run(() => [1].map(() => new A()));\n  }\n}\n";
    assert_eq!(callers(nested), [Ok(2)]);
    // The named function lies outside the class of the nameless arrow.
    let field = "function f() {\n  class K {\n    x = run(() => new A());\n  }\n}\n";
    assert_eq!(callers(field), [Ok(1)]);
    // With no named callable around the class, the arrow itself is the caller.
    assert_eq!(
        callers("run(class {\n  x = run(() => new A());\n});\n"),
        [Ok(2)]
    );
    // An arrow that is the value of a field takes its name.
    assert_eq!(callers("class K {\n  x = () => new A();\n}\n"), [Ok(2)]);
}

#[test]
fn a_site_that_runs_outside_the_callable_around_it_has_no_caller() {
    let refused = [
        "class K { field = new A(); }",
        "class K { static { new A(); } }",
        "class K { [new A()]() {} }",
        "class K { @d(new A()) m() {} }",
        "class K { m(@d(new A()) p) {} }",
    ];
    for source in refused {
        assert_eq!(callers(source), [Err("no_caller")], "{source}");
    }
    // Outside a class body the module or the function around the computed name runs it.
    assert_eq!(callers("const o = { [new A()]() {} };"), [Ok(0)]);
    assert_eq!(
        callers("function f() {\n  return { [new A()]() {} };\n}\n"),
        [Ok(1)]
    );
}

#[test]
fn the_own_constructor_is_one_non_static_method_with_a_body() {
    let own = |class: &str| {
        let parsed = parse(class);
        let declaration = parsed.tree.root_node().named_child(0).expect("class");
        parsed
            .js_ts_own_constructor(declaration)
            .map(|node| parsed.node_line_range(&node).0)
    };
    assert_eq!(own("class A {\n  constructor() {}\n}"), Some(2));
    assert_eq!(
        own("class A {\n  constructor(a: string);\n  constructor(a: any) {}\n}"),
        Some(3)
    );
    assert_eq!(own("class A {\n  static constructor() {}\n}"), None);
    assert_eq!(own("class A {\n  build() {}\n}"), None);
    assert_eq!(
        own("class A {\n  constructor() {}\n  constructor() {}\n}"),
        None
    );
}

#[test]
fn a_decorator_on_the_class_or_its_export_counts() {
    let decorated = |source: &str| {
        let parsed = parse(source);
        let mut at = parsed.tree.root_node().named_child(0).expect("statement");
        if at.kind() == "export_statement" {
            at = at.child_by_field_name("declaration").expect("class");
        }
        parsed.js_ts_class_decorated(at)
    };
    assert!(decorated("@d class A {}"));
    assert!(decorated("@d export class A {}"));
    assert!(decorated("export @d class A {}"));
    assert!(!decorated("export class A { @d m() {} }"));
}

#[test]
fn a_site_that_typescript_removes_has_no_caller() {
    let key = "{[new C().k]: v}: {k: number}";
    for source in [
        format!("function f({key}): void;\nfunction f(o: any) {{}}"),
        format!("export function f({key}): void;\nexport function f(o: any) {{}}"),
        format!("namespace N {{ function f({key}): void; function f(o: any) {{}} }}"),
        format!("declare function f({key}): void;"),
        format!("export declare function f({key}): void;"),
        format!("declare namespace N {{ function f({key}): void; }}"),
        format!("declare global {{ function f({key}): void; }}"),
        format!("declare module 'm' {{ function f({key}): void; }}"),
        format!("interface I {{ ({key}): void }}"),
        format!("interface I {{ new ({key}): I }}"),
        format!("interface I {{ m({key}): void }}"),
        format!("type T = {{ ({key}): void }};"),
        format!("type T = {{ new ({key}): T }};"),
        format!("type T = {{ m({key}): void }};"),
        format!("type T = <U>({key}) => U;"),
        format!("type T = new ({key}) => C;"),
        format!("type T = abstract new ({key}) => C;"),
        format!("let f: ({key}) => void;"),
        "interface I { [new C().k]: number }".to_string(),
        "interface I { [new C().k](): void }".to_string(),
        "interface I { get [new C().k](): number }".to_string(),
        "type T = { set [new C().k](v: number) };".to_string(),
    ] {
        assert_eq!(callers(&source), [Err("no_caller")], "{source}");
    }
}

#[test]
fn the_same_sites_in_code_that_runs_keep_their_caller() {
    for (source, want) in [
        ("function f({[new C().k]: v}: {k: number}): void {}", 1),
        (
            "function f(o: any): void;\nfunction f({[new C().k]: v}: any) {}",
            2,
        ),
        (
            "namespace N { export function f({[new C().k]: v}: any) {} }",
            1,
        ),
        ("const f = ({[new C().k]: v}: any): void => {};", 1),
        ("const {[new C().k]: v} = o as {k: number};", 0),
        ("const o: {k: number} = {[new C().k]: 1};", 0),
        ("const c = new C() as unknown as I;", 0),
        ("const c = <I>new C();", 0),
    ] {
        assert_eq!(callers(source), [Ok(want)], "{source}");
    }
}
