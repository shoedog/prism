//! TS/TSX constructor parameters with modifiers or decorators (#1254): they bind like
//! ordinary parameters when the body of the constructor runs.

use super::*;

/// Parameter occurrences of the first function, or of the first `constructor`, spelled by name.
fn check(source: &str, expected: &[&str]) {
    for language in [Language::TypeScript, Language::Tsx] {
        let parsed = ParsedFile::parse("ctor.ts", source, language).unwrap();
        assert_eq!(parsed.parse_error_count, 0, "{language:?}: {source}");
        let functions = parsed.all_functions();
        let function = functions
            .iter()
            .find(|f| {
                language
                    .function_name(f)
                    .is_some_and(|name| parsed.node_text(&name) == "constructor")
            })
            .unwrap_or(&functions[0]);
        let occurrences = parsed.function_parameter_occurrences(function);
        assert_eq!(
            occurrences.iter().map(|p| p.0.as_str()).collect::<Vec<_>>(),
            expected,
            "{language:?}: {source}: {}",
            function.to_sexp()
        );
        assert_eq!(parsed.function_parameter_names(function), expected);
        for (name, start, end) in occurrences {
            assert_eq!(&source[start..end], name, "{language:?}: {source}");
        }
    }
}

fn constructor(parameters: &str) -> String {
    format!("class C {{ constructor({parameters}) {{ sink(a, b, c); }} }}")
}

#[test]
fn constructor_modifiers_supply_the_identifier() {
    for modifiers in [
        "public",
        "private",
        "protected",
        "readonly",
        "private readonly",
        "public override",
        "@inject",
        "@Inject(X)",
        "@Inject(X) private readonly",
    ] {
        check(&constructor(&format!("{modifiers} a: any")), &["a"]);
    }
    // A decorated rest parameter binds its name like an ordinary rest parameter.
    check(&constructor("@inject ...a: any[]"), &["a"]);
    // A class expression has a constructor too.
    check(
        "const C = class { constructor(private a: any) { sink(a); } };",
        &["a"],
    );
}

#[test]
fn optional_and_constant_default_properties() {
    for parameter in [
        "public a?: any",
        "private a?: any",
        "protected a?: any",
        "readonly a?: any",
        "public override a?: any",
        "@inject a?: any",
        "private a = 1",
        "readonly a: any = null",
    ] {
        check(&constructor(parameter), &["a"]);
    }
}

#[test]
fn neighbours_in_a_property_list() {
    check(
        &constructor("private a: any, b = 1, c?: any"),
        &["a", "b", "c"],
    );
}

#[test]
fn other_defaults_stay_refused() {
    check(&constructor("private a = make()"), &[]);
    check(&constructor("private a = make(), b: any"), &["b"]);
    // The whole-list rule for constant defaults is unchanged.
    check(&constructor("private a = make(), b = 1"), &[]);
}

#[test]
fn modifiers_and_decorators_outside_a_constructor() {
    for source in [
        "class C { m(private a: any) { sink(a); } }",
        "class C { m(@Body() a: any) { sink(a); } }",
        "class C { m(private a: any, b = 1) { sink(a, b); } }",
        "class C { static constructor(private a: any) { sink(a); } }",
        "const o = { constructor(private a: any) { sink(a); } };",
        "function constructor(private a: any) { sink(a); }",
    ] {
        check(source, &[]);
    }
    // A decorator outside a class may not parse; where it does, it gives nothing.
    for language in [Language::TypeScript, Language::Tsx] {
        let source = "function f(@inject a: any) { sink(a); }";
        let parsed = ParsedFile::parse("ctor.ts", source, language).unwrap();
        if parsed.parse_error_count == 0 {
            check(source, &[]);
        }
    }
}

#[test]
fn duplicates_escapes_and_recovery() {
    check(&constructor("private a: any, a: any"), &[]);
    check(&constructor("private \\u0061: any, a: any"), &[]);
    for language in [Language::TypeScript, Language::Tsx] {
        let source = constructor("private a: any, b: ");
        let parsed = ParsedFile::parse("ctor.ts", &source, language).unwrap();
        assert!(parsed.parse_error_count > 0, "{language:?}");
        for function in parsed.all_functions() {
            assert!(parsed.function_parameter_occurrences(&function).is_empty());
            assert!(parsed.function_parameter_names(&function).is_empty());
        }
    }
}
