//! The Python file-object proof counts bindings in the scope that owns the name (#1014 part B),
//! not across the whole file. Every `// SINK` line is classified; the answer is `py-output` or
//! nothing, in source order.

use super::*;

fn answers(source: &str, name: &str) -> Vec<Option<&'static str>> {
    let parsed = ParsedFile::parse("t", source, Language::Python).unwrap();
    source
        .lines()
        .enumerate()
        .filter(|(_, l)| l.contains("// SINK") || l.contains("# SINK"))
        .map(|(i, _)| {
            let ids = parsed.identifiers_on_line(i + 1);
            let id = ids
                .iter()
                .find(|n| parsed.node_text(n) == name)
                .unwrap_or_else(|| panic!("no identifier {name} on line {}", i + 1));
            SinkClassifier::default()
                .classify("t", &parsed, *id, name, &[])
                .map(|h| h.rule())
        })
        .collect()
}

const FIRES: Option<&str> = Some("py-output");

#[test]
fn two_functions_each_holding_a_file_write_both_clear() {
    let s = "def a(p, data):\n    with open(p, 'wb') as f:\n        f.write(data)  # SINK\n\
             def b(p, data):\n    with open(p, 'wb') as f:\n        f.write(data)  # SINK\n";
    assert_eq!(answers(s, "write"), [None, None]);
    let assigned = "def a(p, d):\n    f = open(p, 'w')\n    f.write(d)  # SINK\n\
                    def b(p, d):\n    f = open(p, 'w')\n    f.write(d)  # SINK\n";
    assert_eq!(answers(assigned, "write"), [None, None]);
}

#[test]
fn a_name_bound_twice_in_its_scope_keeps_firing() {
    let twice = "def a(p, c, d):\n    with open(p) as f:\n        pass\n    f = c\n    f.write(d)  # SINK\n\
                 def b(p, d):\n    with open(p, 'w') as f:\n        f.write(d)  # SINK\n";
    assert_eq!(answers(twice, "write"), [FIRES, None]);
    let param = "def a(f, p, d):\n    with open(p) as f:\n        f.write(d)  # SINK\n";
    assert_eq!(answers(param, "write"), [FIRES]);
}

#[test]
fn a_nonlocal_or_global_rebinding_keeps_firing() {
    let nonlocal = "def outer(p, c, d):\n    with open(p) as f:\n        def g():\n            nonlocal f\n            f = c\n        g()\n        f.write(d)  # SINK\n";
    assert_eq!(answers(nonlocal, "write"), [FIRES]);
    let global = "def g(c):\n    global f\n    f = c\ndef a(p, d):\n    with open(p) as f:\n        f.write(d)  # SINK\n";
    assert_eq!(answers(global, "write"), [FIRES]);
}

#[test]
fn a_captured_single_binding_is_a_file_object() {
    // The enclosing function binds `f` once, to open(); a nested read sees that binding, and a
    // rebinding through `nonlocal` is vetoed above, so the nested write is a file write.
    let s = "def a(p, d):\n    with open(p, 'w') as f:\n        def w():\n            f.write(d)  # SINK\n        w()\n\
             def b(p, d):\n    with open(p, 'w') as f:\n        f.write(d)  # SINK\n";
    assert_eq!(answers(s, "write"), [None, None]);
}

#[test]
fn a_sibling_function_with_another_binding_does_not_decide() {
    let s = "def a(f, d):\n    f.write(d)  # SINK\n\
             def b(p, d):\n    with open(p, 'w') as f:\n        f.write(d)  # SINK\n\
             def c(conn, d):\n    f = conn.session()\n    f.write(d)  # SINK\n";
    assert_eq!(answers(s, "write"), [FIRES, None, FIRES]);
}

#[test]
fn module_level_and_function_level_bindings_are_separate() {
    let s = "f = open('log', 'a')\ndef a(p, d):\n    with open(p, 'w') as f:\n        f.write(d)  # SINK\n\
             def b(d):\n    f.write(d)  # SINK\n";
    assert_eq!(answers(s, "write"), [None, None]);
    let rebound = "f = open('log', 'a')\nf = None\ndef b(d):\n    f.write(d)  # SINK\n";
    assert_eq!(answers(rebound, "write"), [FIRES]);
    let shadow = "f = open('log', 'a')\ndef b(f, d):\n    f.write(d)  # SINK\n";
    assert_eq!(answers(shadow, "write"), [FIRES]);
}

#[test]
fn only_a_with_target_or_assignment_of_a_maker_call_counts() {
    let lines = "def a(p, d):\n    for f in open(p):\n        f.write(d)  # SINK\n";
    assert_eq!(
        answers(lines, "write"),
        [FIRES],
        "a line of a file is a str"
    );
    let tuple = "def a(p, d):\n    with open(p) as (f, g):\n        f.write(d)  # SINK\n";
    assert_eq!(answers(tuple, "write"), [FIRES]);
    let comp = "def a(p, d):\n    return [f.write(d) for f in open(p)]  # SINK\n";
    assert_eq!(answers(comp, "write"), [FIRES]);
    let other = "def a(c, d):\n    with c.session() as f:\n        f.write(d)  # SINK\n";
    assert_eq!(answers(other, "write"), [FIRES]);
    let exc = "def a(p, d):\n    try:\n        pass\n    except open(p) as f:\n        f.write(d)  # SINK\n";
    assert_eq!(answers(exc, "write"), [FIRES]);
}

#[test]
fn an_import_proven_zipfile_is_a_file_object_for_write_only() {
    let with = "import zipfile\ndef a(p, n):\n    with zipfile.ZipFile(p, 'w') as z:\n        z.write(n, n)  # SINK\n";
    assert_eq!(answers(with, "write"), [None]);
    let from = "from zipfile import ZipFile as Z\ndef a(p, n):\n    z = Z(p, 'w')\n    z.write(n)  # SINK\n";
    assert_eq!(answers(from, "write"), [None]);
    let send =
        "import zipfile\ndef a(p, n):\n    z = zipfile.ZipFile(p, 'w')\n    z.send(n)  # SINK\n";
    assert_eq!(
        answers(send, "send"),
        [FIRES],
        "send is not a ZipFile method"
    );
    let lookalike = "from mylib import ZipFile\ndef a(p, n):\n    z = ZipFile(p, 'w')\n    z.write(n)  # SINK\n";
    assert_eq!(answers(lookalike, "write"), [FIRES]);
    let unimported = "def a(p, n):\n    z = ZipFile(p, 'w')\n    z.write(n)  # SINK\n";
    assert_eq!(answers(unimported, "write"), [FIRES]);
    let shadow = "import zipfile\ndef a(p, n):\n    zipfile = object()\n    z = zipfile.ZipFile(p, 'w')\n    z.write(n)  # SINK\n";
    assert_eq!(answers(shadow, "write"), [FIRES]);
}

#[test]
fn every_binding_a_maker_is_a_file_object() {
    let two = "def a(p, q, d):\n    with open(p, 'wb') as f:\n        f.write(d)  # SINK\n    with open(q, 'wb') as f:\n        f.write(d)  # SINK\n";
    assert_eq!(answers(two, "write"), [None, None]);
    let mixed = "def a(p, q, d):\n    f = open(p, 'w')\n    f.write(d)  # SINK\n    with open(q, 'w') as f:\n        f.write(d)  # SINK\n";
    assert_eq!(answers(mixed, "write"), [None, None]);
    // Both bindings are file objects, and ZipFile.write is a file write: accepted for write.
    let zip = "import zipfile\ndef a(p, q, d):\n    with open(p) as f:\n        pass\n    with zipfile.ZipFile(q, 'w') as f:\n        f.write(d)  # SINK\n";
    assert_eq!(answers(zip, "write"), [None]);
    // send has no ZipFile member, so the zipfile binding is not a maker there.
    let zsend = "import zipfile\ndef a(p, q, d):\n    with open(p) as f:\n        pass\n    with zipfile.ZipFile(q, 'w') as f:\n        f.send(d)  # SINK\n";
    assert_eq!(answers(zsend, "send"), [FIRES]);
}

#[test]
fn one_non_maker_binding_in_the_scope_keeps_firing() {
    let none = "def a(p, d):\n    with open(p) as f:\n        f.write(d)  # SINK\n    f = None\n";
    assert_eq!(answers(none, "write"), [FIRES]);
    let looped = "def a(p, fs, d):\n    with open(p) as f:\n        f.write(d)  # SINK\n    for f in fs:\n        pass\n";
    assert_eq!(answers(looped, "write"), [FIRES]);
    let param = "def a(f, p, d):\n    with open(p) as f:\n        f.write(d)  # SINK\n";
    assert_eq!(answers(param, "write"), [FIRES]);
    let other = "def a(p, c, d):\n    with open(p) as f:\n        f.write(d)  # SINK\n    with c.other() as f:\n        pass\n";
    assert_eq!(answers(other, "write"), [FIRES]);
    let unpack =
        "def a(p, c, d):\n    with open(p) as f:\n        f.write(d)  # SINK\n    f, g = c\n";
    assert_eq!(answers(unpack, "write"), [FIRES]);
    let walrus = "def a(p, c, d):\n    with open(p) as f:\n        f.write(d)  # SINK\n    if (f := c):\n        pass\n";
    assert_eq!(answers(walrus, "write"), [FIRES]);
    let aug = "def a(p, c, d):\n    with open(p) as f:\n        f.write(d)  # SINK\n    f += c\n";
    assert_eq!(answers(aug, "write"), [FIRES]);
    let imp = "def a(p, d):\n    with open(p) as f:\n        f.write(d)  # SINK\n    import f\n";
    assert_eq!(answers(imp, "write"), [FIRES]);
    let nested = "def a(p, c, d):\n    with open(p) as f:\n        def g():\n            nonlocal f\n            f = c\n        f.write(d)  # SINK\n    with open(p) as f:\n        pass\n";
    assert_eq!(answers(nested, "write"), [FIRES]);
}
