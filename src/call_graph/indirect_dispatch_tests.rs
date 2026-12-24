//! Level 2 (dispatch tables): which callees are read as a C table, and where the search for
//! its initializer ends (#1174).

use super::*;
use crate::languages::Language;

/// The functions Level 2 and the other indirect levels name for calls inside `run`.
fn run_targets(lang: Language, path: &str, src: &str) -> Vec<String> {
    let mut files = BTreeMap::new();
    files.insert(
        path.to_string(),
        ParsedFile::parse(path, src, lang).unwrap(),
    );
    let cg = CallGraph::build(&files);
    let mut out: Vec<String> = cg
        .calls
        .iter()
        .filter(|(id, _)| id.name == "run")
        .flat_map(|(_, sites)| sites.iter())
        .filter(|s| s.origin == CallSiteOrigin::IndirectResolution)
        .map(|s| s.callee_name.clone())
        .collect();
    out.sort();
    out.dedup();
    out
}

const PREAMBLE: &str = "typedef void (*fn_t)(int);\n\
void h1(int x) {}\nvoid h2(int x) {}\nvoid helper(void) {}\n";

fn c_targets(body: &str) -> Vec<String> {
    run_targets(Language::C, "a.c", &format!("{PREAMBLE}{body}"))
}

/// Every row that does not give `want`, so that one run names them all.
fn assert_rows(rows: &[(&str, &str)], want: &[&str]) {
    let wrong: Vec<_> = rows
        .iter()
        .map(|(row, body)| (*row, c_targets(body)))
        .filter(|(_, got)| got != want)
        .collect();
    assert!(wrong.is_empty(), "want {want:?}: {wrong:#?}");
}

#[test]
fn level2_reads_every_table_form_that_holds_an_initializer() {
    let rows = [
        (
            "many lines, comments and an address",
            "static fn_t t[] = {\n    h1, /* one */\n    &h2, // two\n};\nvoid run(int i) {\n    t[i](1);\n}\n",
        ),
        (
            "brace on the next line",
            "static fn_t t[] =\n{\n    h1, h2,\n};\nvoid run(int i) {\n    t[i](1);\n}\n",
        ),
        (
            "designated entries",
            "static const fn_t t[2] = {\n    [0] = h1,\n    [1] = h2,\n};\nvoid run(int i) {\n    t[i](1);\n}\n",
        ),
        (
            "function pointer array declarator called through the pointer",
            "void (*t[])(int) = { h1, h2 };\nvoid run(int i) {\n    (*t[i])(1);\n}\n",
        ),
        (
            "the element in parentheses",
            "static fn_t t[] = { h1, h2 };\nvoid run(int i) {\n    (t[i])(1);\n}\n",
        ),
        (
            "const pointers, a sized array and an attribute",
            "void (*const t[sizeof(int[2])])(int) __attribute__((unused)) = { h1, h2 };\nvoid run(int i) {\n    t[i](1);\n}\n",
        ),
        (
            "rows of a struct array",
            "struct row { const char *n; fn_t proc[1]; };\nstatic struct row t[] = {\n    {\"a[0] = {\", {h1}},\n    {\"b\", {h2}},\n};\nvoid run(int i) {\n    t[i].proc[0](1);\n}\n",
        ),
        (
            "preprocessor lines inside the table",
            "static fn_t t[] = {\n#ifdef ONE\n    h1,\n#endif\n    h2,\n};\nvoid run(int i) {\n    t[i](1);\n}\n",
        ),
        (
            "table in another function of the file",
            "void setup(void) {\n    static fn_t t[] = { h1, h2 };\n}\nvoid run(int i) {\n    t[i](1);\n}\n",
        ),
        (
            "compound literal stored in a member",
            "struct s { fn_t *ops; };\nvoid run(struct s *p, int i) {\n    p->ops = (fn_t[]){ h1, h2 };\n    p->ops[i](1);\n}\n",
        ),
        (
            "compound literal stored in a pointer",
            "void run(int i) {\n    fn_t *t = (fn_t[]){ h1, h2 };\n    t[i](1);\n}\n",
        ),
    ];
    assert_rows(&rows, &["h1", "h2"]);
}

#[test]
fn level2_reads_cpp_static_member_and_new_tables() {
    let src = format!(
        "{PREAMBLE}struct C {{ static fn_t t[]; void go(int i); }};\nfn_t C::t[] = {{ h1, h2 }};\n\
         void run(int i) {{\n    t[i](1);\n    C::t[i](1);\n}}\n"
    );
    assert_eq!(run_targets(Language::Cpp, "a.cc", &src), ["h1", "h2"]);

    let src = format!(
        "{PREAMBLE}void run(int i) {{\n    fn_t *t = new fn_t[2]{{ h1, h2 }};\n    t[i](1);\n}}\n"
    );
    assert_eq!(run_targets(Language::Cpp, "a.cc", &src), ["h1", "h2"]);
}

#[test]
fn level2_opens_nothing_without_an_initializer_of_that_name() {
    let rows = [
        (
            "the call line itself",
            "void run(fn_t *cleanups, int i) {\n    int pending[4];\n    pending[i] = cleanups[i]();\n    if (pending[i]) {\n        helper();\n    }\n}\n",
        ),
        (
            "declared and not initialised, assigned later",
            "void run(int i) {\n    fn_t t[2];\n    t[0] = h1;\n    helper();\n    t[i](1);\n}\n",
        ),
        (
            "a comparison",
            "void run(fn_t *t, int i) {\n    if (t[i] == h1) {\n        helper();\n    }\n    t[i](1);\n}\n",
        ),
        (
            "a longer name that holds the table's name",
            "static fn_t my_t[] = { h1 };\nstatic fn_t t2[] = { h2 };\nvoid run(fn_t *t, int i) {\n    t[i](1);\n}\n",
        ),
        (
            "a member of the same name",
            "struct s { fn_t *t; };\nvoid setup(struct s *p) {\n    p->t = (fn_t[]){ h1 };\n}\nvoid run(fn_t *t, int i) {\n    t[i](1);\n}\n",
        ),
        (
            "a string that looks like a table",
            "void run(fn_t *t, int i) {\n    puts(\"t[] = { h1\");\n    helper();\n    t[i](1);\n}\n",
        ),
        (
            "a comment that looks like a table",
            "/* fn_t t[] = { h1 }; */\n// t[] = { h2 };\nvoid run(fn_t *t, int i) {\n    t[i](1);\n}\n",
        ),
        (
            "a bracket inside a string in the callee",
            "void run(int i) {\n    pick(\"t[0] = {\")(1);\n    helper();\n}\n",
        ),
        (
            "an element given a call's result",
            "void run(fn_t *t, int i) {\n    t[0] = make(h1);\n    helper();\n    t[i](1);\n}\n",
        ),
        (
            "an element given a call on a compound literal, in parentheses",
            "void run(fn_t *t, int i) {\n    t[0] = (pick((struct arg){ h1 }));\n    t[i](1);\n}\n",
        ),
        (
            "braces that do not balance, an opening brace in each #if arm",
            "void run(int i) {\n    t[i](1);\n}\nstatic struct row t[] = {\n#ifdef FAST\n    { h1, {\n#else\n    { h2, {\n#endif\n    0 } },\n};\n",
        ),
    ];
    assert_rows(&rows, &[]);
}

#[test]
fn level2_search_ends_where_the_initializer_ends() {
    let rows = [
        (
            "a brace in a string",
            "static const struct { const char *n; fn_t f; } t[] = {\n    {\"{\", h1},\n};\nvoid run(int i) {\n    t[i](1);\n    helper();\n}\n",
        ),
        (
            "a brace in a comment",
            "static fn_t t[] = {\n    /* } */\n    h1,\n    // {\n};\nvoid run(int i) {\n    t[i](1);\n    helper();\n}\n",
        ),
        (
            "a brace in a character literal",
            "static const struct { char c; fn_t f; } t[] = {\n    {'{', h1},\n};\nvoid run(int i) {\n    t[i](1);\n    helper();\n}\n",
        ),
        (
            "a second initializer of another name on the line",
            "static fn_t t[] = { h1 }, u[] = { h2 };\nvoid run(int i) {\n    t[i](1);\n}\n",
        ),
        (
            "code after the closing brace on the same line",
            "void run(int i) {\n    fn_t t[] = { h1 }; helper(); h2(1);\n    t[i](1);\n}\n",
        ),
    ];
    assert_rows(&rows, &["h1"]);
}

#[test]
fn level2_is_not_applied_outside_c_and_cpp() {
    let rows = [
        (
            Language::Python,
            "a.py",
            "def echo(m=None): return m\ndef color(): return 1\n\ndef run(gen):\n    i = cast(\"Callable[[], list]\", gen)()\n    echo(i)\n    color()\n",
        ),
        // A registry filled by decorators: no table literal to read.
        (
            Language::Python,
            "a.py",
            "def run(app):\n    @app.template_filter()\n    def my_reverse(s): return s[::-1]\n    assert app.filters[\"my_reverse\"] == my_reverse\n    assert app.filters[\"my_reverse\"](\"ab\") == \"ba\"\n    app.add_template_filter(my_reverse, \"r\")\n",
        ),
        // A dict literal called by key. No target today; a later rule may resolve it.
        (
            Language::Python,
            "a.py",
            "def color(c): return c\n\ndef run(a, v):\n    CONVERTED: dict[str, object] = {\n        \"color\": partial(color, command=\"c\"),\n    }\n    return CONVERTED[a](v)\n",
        ),
        // A literal array called by index. No target today; a later rule may resolve it.
        (
            Language::TypeScript,
            "a.ts",
            "function run() {\n    const fail = (): never => { throw new Error(); };\n    const f = [fail];\n    fail();\n    f[0]();\n}\n",
        ),
        (
            Language::Go,
            "a.go",
            "package p\nfunc h1() {}\nfunc run(i int) {\n\tt := []func(){h1}\n\tt[i]()\n}\n",
        ),
    ];
    let wrong: Vec<_> = rows
        .iter()
        .map(|(lang, path, src)| (*lang, run_targets(*lang, path, src)))
        .filter(|(_, got)| !got.is_empty())
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}
