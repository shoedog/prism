//! Unit rows for the S4W predicates (`py_weaken.rs`): the write census forms and the
//! comprehension-bound use exclusion.
use super::*;
use crate::ast::ParsedFile;

fn path(spelling: &str) -> AccessPath {
    let mut parts = spelling.split('.');
    AccessPath {
        base: parts.next().unwrap().to_string(),
        fields: parts.map(str::to_string).collect(),
    }
}

fn parse(source: &str) -> ParsedFile {
    let parsed = ParsedFile::parse("t.py", source, Language::Python).unwrap();
    assert_eq!(parsed.parse_error_count, 0, "{source}");
    parsed
}

fn find<'t>(n: Node<'t>, kind: &str, line: usize) -> Option<Node<'t>> {
    if n.kind() == kind && first(n) == line {
        return Some(n);
    }
    named(n).into_iter().find_map(|c| find(c, kind, line))
}

fn owner(parsed: &ParsedFile) -> Node<'_> {
    find(parsed.tree.root_node(), "function_definition", 1).unwrap()
}

fn rows(source: &str, p: &str) -> Vec<usize> {
    let parsed = parse(source);
    census(&parsed, owner(&parsed), &path(p), &path(p)).rows()
}

#[test]
fn census_counts_one_row_per_write_form() {
    let source = "\
def f(v, r, t):
    x = 1
    a, (x, b) = t
    [x, *y] = t
    *x, = t
    for x in r:
        pass
    (x := 3)
    [(x := i) for i in r]
    with g() as x:
        pass
    try:
        pass
    except E as x:
        pass
    del x
    import x
    import a.b as x
    from m import x
    from m import y as x
    def x():
        pass
    class x:
        pass
    global x
    match v:
        case [x, *_]:
            pass
    x: int
    x += 1
    y = x
    [x for x in r]
    lambda: (x := 1)
    x.y = 1
    print(x)
";
    let mut got = rows(source, "x");
    got.sort();
    let want = [
        2, 3, 4, 5, 6, 8, 9, 10, 14, 16, 17, 18, 19, 20, 21, 23, 25, 27, 29, 30,
    ];
    assert_eq!(got, want);
}

#[test]
fn census_of_a_field_path_counts_stores_rooted_at_its_base() {
    let source = "\
def f(x):
    x.a = 1
    x.a.b = 1
    x.b = 1
    x[0] = 1
    x = 1
    y.a = 1
";
    assert_eq!(rows(source, "x.a"), [2, 3, 4, 5, 6]);
    // A plain path sees only the rebinding.
    assert_eq!(rows(source, "x"), [6]);
}

/// `comprehension_bound` for the identifier `x` on `line` (the first one on that line).
fn bound_at(source: &str, line: usize) -> bool {
    let parsed = parse(source);
    let o = owner(&parsed);
    let cx = Cx {
        parsed: &parsed,
        owner: o,
        chains: Vec::new(),
    };
    let start = parsed.line_start_byte(line);
    let col = parsed.source[start..].find('x').unwrap();
    cx.comprehension_bound(start + col, "x")
}

#[test]
fn comprehension_bound_uses_are_the_comprehension_scope_only() {
    let source = "\
def f(a, rows):
    y = [x for v in a]
    y = [v
         for v in x]
    y = [x
         for x in a]
    y = {k: x
         for k, (x, z) in rows}
    y = (v for v in a
         if x)
    y = (v for x in a
         if x)
    y = [[v for x in r]
         for r in x]
    y = [x
         for r in a
         for x in r]
    y = [v for v in [w for w in a]
         if [x for x in v]]
    return x
";
    // Not bound: an element of a comprehension that binds other names, the first iterable.
    assert!(!bound_at(source, 2));
    assert!(!bound_at(source, 4));
    // Bound: the element, a tuple target, an `if` clause, the target itself.
    assert!(bound_at(source, 5));
    assert!(bound_at(source, 6));
    assert!(bound_at(source, 7));
    assert!(!bound_at(source, 10));
    assert!(bound_at(source, 12));
    // The outer first iterable is the owner's even below a comprehension that binds `x` inside.
    assert!(!bound_at(source, 14));
    // A later clause binds it for the element.
    assert!(bound_at(source, 15));
    assert!(bound_at(source, 17));
    assert!(bound_at(source, 19));
    assert!(!bound_at(source, 20));
}

#[test]
fn twins_keep_a_group_that_would_merge_two_cfg_incomplete_records() {
    let loc = |function: &str, line| VarLocation {
        file: "t.py".into(),
        function: function.into(),
        function_start_line: 1,
        line,
        path: path("x"),
        start_byte: 0,
        end_byte: 0,
        kind: crate::data_flow::VarAccessKind::Def,
    };
    let key = |function: &str| (loc(function, 2), loc(function, 5));
    let cfg = FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete);
    let labels: Labels = [(key("f"), FlowConfidence::Exact), (key("g"), cfg)]
        .into_iter()
        .collect();
    let moves = [(key("f"), Class::K1)];
    assert_eq!(
        trace_line(false, Class::K1, "t.py", "f", &key("f"), "killed"),
        "py-weaken\tK1\tt.py\tf\tx@2:0\tx@5:0\tkilled"
    );
    assert_eq!(twins(&labels, &moves), BTreeSet::from([key("f")]));
    let alone: Labels = [(key("f"), FlowConfidence::Exact)].into_iter().collect();
    assert!(twins(&alone, &moves).is_empty());
}
