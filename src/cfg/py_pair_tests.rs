//! One row per condition of the pair certificate: pairs that fail exactly that one, beside a certified pair.
use super::*;
use crate::languages::Language;

/// The conditions that the pair (definition `name` at its `nth` occurrence in `f`, use on `line`) fails.
/// `records`: the solver's definitions as (name, occurrence); without them, the owner's stores and formals.
fn failed(
    source: &str,
    (name, nth): (&str, usize),
    line: usize,
    records: Option<&[(&str, usize)]>,
) -> String {
    let parsed = ParsedFile::parse("a.py", source, Language::Python).unwrap();
    let functions = parsed.all_functions();
    let owner = functions
        .iter()
        .find(|f| parsed.dfg_owner_name(f).as_deref() == Some("f"))
        .unwrap();
    let mut names = PyNames::of(&parsed, *owner, parsed.unwrap_decorated(*owner));
    let byte = |name: &str, nth: usize| {
        let word = |at: &(usize, &str)| {
            let edge = |c: Option<char>| !c.is_some_and(|c| c == '_' || c.is_alphanumeric());
            edge(source[..at.0].chars().last()) && edge(source[at.0 + name.len()..].chars().next())
        };
        source.match_indices(name).filter(word).nth(nth).unwrap().0
    };
    let mut list: Vec<(String, usize)> = Vec::new();
    match records {
        Some(records) => list.extend(records.iter().map(|&(n, nth)| (n.to_owned(), byte(n, nth)))),
        None => {
            for (name, stores) in &names.stores {
                list.extend(stores.iter().map(|s| (name.clone(), s.byte)));
            }
            list.extend(names.formals.iter().map(|(n, &b)| (n.clone(), b)));
        }
    }
    names.transfer(list.iter().map(|(name, byte)| (name.as_str(), *byte)));
    let path = AccessPath::simple(name);
    let failed = names.conditions((&path, byte(name, nth)), (&path, line));
    failed
        .iter()
        .map(|c| c.name())
        .collect::<Vec<_>>()
        .join(" ")
}

fn check(rows: &[(&str, (&str, usize), usize, &str)]) {
    for &(source, definition, line, expected) in rows {
        assert_eq!(failed(source, definition, line, None), expected, "{source}");
    }
}

#[test]
fn p1_both_ends_are_the_bare_name() {
    let source = "def f(a):\n  a.x = 1\n  return a\n";
    let parsed = ParsedFile::parse("a.py", source, Language::Python).unwrap();
    let owner = parsed.all_functions()[0];
    let mut names = PyNames::of(&parsed, owner, owner);
    names.transfer([("a", 6)].into_iter());
    let (bare, field) = (AccessPath::simple("a"), AccessPath::from_expr("a.x"));
    let ask = |from, to| names.conditions((from, 6), (to, 3));
    assert!(ask(&bare, &bare).is_empty());
    for (from, to) in [(&field, &bare), (&bare, &field), (&field, &field)] {
        assert_eq!(ask(from, to), BTreeSet::from([Failed::Storage]));
    }
    assert_eq!(
        ask(&bare, &AccessPath::simple("b")),
        BTreeSet::from([Failed::Storage])
    );
}

#[test]
fn p2_and_p3_the_definition() {
    check(&[
        ("def f(a):\n  x = a\n  return x\n", ("x", 0), 3, ""),
        (
            "def f(a):\n  x = 1\n  g(lambda: (x := 2))\n  return x\n",
            ("x", 1),
            4,
            "def_not_own",
        ),
        (
            "def f(a):\n  x = 1\n  def h():\n    x = 2\n  return x\n",
            ("x", 1),
            5,
            "def_not_own",
        ),
        (
            "def f(a):\n  x, x = a\n  return x\n",
            ("x", 0),
            3,
            "def_written_twice",
        ),
        (
            "def f(a):\n  x = x = a\n  return x\n",
            ("x", 1),
            3,
            "def_written_twice",
        ),
        (
            "def f(a):\n  for x, x in a:\n    g(x)\n",
            ("x", 0),
            3,
            "def_written_twice",
        ),
        (
            "def f(a):\n  import x.y, x.z\n  return x\n",
            ("x", 0),
            3,
            "def_written_twice",
        ),
        // The same name in two statements, and a store beside a read of it.
        (
            "def f(a):\n  x = a\n  x = x + 1\n  return x\n",
            ("x", 1),
            4,
            "",
        ),
        ("def f(a):\n  x += a\n  return x\n", ("x", 0), 3, ""),
        (
            "def f(a):\n  import m.x as x\n  return x\n",
            ("x", 1),
            3,
            "",
        ),
        (
            "def f(a):\n  x: int\n  return x\n",
            ("x", 0),
            3,
            "def_not_own",
        ),
    ]);
}

#[test]
fn p4_and_p5_the_name() {
    check(&[
        (
            "def f(a):\n  h = a\n  def h(): pass\n  return h\n",
            ("h", 0),
            4,
            "nested_def_name",
        ),
        (
            "def f(a):\n  h = a\n  def k(): pass\n  return h\n",
            ("h", 0),
            4,
            "",
        ),
        (
            "def f(a):\n  x = \u{e9}\n  return x\n",
            ("x", 0),
            3,
            "spelling",
        ),
        ("def f(a):\n  x = '\u{e9}'\n  return x\n", ("x", 0), 3, ""),
        (
            "def f(__a):\n  g()\n  return __a\n",
            ("__a", 0),
            3,
            "spelling",
        ),
        (
            "def f(_C__a):\n  g()\n  return _C__a\n",
            ("_C__a", 0),
            3,
            "spelling",
        ),
        (
            "def f(_a, a__b):\n  g()\n  return _a, a__b\n",
            ("_a", 0),
            3,
            "",
        ),
        (
            "def f(_a, a__b):\n  g()\n  return _a, a__b\n",
            ("a__b", 0),
            3,
            "",
        ),
    ]);
}

#[test]
fn p6_every_read_on_the_line_is_the_owners_and_runs_there() {
    let read = |line: &str, expected: &str| {
        let source = format!("def f(a, c):\n  g()\n  {line}\n");
        assert_eq!(failed(&source, ("a", 0), 3, None), expected, "{line}");
    };
    for (line, expected) in [
        ("return a", ""),
        ("return c.a, g(a=1), 'a'", "no_read"),
        ("return [c for a in c]", "no_read"),
        ("return [a for a in c]", "read_shadowed"),
        ("return [a for c in a]", ""),
        ("return [c for c in a if a for a in c]", "read_shadowed"),
        ("return {a: 1 for c in c if a}", ""),
        // A target that is an attribute or an index binds no name: its parts are read.
        ("return [a for g.x in c]", ""),
        ("return [c for a.x in c]", ""),
        ("return [a for g[a] in c]", ""),
        ("return [c for a[0] in c]", ""),
        ("return [c for (g, [a.x, *c[a]]) in c]", ""),
        ("return [c for (a, a.x) in c]", "read_shadowed"),
        ("return (c for a.x in c)", "read_genexp"),
        ("return [a for c in g(a for a in c)]", "read_shadowed"),
        ("return (a for c in c)", "read_genexp"),
        ("return (c for c in a)", ""),
        ("return (c for c in c if a)", "read_genexp"),
        ("return (c for c in c for d in a)", "read_genexp"),
        ("return ([a for c in c] for c in c)", "read_genexp"),
        ("return [(c for c in a) for c in c]", ""),
        ("return lambda: a", "read_lambda"),
        ("return lambda c=a: c", ""),
        ("return lambda a: a", "read_shadowed"),
        ("return lambda *a, c=a: a", "read_shadowed"),
        ("return (lambda: a for c in c)", "read_lambda"),
        ("return a, lambda: a", "read_lambda"),
        ("x: a = 1", "read_annotation"),
        ("x: g(lambda: a) = 1", "read_lambda"),
        ("x: 'c' = a", ""),
        // Of a nested function: decorators and defaults run here, annotations maybe, the body does not.
        ("def h(p=a): pass", ""),
        ("def h(p: a): pass", "read_annotation"),
        ("def h(p: c = a): pass", ""),
        ("def h() -> a: pass", "read_annotation"),
        ("def h[T: a](): pass", "read_typeparam"),
        ("def h(): return a", "read_nested"),
        ("def h(p=a): return a", "read_nested"),
        ("def h(p=a): return c", ""),
        ("def h(a): pass", "no_read"),
    ] {
        read(line, expected);
    }
    check(&[
        (
            "def f(a):\n  g()\n  @d(a)\n  def h(): pass\n",
            ("a", 0),
            3,
            "",
        ),
        // The line of a nested body is no line of the owner's.
        (
            "def f(a):\n  g()\n  def h(p=a):\n    return a\n",
            ("a", 0),
            4,
            "read_nested",
        ),
        // Its own function's name, formals and stores are not the owner's, at any depth.
        (
            "def f(a):\n  g()\n  def h():\n    def a(): pass\n    import a\n  return a\n",
            ("a", 0),
            6,
            "",
        ),
        // A file that names `eval` counts every spelling as a read elsewhere; not here.
        (
            "def f(a):\n  eval('')\n  return g(a=1)\n",
            ("a", 0),
            3,
            "no_read",
        ),
    ]);
}

#[test]
fn p7_a_read_after_a_store_of_the_same_statement() {
    check(&[
        (
            "def f(a, i):\n  g()\n  i, a[i] = 0, 1\n",
            ("i", 0),
            3,
            "read_after_store",
        ),
        (
            "def f(a, i):\n  g()\n  i = a[i] = 0\n",
            ("i", 0),
            3,
            "read_after_store",
        ),
        ("def f(a, i):\n  g()\n  a[i], i = 0, 1\n", ("i", 0), 3, ""),
        ("def f(a, i):\n  g()\n  i, b = a[i], 1\n", ("i", 0), 3, ""),
        ("def f(a, i):\n  g()\n  i += a[i]\n", ("i", 0), 3, ""),
    ]);
}

#[test]
fn p8_the_records_of_a_name_are_its_stores() {
    let row = |body: &str, definition, line, records: &[(&str, usize)], expected: &str| {
        let source = format!("def f(a):\n{body}");
        assert_eq!(
            failed(&source, definition, line, Some(records)),
            expected,
            "{body}"
        );
    };
    let two = "  x = a\n  x = 1\n  return x\n";
    row(two, ("x", 0), 4, &[("a", 0), ("x", 0), ("x", 1)], "");
    row(two, ("x", 0), 4, &[("a", 0), ("x", 0)], "transfer_missing");
    row(
        two,
        ("x", 0),
        4,
        &[("a", 0), ("x", 0), ("x", 1), ("x", 2)],
        "transfer_fabricated",
    );
    row(two, ("a", 0), 2, &[("x", 0), ("x", 1)], "transfer_formal");
    row(two, ("a", 0), 2, &[("a", 0)], "");
    // Another name's records say nothing about this one, and a record in a nested body is no record.
    row(two, ("a", 0), 2, &[("a", 0), ("x", 2)], "");
    let nested = "  x = a\n  def h():\n    x = 2\n  return x\n";
    row(nested, ("x", 0), 5, &[("a", 0), ("x", 0), ("x", 1)], "");
}

#[test]
fn formals_of_every_form() {
    for (parameters, expected) in [
        ("a, /, b=1, *c, d, **e", "a b c d e"),
        ("a: int, b: int = 1, *c: int, d: int, **e: int", "a b c d e"),
        ("self, *, a", "a self"),
    ] {
        let source = format!("def f({parameters}):\n  pass\n");
        let parsed = ParsedFile::parse("a.py", &source, Language::Python).unwrap();
        let owner = parsed.all_functions()[0];
        let names = PyNames::of(&parsed, owner, owner);
        let got: Vec<_> = names.formals.keys().map(String::as_str).collect();
        assert_eq!(got.join(" "), expected);
    }
}
