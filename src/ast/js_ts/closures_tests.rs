use super::{CaptureRead, ClosureSyntax};
use crate::ast::ParsedFile;
use crate::languages::Language;

/// The facts of the read of `q` on the line marked `@`, for the first `q` of the program.
/// The binding before the return ends the lookups' borrow of the parsed file.
#[allow(clippy::let_and_return)]
fn facts_of(language: Language, marked: &str) -> Option<CaptureRead> {
    let line = marked
        .lines()
        .position(|line| line.contains('@'))
        .expect("marked line")
        + 1;
    let source = marked.replace('@', "");
    let parsed = ParsedFile::parse("a.ts", &source, language).unwrap();
    let start = source.find('q').unwrap();
    let mut syntax = ClosureSyntax::default();
    let facts = parsed
        .js_ts_capture_read(start..start + 1, "q", line, &mut syntax)
        .map(|mut facts| {
            // These assertions compare CFG obligations. The query tests check the byte spans.
            facts.read_spans.clear();
            facts
        });
    facts
}

fn facts(marked: &str) -> Option<CaptureRead> {
    facts_of(Language::JavaScript, marked)
}

fn admitted(
    definition: usize,
    creation: Option<usize>,
    from_entry: &[(usize, usize)],
) -> Option<CaptureRead> {
    Some(CaptureRead {
        definition,
        creation,
        from_entry: from_entry.to_vec(),
        read_spans: Vec::new(),
    })
}

/// A program whose line 2 defines `q`; `body` starts at line 3.
fn page(body: &str) -> String {
    format!("function page(input) {{\n  const q = input;\n{body}}}\n")
}

#[test]
fn names_the_statements_on_the_way_to_the_read() {
    assert_eq!(
        facts(&page("  const run = () => {\n    @eval(q);\n  };\n")),
        admitted(2, Some(3), &[(4, 4)])
    );
    assert_eq!(
        facts(&page(
            "  const outer = () => {\n    start();\n    const inner = () => {\n      @eval(q);\n    };\n  };\n"
        )),
        admitted(2, Some(3), &[(4, 5), (6, 6)])
    );
    // An expression body runs as a whole, and the creation may be in the definition's statement.
    assert_eq!(
        facts("function page(input) {\n  const q = input, run = () => () =>\n    @eval(q);\n}\n"),
        admitted(2, None, &[])
    );
    // A statement of a `case` stands directly in it.
    assert_eq!(
        facts(&page(
            "  switch (input) {\n    case 1:\n      run(() => {\n        @eval(q);\n      });\n  }\n"
        )),
        admitted(2, Some(5), &[(6, 6)])
    );
}

#[test]
fn takes_only_a_const_with_a_value_read_in_a_nested_function() {
    let body = "  const run = () => {\n    @eval(q);\n  };\n";
    for keyword in ["let", "var"] {
        let source = format!("function page(input) {{\n  {keyword} q = input;\n{body}}}\n");
        assert_eq!(facts(&source), None, "{keyword}");
    }
    assert_eq!(
        facts("function page(input) {\n  for (const q of input) {\n    run(() => @q);\n  }\n}\n"),
        None
    );
    assert_eq!(
        facts("function page(q) {\n  run(() => {\n    @eval(q);\n  });\n}\n"),
        None
    );
    // The read is in the definition's own function, or in two functions.
    assert_eq!(facts(&page("  @eval(q);\n")), None);
    assert_eq!(facts(&page("  @run(() => q, () => q);\n")), None);
    // No read of the name on the line, or one of another declaration.
    assert_eq!(facts(&page("  run(() => {\n    @noop();\n  });\n")), None);
    assert_eq!(facts(&page("  run((q) => {\n    @eval(q);\n  });\n")), None);
    assert_eq!(
        facts(&page(
            "  run(() => {\n    const q = 1;\n    @eval(q);\n  });\n"
        )),
        None
    );
}

#[test]
fn takes_a_binding_with_a_default_and_refuses_what_is_no_binding() {
    let read = "  run(() => {\n    @eval(q);\n  });\n}\n";
    for pattern in ["{ q = 1 }", "{ a: q = 1 }", "[q = 1]", "[...q]"] {
        let source = format!("function page(input) {{\n  const {pattern} = input;\n{read}");
        assert!(facts(&source).is_some(), "{pattern}");
    }
    // The first `q` is a property name, not a binding.
    let property = format!("function page(input) {{\n  const o = {{ q: input }};\n{read}");
    assert_eq!(facts(&property), None);
    // A read in a parameter default of a block body does not follow from its entry.
    assert_eq!(facts(&page("  run((a = @q) => {\n    a;\n  });\n")), None);
}

#[test]
fn counts_only_value_reads_of_the_name() {
    for read in [
        "eval(q)",
        "use({ q })",
        "use({ a: q })",
        "use({ [q]: 1 })",
        "use(<q.Item />)",
        "use(<a title={q} />)",
        "use((q) => 1, q)",
        "use(q => 1, q)",
        "use(function q() {}, q)",
        "use(class q {}, q)",
    ] {
        let source = page(&format!("  run(() => {{\n    @{read};\n  }});\n"));
        assert!(facts(&source).is_some(), "{read}");
    }
    for other in [
        "use(<q />)",
        "use(<q></q>)",
        "use(input.q)",
        "q = 1",
        "[q] = input",
        "({ a: q } = input)",
        "for (q in input) {}",
    ] {
        let source = page(&format!("  run(() => {{\n    @{other};\n  }});\n"));
        assert_eq!(facts(&source), None, "{other}");
    }
    // A type position is no read, so it does not count against the line either way.
    let typed = "function page(input) {\n  const q = input;\n  run(() => {\n    @const a: typeof q = 1;\n  });\n}\n";
    assert_eq!(facts_of(Language::TypeScript, typed), None);
    let parameter = page("  run(() => {\n    @use((q: number) => 1, q);\n  });\n");
    assert!(facts_of(Language::TypeScript, &parameter).is_some());
}

#[test]
fn refuses_a_binding_with_a_member_write() {
    let read = "  run(() => {\n    @eval(q.text);\n  });\n";
    assert!(facts(&page(read)).is_some());
    for write in [
        "q.v = 1;",
        "q.current.x = 1;",
        "q[0]++;",
        "delete q.v;",
        "q.v += 1;",
        "[q.v] = input;",
        "({ a: q.v } = input);",
        "for (q.v in input) {}",
        "(q!).v = 1;",
    ] {
        let source = format!("function page(input) {{\n  const q = input;\n  {write}\n{read}}}\n");
        assert_eq!(facts_of(Language::TypeScript, &source), None, "{write}");
    }
    // A write through another binding of the spelling, or a write of another object, is none.
    for other in [
        "function f(q) {\n    q.v = 1;\n  }",
        "other.q.v = 1;",
        "get(q).v = 1;",
        "use(q.v);",
    ] {
        let source = format!("function page(input) {{\n  const q = input;\n  {other}\n{read}}}\n");
        assert!(facts(&source).is_some(), "{other}");
    }
    // The occurrence itself receives the write.
    for write in ["q.x = 1", "(q).x = 1", "(q as any).x = 1", "q![0].x = 1"] {
        let source = page(&format!("  run(() => {{\n    @{write};\n  }});\n"));
        assert_eq!(facts_of(Language::TypeScript, &source), None, "{write}");
    }
}

#[test]
fn refuses_declarations_class_bodies_and_statements_sharing_a_line() {
    for body in [
        "  function run() {\n    @eval(q);\n  }\n",
        "  function* run() {\n    @eval(q);\n  }\n",
        "  class A {\n    run() {\n      @eval(q);\n    }\n  }\n",
        "  const A = class {\n    run = () => @eval(q);\n  };\n",
        "  start(); run(() => {\n    @eval(q);\n  });\n",
        "  run(() => {\n    start(); @eval(q);\n  });\n",
        "  run((a = q) => {\n    @a;\n  }, (b = @q) => b);\n",
    ] {
        assert_eq!(facts(&page(body)), None, "{body}");
    }
    assert_eq!(
        facts("function page(input) {\n  start(); const q = input;\n  run(() => @q);\n}\n"),
        None
    );
    // A method of an object literal is created with the object.
    assert!(facts(&page(
        "  const api = {\n    run() {\n      @eval(q);\n    }\n  };\n"
    ))
    .is_some());
}

#[test]
fn refuses_an_arm_on_the_line_of_its_condition() {
    for creation in [
        "if (c) run(() => @q);",
        "if (c) start(); else run(() => @q);",
        "use(c ? () => @q : null);",
        "use(c ? null : () => @q);",
        "c && run(() => @q);",
        "use(c || (() => @q));",
        "use(c ?? (() => @q));",
        "run ||= () => @q;",
        "run &&= () => @q;",
        "run ??= () => @q;",
    ] {
        let source = page(&format!("  {creation}\n"));
        assert_eq!(facts(&source), None, "{creation}");
    }
    for creation in [
        "if (c)\n    start(() => @q);",
        "if (use(() => @q)) {}",
        "use(c\n    ? () => @q\n    : null);",
        "c &&\n    run(() => @q);",
        "f?.(() => @q);",
        "use(c + (() => @q));",
    ] {
        let source = page(&format!("  {creation}\n"));
        assert!(facts(&source).is_some(), "{creation}");
    }
}

#[test]
fn refuses_only_eager_closures_in_the_defining_statement() {
    for (initializer, end) in [
        ("((() => {", "  }))();"),
        ("await (async () => {", "  })();"),
        ("{ get value() {", "  } }.value;"),
    ] {
        let source = format!(
            "async function page() {{\n  const q = {initializer}\n    @consume(q);\n{end}\n}}\n"
        );
        assert_eq!(facts(&source), None, "{source}");
    }
    for (initializer, end) in [
        ("store.subscribe(() => {", "  });"),
        ("setTimeout(() => {", "  });"),
        ("useCallback(() => {", "  }, []);"),
        ("{ method() {", "  } };"),
        ("(function* () {", "  })();"),
        ("input, later = (() => {", "  })();"),
    ] {
        let source = format!(
            "function page(input) {{\n  const q = {initializer}\n    @consume(q);\n{end}\n}}\n"
        );
        assert!(facts(&source).is_some(), "{source}");
    }
    let source = "function page(input) {\n  const earlier = (() => {\n    consume(q);\n  })(), q = input;\n}\n";
    let parsed = ParsedFile::parse("a.js", source, Language::JavaScript).unwrap();
    let start = source.find("q = input").unwrap();
    assert_eq!(
        parsed.js_ts_capture_read(start..start + 1, "q", 3, &mut ClosureSyntax::default()),
        None,
    );
}

#[test]
fn refuses_a_classic_for_capture_only_in_the_initializer() {
    for (head, want) in [
        (
            "const q = register(() => {\n    @consume(q);\n  }); ;",
            false,
        ),
        (
            "const q = input; register(() => {\n    @consume(q);\n  });",
            true,
        ),
        (
            "const q = input; ; register(() => {\n    @consume(q);\n  })",
            true,
        ),
    ] {
        let source = format!("function page(input) {{\n  for ({head}) {{ break; }}\n}}\n");
        assert_eq!(facts(&source).is_some(), want, "{source}");
    }
}

#[test]
fn erased_type_keys_are_not_reads() {
    let class = page("  const cb = () => {\n    @class Keyed { [q: string]: string; }\n  };\n");
    assert_eq!(facts_of(Language::TypeScript, &class), None);
    for (expression, want) in [
        ("{} as { [q]: string }", false),
        ("{} satisfies { [q]?: string }", false),
        ("<{ [q]: string }>{}", false),
        ("{ [q]: 1 }", true),
        ("q as { [q]: string }", true),
    ] {
        let source = page(&format!(
            "  const cb = () => {{\n    const v = @{expression};\n  }};\n"
        ));
        assert_eq!(
            facts_of(Language::TypeScript, &source).is_some(),
            want,
            "{source}"
        );
    }
}

#[test]
fn reflective_mutators_resolve_the_target_binding() {
    let body = "  const run = () => {\n    @consume(q.value);\n  };\n";
    for (write, want) in [
        ("Object.assign(q, { value: 0 });", false),
        ("Object.defineProperty((q), 'value', { value: 0 });", false),
        ("Reflect.set(q, 'value', 0);", false),
        ("Object.assign(q.child, { value: 0 });", false),
        (
            "Object.defineProperty(q.rows[0], 'value', { value: 0 });",
            false,
        ),
        ("Object.assign({}, q);", true),
        ("Object.assign(other.q, { value: 0 });", true),
        ("{ const q = {}; Reflect.set(q, 'value', 0); }", true),
    ] {
        let source = page(&format!("  {write}\n{body}"));
        assert_eq!(facts(&source).is_some(), want, "{source}");
    }
}

#[test]
fn a_write_to_a_destructured_sibling_keeps_the_capture() {
    for (write, want) in [("ref.current = 1;", true), ("q.current = 1;", false)] {
        let source = format!(
            "function page(input) {{\n  const [q, ref] = input;\n  {write}\n  const run = () => {{\n    @consume(q);\n  }};\n}}\n"
        );
        let (start, line) = (source.find("q, ref").unwrap(), 5);
        let source = source.replace('@', "");
        let parsed = ParsedFile::parse("a.js", &source, Language::JavaScript).unwrap();
        let read =
            parsed.js_ts_capture_read(start..start + 1, "q", line, &mut ClosureSyntax::default());
        assert_eq!(read.is_some(), want, "{source}");
    }
}

/// Known limit: a callback that its caller runs at once, inside the initializer of the const it
/// reads. The program throws a `ReferenceError`.
#[test]
fn limit_a_callback_run_at_once_in_its_own_initializer() {
    for (initializer, end) in [
        ("[input].map(() => {", "  });"),
        ("(function () {", "  }).call(null);"),
        ("new (function () {", "  })();"),
    ] {
        let source = format!(
            "function page(input) {{\n  const q = {initializer}\n    @consume(q);\n{end}\n}}\n"
        );
        assert!(facts(&source).is_some(), "{source}");
    }
}

#[test]
fn a_cast_or_a_class_field_reads_the_value_and_a_type_does_not() {
    let ts = |body: &str| facts_of(Language::TypeScript, &page(body)).is_some();
    for read in ["q as string", "<string>q", "q satisfies string", "q!"] {
        let body = format!("  const run = () => {{\n    @eval({read});\n  }};\n");
        assert!(ts(&body), "{read}");
    }
    assert!(!ts(
        "  const run = () => {\n    @eval(input as typeof q);\n  };\n"
    ));
    let field = |declared: &str| {
        ts(&format!(
            "  const run = () => {{\n    return class {{\n      @{declared} = q;\n    }};\n  }};\n"
        ))
    };
    assert_eq!((field("copy"), field("declare copy")), (true, false));
}

#[test]
fn a_member_write_through_a_cast_refuses_the_reads() {
    let read = |write: &str| {
        let body = format!("  {write}\n  const run = () => {{\n    @eval(q);\n  }};\n");
        facts_of(Language::TypeScript, &page(&body)).is_some()
    };
    assert!(read("use((q as any).x);"));
    for write in ["(q as any).x = 1;", "(<any>q).x = 1;", "q!.x = 1;"] {
        assert!(!read(write), "{write}");
    }
}

#[test]
fn inside_its_own_value_a_function_that_can_run_later_reads_the_const() {
    let own = |value: &str| {
        facts(&format!(
            "function page(input) {{\n  const q = {value};\n}}\n"
        ))
        .is_some()
    };
    assert!(own("{\n    show() {\n      @eval(q);\n    },\n  }"));
    assert!(!own("{\n    get show() {\n      @eval(q);\n    },\n  }"));
    assert!(own("wrap(function* () {\n    @eval(q);\n  })"));
    // A callback may run later, as in `const stop = subscribe(() => stop())`.
    assert!(own("wrap(function () {\n    @eval(q);\n  })"));
    assert!(!own("(function () {\n    @eval(q);\n  })()"));
}
