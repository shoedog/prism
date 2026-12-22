//! Unit rows for the S4W predicates (`py_weaken.rs`): the write census forms, `dominated`,
//! `followsBreak`, `owned(L)` and the pass-only block.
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

fn rows(source: &str, p: &str) -> Vec<(usize, bool)> {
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
    let kills = [2, 3, 4, 5, 6, 8, 9, 10, 14, 16, 17, 18, 19, 20, 21, 23, 30];
    let mut want: Vec<(usize, bool)> = kills.iter().map(|l| (*l, true)).collect();
    want.extend([(25, false), (27, false), (29, false)]);
    want.sort();
    assert_eq!(got, want);
}

#[test]
fn census_of_a_field_path_kills_only_through_its_prefixes() {
    let source = "\
def f(x):
    x.a = 1
    x.a.b = 1
    x.b = 1
    x[0] = 1
    x = 1
    y.a = 1
";
    assert_eq!(
        rows(source, "x.a"),
        [(2, true), (3, false), (4, false), (5, false), (6, true)]
    );
    // A plain path sees only the rebinding.
    assert_eq!(rows(source, "x"), [(6, true)]);
}

#[test]
fn pass_only_blocks() {
    let source = "\
def f(c):
    if c:
        pass
    if c:
        # note
        pass
        pass
    if c:
        ...
    if c:
        'doc'
    if c:
        pass
        x = 1
";
    let parsed = parse(source);
    let o = owner(&parsed);
    let block = |line| {
        find(o, "if_statement", line)
            .unwrap()
            .child_by_field_name("consequence")
    };
    assert!(pass_only(block(2)));
    assert!(pass_only(block(4)));
    assert!(!pass_only(block(8)));
    assert!(!pass_only(block(10)));
    assert!(!pass_only(block(12)));
}

#[test]
fn owned_breaks_skip_nested_loop_bodies_and_scopes() {
    let source = "\
def f(xs, ys):
    for v in xs:
        if v:
            break
        for w in ys:
            break
        else:
            break
        def g():
            for z in ys:
                break
";
    let parsed = parse(source);
    let l = find(owner(&parsed), "for_statement", 2).unwrap();
    let lines: Vec<usize> = owned_breaks(l).into_iter().map(first).collect();
    assert_eq!(lines, [4, 8]);
}

/// `dominated(B, L)` for the break on `line` of the loop on line 2, path `x`.
fn dominated_at(source: &str, line: usize) -> bool {
    let parsed = parse(source);
    let o = owner(&parsed);
    let l = find(o, "for_statement", 2)
        .or_else(|| find(o, "while_statement", 2))
        .unwrap();
    let c = census(&parsed, o, &path("x"), &path("x"));
    let b = find(o, "break_statement", line).unwrap();
    dominated(&c, b, Some(l), None)
}

#[test]
fn dominated_counts_earlier_writes_and_passed_headers() {
    let before = "def f(xs):\n    for v in xs:\n        x = 1\n        if v:\n            break\n";
    assert!(dominated_at(before, 5));
    let after = "def f(xs):\n    for v in xs:\n        if v:\n            break\n        x = 1\n";
    assert!(!dominated_at(after, 4));
    let walrus = "def f(xs):\n    for v in xs:\n        if (x := v):\n            break\n";
    assert!(dominated_at(walrus, 4));
    let with = "def f(xs):\n    for v in xs:\n        with g() as x:\n            break\n";
    assert!(dominated_at(with, 4));
    let target = "def f(xs):\n    for x in xs:\n        if x:\n            break\n";
    assert!(dominated_at(target, 4));
    let elif = "def f(xs):\n    for v in xs:\n        if v:\n            pass\n        elif (x := v):\n            break\n";
    assert!(dominated_at(elif, 6));
    // A later elif's walrus does not dominate an earlier arm.
    let later = "def f(xs):\n    for v in xs:\n        if v:\n            break\n        elif (x := v):\n            pass\n";
    assert!(!dominated_at(later, 4));
    // A nested loop's header is passed without counting.
    let nested = "def f(xs):\n    for v in xs:\n        for x in v:\n            pass\n        else:\n            break\n";
    assert!(!dominated_at(nested, 6));
    let except = "def f(xs):\n    for v in xs:\n        try:\n            g()\n        except E as x:\n            break\n";
    assert!(dominated_at(except, 6));
    // A conditional write is not a domination.
    let conditional =
        "def f(xs):\n    for v in xs:\n        if v:\n            x = 1\n        break\n";
    assert!(!dominated_at(conditional, 5));
}

/// `followsBreak(L, D)` for the loop on line 2 and the def statement on `def_line`, path `x`.
fn follows_at(source: &str, def_line: usize) -> bool {
    let parsed = parse(source);
    let o = owner(&parsed);
    let l = find(o, "while_statement", 2)
        .or_else(|| find(o, "for_statement", 2))
        .unwrap();
    let c = census(&parsed, o, &path("x"), &path("x"));
    let start = parsed.line_start_byte(def_line);
    let db = start + parsed.source[start..].len() - parsed.source[start..].trim_start().len();
    follows_break(o, &c, l, &owned_breaks(l), db)
}

#[test]
fn follows_break_scans_later_siblings_and_climbs_if_and_with_only() {
    let direct =
        "def f(n):\n    while True:\n        x = n\n        if x > n:\n            break\n";
    assert!(follows_at(direct, 3));
    let killed = "def f(n):\n    while True:\n        x = n\n        x = 0\n        if x:\n            break\n";
    assert!(!follows_at(killed, 3));
    let abrupt = "def f(n):\n    while True:\n        x = n\n        return x\n        break\n";
    assert!(!follows_at(abrupt, 3));
    let climbed = "def f(n, c, d):\n    while True:\n        if c:\n            x = 1\n        if d:\n            break\n";
    assert!(follows_at(climbed, 4));
    let with =
        "def f(n, d):\n    while True:\n        with g():\n            x = 1\n        break\n";
    assert!(follows_at(with, 4));
    let try_body = "def f(n):\n    while True:\n        try:\n            x = 1\n        finally:\n            pass\n        break\n";
    assert!(!follows_at(try_body, 4));
    // The break below `t` is dominated by a write after the def.
    let dominated = "def f(n, d):\n    while True:\n        x = n\n        if d:\n            x = 0\n            break\n";
    assert!(!follows_at(dominated, 3));
    // A def outside the loop's body never follows a break.
    let outside = "def f(n):\n    while True:\n        break\n    x = 1\n";
    assert!(!follows_at(outside, 4));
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
    let moves = [(key("f"), Class::W1)];
    assert_eq!(
        trace_line(false, Class::K1, "t.py", "f", &key("f"), "killed"),
        "py-weaken\tK1\tt.py\tf\tx@2:0\tx@5:0\tkilled"
    );
    assert_eq!(twins(&labels, &moves), BTreeSet::from([key("f")]));
    let alone: Labels = [(key("f"), FlowConfidence::Exact)].into_iter().collect();
    assert!(twins(&alone, &moves).is_empty());
}
