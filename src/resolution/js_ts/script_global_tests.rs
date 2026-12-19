//! #891 (D2) PR #1095: direct rows for the script-global facts. `GlobalWrites` is the writer
//! inventory the certificate reads, `functions` the classic-script declaration list, and
//! `is_classic_script` the gate; each row names the source form it pins.
use super::*;
use crate::languages::Language;

fn parse(path: &str, src: &str) -> ParsedFile {
    let lang = Language::from_path(path).unwrap();
    ParsedFile::parse(path, src, lang).unwrap()
}

fn gw(src: &str) -> GlobalWrites {
    global_writes(&parse("a.js", src))
}

fn names(src: &str) -> Vec<String> {
    gw(src).names.into_iter().collect()
}

/// Rows of `(source, written names)` for a file that must not be `any` or `dynamic`.
fn rows(path: &str, cases: &[(&str, &[&str])]) {
    let mut failed = Vec::new();
    for (src, want) in cases {
        let got = global_writes(&parse(path, src));
        let got_names: Vec<&str> = got.names.iter().map(String::as_str).collect();
        if got_names != *want || got.any || got.dynamic {
            failed.push(format!("{src:?}: got {got:?}, want names {want:?}"));
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

#[test]
fn each_bare_writer_form_records_its_name() {
    rows(
        "a.js",
        &[
            ("foo = 1;\n", &["foo"]),
            ("foo += 1;\n", &["foo"]),
            ("foo++;\n", &["foo"]),
            ("--foo;\n", &["foo"]),
            ("delete foo;\n", &["foo"]),
            ("[a, b] = xs;\n", &["a", "b"]),
            ("({ a, b: c } = o);\n", &["a", "c"]),
            // A default value's names count too (over-approximation).
            ("[a = d] = xs;\n", &["a", "d"]),
            ("for (x of xs) {}\n", &["x"]),
            ("for (x in o) {}\n", &["x"]),
            ("for ([p, q] of xs) {}\n", &["p", "q"]),
            // A top-level `var` head of a classic script is a global.
            ("for (var v of xs) {}\n", &["v"]),
            // `let`/`const` heads and function-local `var` heads are local.
            ("for (let l of xs) {}\n", &[]),
            ("for (const c of xs) {}\n", &[]),
            ("function f(xs) { for (var v of xs) {} }\n", &[]),
        ],
    );
}

#[test]
fn each_global_object_write_records_the_property_name() {
    rows(
        "a.js",
        &[
            ("globalThis.n1 = 1;\n", &["n1"]),
            ("window.n2 = 1;\n", &["n2"]),
            ("self.n3 = 1;\n", &["n3"]),
            ("global.n4 = 1;\n", &["n4"]),
            ("top.n5 = 1;\n", &["n5"]),
            ("parent.n6 = 1;\n", &["n6"]),
            ("frames.n7 = 1;\n", &["n7"]),
            ("window.n8++;\n", &["n8"]),
            ("window.n9 += 1;\n", &["n9"]),
            ("delete window.n10;\n", &["n10"]),
            ("window['n11'] = 1;\n", &["n11"]),
            ("window[\"n12\"] = 1;\n", &["n12"]),
            ("for (window.n13 of xs) {}\n", &["n13"]),
            ("({ k: window.n14 } = o);\n", &["n14"]),
            // The chain's root decides; the last property is the recorded name.
            ("window.a.n15 = 1;\n", &["n15"]),
            ("window.a['n16'] = 1;\n", &["n16"]),
            ("(window).n17 = 1;\n", &["n17"]),
            // A non-global root is no global write.
            ("foo.n18 = 1;\n", &[]),
            ("foo().n19 = 1;\n", &[]),
            ("foo.a.n20 = 1;\n", &[]),
            ("new Foo().n21 = 1;\n", &[]),
        ],
    );
}

#[test]
fn typescript_wrappers_on_a_global_root_are_seen_through() {
    rows(
        "a.ts",
        &[
            ("(window as any).n1 = 1;\n", &["n1"]),
            ("window!.n2 = 1;\n", &["n2"]),
            ("(window as any)['n3'] = 1;\n", &["n3"]),
        ],
    );
}

#[test]
fn top_level_this_is_the_global_object_until_rebound() {
    rows(
        "a.js",
        &[
            ("this.n1 = 1;\n", &["n1"]),
            ("this['n2'] = 1;\n", &["n2"]),
            // An arrow keeps the global `this`.
            ("const f = () => { this.n3 = 1; };\n", &["f", "n3"]),
            // A function, a method and a class body rebind it.
            ("function f() { this.n4 = 1; }\n", &[]),
            ("const o = { m() { this.n5 = 1; } };\n", &["o"]),
            ("class C { m() { this.n6 = 1; } }\n", &["C"]),
            ("class D { static { this.n7 = 1; } }\n", &["D"]),
        ],
    );
}

#[test]
fn unknown_property_keys_make_the_writes_unknown() {
    for src in [
        "window[name] = 1;\n",
        "window[`k`] = 1;\n",
        "window['a\\u0062'] = 1;\n",
        "window[a + b]++;\n",
        "this[name] = 1;\n",
    ] {
        let got = gw(src);
        assert!(got.any, "{src:?}: {got:?}");
    }
    // A private name on a global object names no global.
    let got = gw("window.#p = 1;\n");
    assert!(!got.any || got.names.is_empty(), "{got:?}");
}

#[test]
fn script_declarations_bind_globals_and_module_declarations_do_not() {
    rows(
        "a.js",
        &[
            ("var v;\n", &["v"]),
            ("var a = 1, b = 2;\n", &["a", "b"]),
            ("var { d, e: f } = o;\n", &["d", "f"]),
            ("let l = 1;\n", &["l"]),
            ("const c = 1;\n", &["c"]),
            ("class K {}\n", &["K"]),
            ("if (x) { var inner = 1; }\n", &["inner"]),
            // A block-level function of a script is a global var (Annex B).
            ("{ function blockFn() {} }\n", &["blockFn"]),
            ("{ function* blockGen() {} }\n", &["blockGen"]),
            // Lexical declarations in a block and everything in a function are local.
            ("{ let l; const c = 1; class K {} }\n", &[]),
            ("function f() { var v; let l; { function g() {} } }\n", &[]),
            // A top-level function declaration is the target, not a write.
            ("function top() {}\n", &[]),
            ("function* topGen() {}\n", &[]),
            // A comment inside a declaration is no declarator.
            ("var a, /* note */ b;\n", &["a", "b"]),
        ],
    );
    // A module binds no global by declaration (a write through the global object still counts).
    rows(
        "a.js",
        &[
            ("var v;\nexport {};\n", &[]),
            ("class K {}\nexport {};\n", &[]),
            ("globalThis.w = 1;\nexport {};\n", &["w"]),
        ],
    );
    // A TypeScript abstract class is a global of a script.
    rows("a.ts", &[("abstract class Ab {}\n", &["Ab"])]);
}

#[test]
fn an_escaping_global_object_or_this_makes_the_writes_unknown() {
    for src in [
        "const g = globalThis;\n",
        "var w = window;\n",
        "f(window);\n",
        "f(global);\n",
        "x = window;\n",
        "x += globalThis;\n",
        "const t = this;\n",
        "f(this);\n",
        "const a = c ? window : 1;\n",
        "const a = c ? 1 : window;\n",
        "const a = window || b;\n",
        "const a = b && globalThis;\n",
        "const a = b ?? window;\n",
        "const a = (window);\n",
        "return_(window);\n",
        "[window];\n",
        "({ k: window });\n",
        "const f = () => window;\n",
        "const h = hel\\u0070er;\n",
    ] {
        let got = gw(src);
        assert!(got.any, "{src:?}: {got:?}");
    }
    let ts = global_writes(&parse(
        "a.ts",
        "const a = window as any;\nconst b = window!;\n",
    ));
    assert!(ts.any, "{ts:?}");
}

#[test]
fn reads_and_tests_of_a_global_object_do_not_make_the_writes_unknown() {
    rows(
        "a.js",
        &[
            ("window.x;\n", &[]),
            ("window.f();\n", &[]),
            ("window['k'];\n", &[]),
            ("typeof window;\n", &[]),
            ("window === undefined;\n", &[]),
            ("window || b;\n", &[]),
            ("c ? window : 1;\n", &[]),
            ("c ? 1 : window;\n", &[]),
            ("if (window) {}\n", &[]),
            ("while (window) {}\n", &[]),
            ("do {} while (window);\n", &[]),
            ("for (; window; ) {}\n", &[]),
            ("switch (window) {}\n", &[]),
            ("!window;\n", &[]),
            ("const a = typeof window;\n", &["a"]),
            ("const a = window.x;\n", &["a"]),
            ("const a = c ? window.x : 1;\n", &["a"]),
            ("const a = window === b;\n", &["a"]),
            ("this.x;\n", &[]),
            ("typeof this;\n", &[]),
            // A write of the name itself is the name, not an escape.
            ("window = 1;\n", &["window"]),
            ("window += 1;\n", &["window"]),
            // A rebound `this` and a non-global spelling never escape.
            ("function f() { return this; }\n", &[]),
            ("const o = { m() { return f(this); } };\n", &["o"]),
            ("f(self);\n", &[]),
            ("f(top);\n", &[]),
        ],
    );
}

#[test]
fn eval_with_and_function_are_dynamic_by_spelling() {
    for src in [
        "eval(s);\n",
        "function g() { eval(s); }\n",
        "with (o) { x(); }\n",
        "new Function(s);\n",
        "const F = Function;\n",
    ] {
        let got = gw(src);
        assert!(got.dynamic, "{src:?}: {got:?}");
    }
    for src in ["o.eval(s);\n", "o.Function;\n", "'eval';\n", "// eval\n"] {
        let got = gw(src);
        assert!(!got.dynamic, "{src:?}: {got:?}");
    }
}

#[test]
fn an_escaped_spelling_makes_the_writes_unknown() {
    let got = gw("hel\\u0070er = 1;\n");
    assert!(got.any, "{got:?}");
    let got = gw("var ok = 1;\n");
    assert!(!got.any && !got.dynamic, "{got:?}");
}

#[test]
fn a_parse_error_counts_every_identifier_as_written() {
    let got = gw("function broken( {\nvar a = b;\n");
    assert!(
        ["broken", "a", "b"].iter().all(|n| got.names.contains(*n)),
        "{got:?}"
    );
    // A parse error in one statement still records the name of a later write-free line.
    assert!(names("foo bar baz(\n").contains(&"baz".to_string()));
    // A clean file records only its writes.
    assert!(names("var a = b;\n") == ["a"]);
}

#[test]
fn extract_keys_only_js_family_files() {
    let files: BTreeMap<String, ParsedFile> = [
        ("a.js", "x = 1;\n"),
        ("b.ts", "y = 1;\n"),
        ("c.tsx", "z = 1;\n"),
        ("d.jsx", "w = 1;\n"),
        ("e.py", "q = 1\n"),
    ]
    .into_iter()
    .map(|(p, s)| (p.to_string(), parse(p, s)))
    .collect();
    let got = extract(files.iter());
    let keys: Vec<_> = got.keys().map(String::as_str).collect();
    assert_eq!(keys, ["a.js", "b.ts", "c.tsx", "d.jsx"]);
    assert!(got["a.js"].names.contains("x"));
}

#[test]
fn functions_lists_top_level_declarations_of_classic_scripts_only() {
    let f = |path: &str, src: &str| functions(&parse(path, src));
    let got = f(
        "a.js",
        "function one() {}\nfunction* two() {}\nvar three = function () {};\nfunction wrap() { function inner() {} }\n{ function block() {} }\n",
    )
    .unwrap();
    let got: Vec<_> = got.iter().map(|(n, l)| (n.as_str(), *l)).collect();
    assert_eq!(got, [("one", 1), ("two", 2), ("wrap", 4)]);
    assert_eq!(f("a.js", "var x = 1;\n"), Some(BTreeSet::new()));
    // A module, a CommonJS file, a parse error and a non-JS file have no list.
    assert_eq!(f("a.js", "export function one() {}\n"), None);
    assert_eq!(
        f("a.js", "function one() {}\nmodule.exports = one;\n"),
        None
    );
    assert_eq!(f("a.cjs", "function one() {}\n"), None);
    assert_eq!(f("a.js", "function one() {}\nfunction broken( {\n"), None);
    assert_eq!(f("a.py", "def one():\n    pass\n"), None);
}

#[test]
fn classic_script_gate_reads_identifiers_only() {
    let classic = |path: &str, src: &str| is_classic_script(&parse(path, src));
    // The words in a string, a comment, a property or a method name are no CommonJS.
    for src in [
        "var s = 'require exports module';\n",
        "var s = \"module.exports\";\n",
        "var s = `require`;\n",
        "// require('x'); module.exports = 1; exports.a = 1;\n",
        "/* module */\n",
        "o.require('x');\n",
        "o.module.exports = 1;\n",
        "o.exports = 1;\n",
        "var o = { require: 1, exports: 2, module: 3 };\n",
        "class K { require() {} exports() {} module() {} }\n",
        "async function f() { await g(); }\n",
        "var a = async () => await g();\n",
    ] {
        assert!(classic("a.js", src), "{src:?}");
    }
    // A bare identifier spelling, import.meta, top-level await, an escape and an error are not.
    for src in [
        "require('x');\n",
        "module.exports = 1;\n",
        "exports.a = 1;\n",
        "var { require } = o;\n",
        "var o = { require };\n",
        "import.meta.url;\n",
        "await g();\n",
        "hel\\u0070er();\n",
        "function broken( {\n",
        "import x from 'y';\n",
        "export {};\n",
    ] {
        assert!(!classic("a.js", src), "{src:?}");
    }
    assert!(!classic("a.cjs", "var x = 1;\n"));
    // `.cts` has no extension mapping, so the language is given.
    let cts = ParsedFile::parse("a.cts", "var x = 1;\n", Language::TypeScript).unwrap();
    assert!(!is_classic_script(&cts));
    assert!(classic("a.ts", "namespace N { export function f() {} }\n"));
    assert!(classic("a.tsx", "var x = <div/>;\n"));
    assert!(classic("a.jsx", "var x = <div/>;\n"));
}
