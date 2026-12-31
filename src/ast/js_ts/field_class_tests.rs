use super::*;

fn field_class(source: &str, language: Language) -> (&'static str, String) {
    let path = if language == Language::JavaScript {
        "a.js"
    } else {
        "a.ts"
    };
    let parsed = ParsedFile::parse(path, source, language).unwrap();
    let mut cache = JsBindingCache::for_sites();
    let class = parsed
        .js_ts_module_class("Owner", &mut cache, true)
        .unwrap();
    let members = parsed.js_ts_field_members(class, &mut cache).unwrap();
    match members.field_class(&parsed, "f") {
        JsFieldClass::Absent => ("absent", String::new()),
        JsFieldClass::Type(name) => {
            let text = parsed.node_text(&name);
            let module = parsed.js_ts_is_module_type(name);
            let other = parsed.js_ts_declares_other_type(&[text]);
            let kind = if module && !other { "type" } else { "shadowed" };
            (kind, text.into())
        }
        JsFieldClass::New(name) => ("new", parsed.node_text(&name).into()),
        JsFieldClass::Other => ("other", String::new()),
    }
}

#[test]
fn js_ts_field_class_reads_written_classes_and_refuses_other_fields() {
    let cases = [
        ("f: C", "type", "C"),
        ("f!: C", "type", "C"),
        ("f?: C", "type", "C"),
        ("f: C = new D()", "type", "C"),
        ("f: C<T>", "type", "C"),
        ("f: (C<T> | null)", "type", "C"),
        ("f: undefined | C", "type", "C"),
        ("f = new C()", "new", "C"),
        ("constructor(private f: C) {}", "type", "C"),
        ("constructor(public f?: C) {}", "type", "C"),
        ("constructor(protected f: C<T>) {}", "type", "C"),
        ("constructor(readonly f: C | null) {}", "type", "C"),
        ("constructor(private f = new C()) {}", "new", "C"),
        ("constructor(override f: C) { super(f); }", "type", "C"),
        ("constructor(f: C) {}", "absent", ""),
        ("static f: C", "absent", ""),
        ("f", "other", ""),
        ("f: C | D", "other", ""),
        ("f: ns.C", "other", ""),
        ("f: ns.C<T>", "other", ""),
        ("f: typeof C", "other", ""),
        ("f = new ns.C()", "other", ""),
        ("f = new C() as C", "other", ""),
        ("get f(): C { throw 0; }", "other", ""),
        ("f(): C { throw 0; }", "other", ""),
        ("f: C; f: D", "other", ""),
        ("f: C; constructor(public f: C) {}", "other", ""),
    ];
    for (body, kind, name) in cases {
        let source = format!("class Owner {{ {body} }}");
        assert_eq!(
            field_class(&source, Language::TypeScript),
            (kind, name.into()),
            "{source}"
        );
    }
    for source in [
        "interface C {} class Owner { f: C }",
        "type C = unknown; class Owner { f: C }",
        "enum C {} class Owner { f: C }",
        "class C {} class Owner<C> { f: C }",
    ] {
        assert_eq!(
            field_class(source, Language::TypeScript),
            ("shadowed", "C".into()),
            "{source}"
        );
    }
    assert_eq!(
        field_class("class Owner { f = new C() }", Language::JavaScript),
        ("other", String::new())
    );
}
