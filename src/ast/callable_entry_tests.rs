use super::*;
use crate::languages::Language;

/// The entry of the first callable whose first row holds `head`.
fn entry(path: &str, language: Language, source: &str, head: &str) -> (Vec<usize>, Option<usize>) {
    let parsed = ParsedFile::parse(path, source, language).unwrap();
    assert_eq!(parsed.parse_error_count, 0, "{source}");
    let row = source.lines().position(|line| line.contains(head)).unwrap();
    let functions = parsed.all_functions();
    let mut found = functions.iter().filter(|f| f.start_position().row == row);
    let callable = *found.next().expect("no callable starts there");
    let entry = parsed.callable_entry(&callable);
    let first = parsed.statements_in_function(&callable);
    if entry.first.is_some() {
        assert_eq!(
            entry.first,
            first.first().map(|(line, _)| *line),
            "{source}"
        );
    }
    (entry.rows.into_iter().collect(), entry.first)
}

/// Every wrapper kind of every language whose formals have a definition, as the first statement.
/// A wrapper that is a statement node keeps its row; the others give their header rows.
#[test]
fn a_leading_wrapper_gives_its_header() {
    use Language::*;
    for (language, source, want) in [
        (
            Python,
            "def f(a):\n    with g(a) as b:\n        h(b)\n",
            (vec![2], Some(3)),
        ),
        (
            Python,
            "async def f(a):\n    async with g(a) as b:\n        h(b)\n",
            (vec![2], Some(3)),
        ),
        (
            Python,
            "def f(a):\n    with (\n        g(a) as b,\n        c,\n    ):\n        h(b)\n",
            (vec![2, 3, 4, 5], Some(6)),
        ),
        (
            Python,
            "def f(a):\n    with g(a):\n        with h(a):\n            pass\n    i(a)\n",
            (vec![2, 3], Some(5)),
        ),
        (
            JavaScript,
            "function f(a) {\n  with (g(a)) {\n    h(a);\n  }\n}\n",
            (vec![2], Some(3)),
        ),
        (
            JavaScript,
            "function f(a) {\n  l: for (;;) {\n    h(a);\n  }\n}\n",
            (vec![], Some(2)),
        ),
        (
            TypeScript,
            "function f(a: string) {\n  l: for (;;) {\n    h(a);\n  }\n}\n",
            (vec![], Some(2)),
        ),
        (C, "int f(int a) {\nl:\n  g(a);\n}\n", (vec![], Some(2))),
        (
            C,
            "int f(int a) {\n  [[likely]] g(a);\n}\n",
            (vec![2], Some(2)),
        ),
        (
            Cpp,
            "int f(int a) {\n  [[likely]] g(a);\n}\n",
            (vec![2], Some(2)),
        ),
        (
            Rust,
            "fn f(a: i32) {\n    while g(a) {\n        h(a);\n    }\n}\n",
            (vec![], Some(2)),
        ),
        (
            Rust,
            "fn f(a: i32) {\n    unsafe {\n        h(a);\n    }\n}\n",
            (vec![], Some(2)),
        ),
    ] {
        let head = source.lines().next().unwrap();
        assert_eq!(
            entry("a", language, source, head),
            want,
            "{language:?}\n{source}"
        );
    }
}

#[test]
fn definitions_before_the_first_statement_are_not_entered() {
    let python =
        "def f(a):\n    def g():\n        h(a)\n\n    class K:\n        x = a\n\n    i(a)\n";
    assert_eq!(
        entry("a", Language::Python, python, "def f"),
        (vec![], Some(8))
    );
    let js = "function f(a) {\n  function g() {\n    h(a);\n  }\n  i(a);\n}\n";
    assert_eq!(
        entry("a", Language::JavaScript, js, "function f"),
        (vec![], Some(5))
    );
}

#[test]
fn an_expression_body_is_entered_and_a_returned_callable_is_not() {
    for (source, want) in [
        ("const f = (a) =>\n  g(\n    a,\n  );\n", vec![2, 3, 4]),
        ("const f = (a) => (\n  g(a)\n);\n", vec![1, 2, 3]),
        (
            "const f = (a) =>\n  g(() => {\n    h(a);\n  }, a);\n",
            vec![2, 4],
        ),
        ("const f = (a) => (b) => {\n  h(a);\n};\n", vec![]),
        (
            "const f = (a) =>\n  async (b) => {\n    h(a);\n  };\n",
            vec![],
        ),
        (
            "const f = (a) => (\n  function* (b) {\n    h(a);\n  }\n);\n",
            vec![],
        ),
    ] {
        assert_eq!(
            entry("a", Language::JavaScript, source, "const f"),
            (want, None),
            "{source}"
        );
    }
}

#[test]
fn a_formal_is_found_by_its_bytes() {
    let source = "function o(x) {\n  return ({ a, b: c, d = g() }, [e]) => {\n    let l = x;\n    return l;\n  };\n}\n";
    let parsed = ParsedFile::parse("a.js", source, Language::JavaScript).unwrap();
    // The row of the callable that declares the name standing after `before`.
    let owner = |before: &str| {
        let at = source.find(before).unwrap() + before.len();
        let callable = parsed.callable_of_formal(at..at + 1);
        callable.map(|c| c.start_position().row + 1)
    };
    assert_eq!(owner("function o("), Some(1));
    assert_eq!(owner("({ "), Some(2));
    assert_eq!(owner("b: "), Some(2));
    // No definition: a property name, a computed default, an array pattern. No formal: a local.
    assert_eq!(owner("a, "), None);
    assert_eq!(owner("c, "), None);
    assert_eq!(owner(", ["), None);
    assert_eq!(owner("let "), None);
}
