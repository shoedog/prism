//! Level 2 dispatch-table targets are checked at each source call span.

use super::*;
use crate::languages::Language;

const PREAMBLE: &str = "typedef void (*fn_t)(int);\n\
void h1(int x) {}\nvoid h2(int x) {}\nvoid helper(void) {}\n";
const BOTH: &[&str] = &["h1", "h2"];
const ONE: &[&str] = &["h1"];
const TWO: &[&str] = &["h2"];
const NONE: &[&str] = &[];

fn check(lang: Language, source: &str, expected: &[(&str, &[&str])]) -> Vec<String> {
    let path = match lang {
        Language::C => "a.c",
        Language::Cpp => "a.cc",
        Language::Go => "a.go",
        Language::Python => "a.py",
        _ => "a.ts",
    };
    let files = BTreeMap::from([(
        path.to_owned(),
        ParsedFile::parse(path, source, lang).unwrap(),
    )]);
    let graph = CallGraph::build(&files);
    let mut cursor = 0;
    let mut wrong = Vec::new();
    for &(call, want) in expected {
        let start = cursor + source[cursor..].find(call).expect(call);
        cursor = start + call.len();
        let sites = graph
            .calls
            .values()
            .flatten()
            .filter(|site| site.start_byte == start && site.end_byte == cursor);
        let mut saw_source = false;
        let mut got = BTreeSet::new();
        for site in sites {
            match site.origin {
                CallSiteOrigin::Source => saw_source = true,
                CallSiteOrigin::IndirectResolution => {
                    got.insert(site.callee_name.as_str());
                }
                _ => {}
            }
        }
        if !saw_source || got.iter().copied().collect::<Vec<_>>() != want {
            wrong.push(format!(
                "{call} at {start}, source={saw_source}, want {want:?}, got {got:?}"
            ));
        }
    }
    wrong
}

type Row = (
    &'static str,
    &'static str,
    &'static [(&'static str, &'static [&'static str])],
);

fn check_rows(lang: Language, rows: &[Row]) {
    let mut wrong = Vec::new();
    for &(row, body, expected) in rows {
        let source = format!("{PREAMBLE}{body}");
        wrong.extend(
            check(lang, &source, expected)
                .into_iter()
                .map(|s| format!("{row}: {s}")),
        );
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn level2_c_table_values() {
    check_rows(Language::C, &[
        ("multiline braces, comments and address",
         "static fn_t t[] =\n{\n h1, /* one */\n &h2, // two\n};\nvoid run(int i) { t[i](1); }",
         &[("t[i](1)", BOTH)]),
        ("designated indices",
         "static const fn_t t[2] = { [0] = h1, [1] = h2 }; void run(int i) { t[i](1); }",
         &[("t[i](1)", BOTH)]),
        ("function-pointer declarator and callee wrappers",
         "void (*t[])(int) = { h1, h2 }; void run(int i) { (*t[i])(1); (t[i])(1); }",
         &[("(*t[i])(1)", BOTH), ("(t[i])(1)", BOTH)]),
        ("space in the declarator",
         "void ( *t[])(int) = { h1, h2 }; void run(int i) { t[i](1); }",
         &[("t[i](1)", BOTH)]),
        ("comment in the declarator",
         "void (/* cb */ *t[])(int) = { h1, h2 }; void run(int i) { t[i](1); }",
         &[("t[i](1)", BOTH)]),
        ("const pointers, an array bound and an attribute",
         "void (*const t[sizeof(int[2])])(int) __attribute__((unused)) = { h1, h2 }; void run(int i) { t[i](1); }",
         &[("t[i](1)", BOTH)]),
        ("nested rows",
         "struct row { const char *n; fn_t proc[1]; }; static struct row t[] = {{\"a[0] = {\", {h1}}, {\"b\", {h2}}}; void run(int i) { t[i].proc[0](1); }",
         &[("t[i].proc[0](1)", BOTH)]),
        ("only the selected designator, including field after subscript",
         "struct row { fn_t other, cb; }; struct row t[] = {{.other=h2, .cb=h1}, {.other=h2}}; void run(int i) { t[i].cb(1); t[i].other(1); }",
         &[("t[i].cb(1)", ONE), ("t[i].other(1)", TWO)]),
        ("literal braces and another declarator",
         "struct { char c; fn_t f; } t[] = {{'{', h1}}, u[] = {{'}', h2}}; void run(int i) { t[i].f(1); u[i].f(1); }",
         &[("t[i].f(1)", ONE), ("u[i].f(1)", TWO)]),
        ("brace in a comment and code after the initializer",
         "void run(int i) { fn_t t[] = { /* } */ h1 }; helper(); h2(1); t[i](1); }",
         &[("t[i](1)", ONE)]),
        ("wrapped compound literal and cast",
         "void run(int i) { fn_t *t = ((fn_t[]){ (fn_t)h1, &h2 }); t[i](1); }",
         &[("t[i](1)", BOTH)]),
        ("pointer to an array compound literal",
         "void run(int i) { fn_t (*const t)[2] = &(fn_t[2]){h1, h2}; (*t)[i](1); }",
         &[("(*t)[i](1)", BOTH)]),
        ("second subscript",
         "fn_t t[][2] = {{ h1, h2 }}; void run(int i, int j) { t[i][j](1); }",
         &[("t[i][j](1)", BOTH)]),
    ]);
}

#[test]
fn level2_c_field_positions() {
    check_rows(Language::C, &[
        ("Redis-style typedef row",
         "typedef struct { char *key; fn_t set, get, present; } Row; Row t[] = {{\"a\", h1, h2, h2}}; void run(int i) { t[i].set(1); t[i].get(1); t[i].present(1); }",
         &[("t[i].set(1)", ONE), ("t[i].get(1)", TWO), ("t[i].present(1)", TWO)]),
        ("tag, multiple declarators and comment",
         "struct Row { int a, b; fn_t f, g; }; struct Row t[] = {{0, 0, /* selected */ h1, h2}}; void run(int i) { t[i].f(1); }",
         &[("t[i].f(1)", ONE)]),
        ("inline struct and named bit field",
         "struct { unsigned mode:1; fn_t f, g; } t[] = {{1, h1, h2}}; void run(int i) { t[i].f(1); }",
         &[("t[i].f(1)", ONE)]),
        ("array with inner braces",
         "struct Row { fn_t earlier[1]; fn_t f; }; struct Row t[] = {{{h2}, h1}}; void run(int i) { t[i].f(1); }",
         &[("t[i].f(1)", ONE)]),
        ("overridden row and field initializers",
         "struct Row { fn_t f; }; struct Row t[1] = {[0]={h2}, [0]={.f=h2, .f=h1}}; void run(int i) { t[i].f(1); }",
         &[("t[i].f(1)", ONE)]),
        ("mix of positional, designated and resumed positional rows",
         "struct Row { fn_t first, f, last; }; struct Row t[] = {{h2, h1, h2}, {.last=h2, .f=h1}, {.first=h1, h2, h1}}; void run(int i) { t[i].f(1); }",
         &[("t[i].f(1)", BOTH)]),
        ("positional continuation after a designator",
         "typedef struct { fn_t first, f, last; } Row; Row t[] = {{.first=h2, h1, h2}}; void run(int i) { t[i].f(1); }",
         &[("t[i].f(1)", ONE)]),
        ("a scoped tag shadows and then restores the outer tag",
         "struct Row { fn_t f, g; }; void run(int i) { { struct Row { fn_t g, f; }; struct Row t[] = {{h2, h1}}; t[i].f(1); } struct Row t[] = {{h2, h1}}; t[i].f(1); }",
         &[("t[i].f(1)", ONE), ("t[i].f(1)", TWO)]),
        ("forward typedef follows its tag definition",
         "typedef struct Row Row; struct Row { fn_t f, g; }; Row t[] = {{h1, h2}}; void run(int i) { t[i].f(1); }",
         &[("t[i].f(1)", ONE)]),
        ("a named aggregate before the field is explicitly braced",
         "struct Ops { fn_t g; }; struct Row { struct Ops ops; fn_t f; }; struct Row t[] = {{{h2}, h1}}; void run(int i) { t[i].f(1); t[i].ops.g(1); }",
         &[("t[i].f(1)", ONE), ("t[i].ops.g(1)", NONE)]),
    ]);
}

#[test]
fn level2_c_refuses_uncertain_field_positions() {
    check_rows(Language::C, &[
        ("no same-file definition",
         "External t[] = {{h2, h1}}; void run(int i) { t[i].f(1); }",
         &[("t[i].f(1)", NONE)]),
        ("designators alone do not need a same-file definition",
         "External t[] = {{.g=h2, .f=h1}, {.g=h2, h2}}; void run(int i) { t[i].f(1); }",
         &[("t[i].f(1)", ONE)]),
        ("multiple definitions",
         "struct Row { fn_t f, g; }; struct Row { fn_t g, f; }; struct Row t[] = {{h2, h1}}; void run(int i) { t[i].f(1); }",
         &[("t[i].f(1)", NONE)]),
        ("a parse error in the struct",
         "struct Row { fn_t g, f; int bad @; }; struct Row t[] = {{h2, h1}}; void run(int i) { t[i].f(1); }",
         &[("t[i].f(1)", NONE)]),
        ("a preprocessor branch in the struct",
         "struct Row {\n#ifdef EXTRA\n fn_t g;\n#endif\n fn_t f; }; struct Row t[] = {{h2, h1}}; void run(int i) { t[i].f(1); }",
         &[("t[i].f(1)", NONE)]),
        ("anonymous struct before the selected field",
         "struct Row { struct { fn_t g; }; fn_t f; }; struct Row t[] = {{{h2}, h1}}; void run(int i) { t[i].f(1); }",
         &[("t[i].f(1)", NONE)]),
        ("anonymous union before the selected field",
         "struct Row { union { fn_t g; int n; }; fn_t f; }; struct Row t[] = {{{h2}, h1}}; void run(int i) { t[i].f(1); }",
         &[("t[i].f(1)", NONE)]),
        ("array without inner braces alongside a valid row",
         "struct Row { fn_t earlier[1]; fn_t f; }; struct Row t[] = {{h1, h2}, {{h2}, h1}}; void run(int i) { t[i].f(1); }",
         &[("t[i].f(1)", ONE)]),
        ("nested struct without inner braces",
         "struct Ops { fn_t g; }; struct Row { struct Ops ops; fn_t f; }; struct Row t[] = {{h2, h1}}; void run(int i) { t[i].f(1); }",
         &[("t[i].f(1)", NONE)]),
        ("array without row braces",
         "struct Row { fn_t g, f; }; struct Row t[] = {h2, {h1}}; void run(int i) { t[i].f(1); }",
         &[("t[i].f(1)", NONE)]),
    ]);
}

#[test]
fn level2_cpp_field_positions() {
    check_rows(Language::Cpp, &[
        ("bare struct name",
         "struct Row { fn_t g, f; }; Row t[] = {{h2, h1}}; void run(int i) { t[i].f(1); }",
         &[("t[i].f(1)", ONE)]),
        ("base subobject before the fields",
         "struct Base { fn_t g; }; struct Row : Base { fn_t f; }; Row t[] = {{{h2}, h1}}; void run(int i) { t[i].f(1); }",
         &[("t[i].f(1)", NONE)]),
        ("same-spelled static member does not consume an initializer",
         "struct Row { static fn_t s; fn_t g, f; }; Row t[] = {{h2, h1}}; void run(int i) { t[i].f(1); }",
         &[("t[i].f(1)", ONE)]),
        ("nearer struct hides an outer typedef",
         "using Fn = void (*)(int); typedef struct { Fn f, g; } Row; void run(int i) { struct Row { Fn g, f; }; Row t[] = {{h2, h1}}; t[i].f(1); }",
         &[("t[i].f(1)", ONE)]),
    ]);
}

#[test]
fn level2_binds_the_visible_declaration() {
    check_rows(Language::C, &[
        ("parameter shadows global",
         "fn_t t[] = {h1}; void run(fn_t *t, int i) { (t[i])(1); }",
         &[("(t[i])(1)", NONE)]),
        ("before, during and after a block shadow on the same line",
         "fn_t t[] = {h1}; void run(int i) { t[i](1); { fn_t t[1]; t[i](1); } t[i](1); }",
         &[("t[i](1)", ONE), ("t[i](1)", NONE), ("t[i](1)", ONE)]),
        ("a later declarator is invisible to the earlier initializer",
         "fn_t t[] = {h1}; void run(int i) { int x = (t[i](1), 0), *t = &x; (void)t; }",
         &[("t[i](1)", ONE)]),
        ("for initializer shadows the global",
         "fn_t t[] = {h1}; void run(int i) { for (fn_t t[] = {h2}; i; --i) t[0](1); t[0](1); }",
         &[("t[0](1)", TWO), ("t[0](1)", ONE)]),
        ("table in another function and a later global",
         "void setup(void) { static fn_t t[] = {h1}; } void run(fn_t *t, int i) { t[i](1); } fn_t t[] = {h2};",
         &[("t[i](1)", NONE)]),
        ("unrelated struct with a bracket on its initializer line",
         "struct holder { int x; fn_t f; }; void make(int a[]) { struct holder t = { a[0], h1 }; } void run(fn_t *t, int i) { t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("receiver member assignment",
         "struct s { fn_t *ops; }; void run(struct s *p, int i) { p->ops = (fn_t[]){h1,h2}; p->ops[i](1); }",
         &[("p->ops[i](1)", NONE)]),
        ("other spellings and member with the same name",
         "fn_t my_t[] = {h1}, t2[] = {h2}; struct s {fn_t *t;}; void setup(struct s *p) { p->t = (fn_t[]){h1}; } void run(fn_t *t, int i) { t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("element writes and comparison",
         "void run(int i) { fn_t t[2]; t[0] = h1; if (t[i] == h1) helper(); t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("pointer table replaced after its initializer",
         "void run(int i) { fn_t *t = (fn_t[]){h1}; t = (fn_t[]){h2}; t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("assignment after declaration",
         "void run(int i) { fn_t *t; t = (fn_t[]){h1}; t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("typedef pointer to array parsed as an assignment expression",
         "void run(int i) { fn_t (*t)[2] = &(fn_t[2]){h1, h2}; (*t)[i](1); }",
         &[("(*t)[i](1)", NONE)]),
    ]);
}

#[test]
fn level2_ignores_non_values_and_opaque_source() {
    check_rows(Language::C, &[
        ("call line itself",
         "void run(fn_t *cleanups, int i) { int pending[4]; pending[i] = (cleanups[i](1), 1); if (pending[i]) helper(); }",
         &[("cleanups[i](1)", NONE)]),
        ("initializer is a call result and contains no direct function value",
         "fn_t choose(fn_t cb) { return h2; } void run(int i) { fn_t t[] = {choose(h1), h2}; (t[i])(1); }",
         &[("(t[i])(1)", TWO)]),
        ("conditional and comma operator",
         "void run(int i) { fn_t t[] = {i ? h1 : h2, (helper(), h1)}; t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("same-spelled pointer is a variable",
         "void run(int i) { fn_t h1 = h2; fn_t t[] = {h1}; t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("directive replacement text, comment and string",
         "#define MSG \"t[] = { h1 }\"\n#define COMMENT 1 // t[] = { h2 }\n#define DECL fn_t t[] = { h1 }\n/* fn_t t[] = {h1}; */\nvoid run(fn_t *t, int i) { (void)\"t[] = {h2}\"; (t[i])(1); }",
         &[("(t[i])(1)", NONE)]),
        ("inactive table",
         "void run(fn_t *t, int i) {\n#if 0\n t = (fn_t[]){h1};\n { fn_t t[] = {h2}; t[i](1); }\n#endif\n (t[i])(1);\n}",
         &[("t[i](1)", NONE), ("(t[i])(1)", NONE)]),
        ("preprocessor inside initializer recovers with a parse error",
         "static fn_t t[] = {\n#ifdef ONE\n h1,\n#endif\n h2,\n};\nvoid run(int i) { t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("branch-dependent braces recover with a parse error",
         "struct row { fn_t cb[1]; }; struct row t[] = {\n#ifdef FAST\n { {h1,\n#else\n { {h2,\n#endif\n } },\n};\nvoid run(int i) { (t[i].cb[0])(1); }",
         &[("(t[i].cb[0])(1)", NONE)]),
        ("bracket in an argument to a function returning a function pointer",
         "fn_t pick(const char *s) { return h2; } void run(void) { pick(\"t[0] = {\")(1); }",
         &[("pick(\"t[0] = {\")(1)", NONE)]),
        ("non-value argument to call on a compound literal",
         "struct arg {fn_t cb;}; fn_t pick(struct arg a) {return a.cb;} void run(fn_t *t, int i) { t[0] = pick((struct arg){h1}); t[i](1); }",
         &[("t[i](1)", NONE)]),
    ]);
}

#[test]
fn level2_cpp_tables_and_class_scope() {
    check_rows(Language::Cpp, &[
        ("qualified alone",
         "struct C { static fn_t t[]; }; fn_t C::t[] = {h1,h2}; void run(int i) { C :: t[i](1); }",
         &[("C :: t[i](1)", BOTH)]),
        ("class selected before a same-spelled global, with parameter shadowing",
         "fn_t t[] = {h2}; struct C { static fn_t t[]; void run(int); void shadow(fn_t*, int); void in(int i) { t[i](1); } }; fn_t C::t[] = {h1}; void C::run(int i) { t[i](1); } void C::shadow(fn_t *t, int i) { t[i](1); }",
         &[("t[i](1)", ONE), ("t[i](1)", ONE), ("t[i](1)", NONE)]),
        ("static table defined in the class",
         "struct C { inline static fn_t t[] = {h1}; void run(int i) { t[i](1); } }; void run(int i) { C::t[i](1); }",
         &[("t[i](1)", ONE), ("C::t[i](1)", ONE)]),
        ("another class",
         "struct Other { static fn_t t[]; }; fn_t Other::t[] = {h1}; void run(fn_t *t, int i) { (t[i])(1); }",
         &[("(t[i])(1)", NONE)]),
        ("new and global new arrays",
         "void run(int i) { fn_t *t = new fn_t[2]{h1,h2}; fn_t *u = (::new fn_t[1]{h2}); t[i](1); u[i](1); }",
         &[("t[i](1)", BOTH), ("u[i](1)", TWO)]),
        ("scalar new is a constructor call",
         "struct Opts { fn_t cb; int n; }; struct Worker { Worker(Opts); void operator()(int); }; void run(Worker **t, int i) { t[0] = new Worker({h1, 3}); (*t[i])(1); Worker *u = new Worker({h2, 3}); u[0](1); }",
         &[("(*t[i])(1)", NONE), ("u[0](1)", NONE)]),
        ("lambda body and static cast",
         "void run(int i) { fn_t t[] = {[](int x) { h1(x); }, static_cast<fn_t>(h2)}; t[i](1); }",
         &[("t[i](1)", TWO)]),
    ]);
}

#[test]
fn level2_is_not_applied_outside_c_and_cpp() {
    let rows = [
        (Language::Python, "def echo(m=None): return m\ndef color(): return 1\ndef run(gen):\n    i = cast(\"Callable[[], list]\", gen)()\n    echo(i)\n    color()\n", "cast(\"Callable[[], list]\", gen)()"),
        (Language::Python, "def run(app):\n    @app.template_filter()\n    def my_reverse(s): return s[::-1]\n    assert app.filters[\"my_reverse\"] == my_reverse\n    assert app.filters[\"my_reverse\"](\"ab\") == \"ba\"\n    app.add_template_filter(my_reverse, \"r\")\n", "app.filters[\"my_reverse\"](\"ab\")"),
        (Language::Python, "def color(c): return c\ndef run(a, v):\n    CONVERTED: dict[str, object] = {\n        \"color\": partial(color, command=\"c\"),\n    }\n    return CONVERTED[a](v)\n", "CONVERTED[a](v)"),
        (Language::TypeScript, "function run() {\n    const fail = (): never => { throw new Error(); };\n    const f = [fail];\n    fail();\n    f[0]();\n}\n", "f[0]()"),
        (Language::Go, "package p\nfunc h1() {}\nfunc run(i int) {\n\tt := []func(){h1}\n\tt[i]()\n}\n", "t[i]()"),
    ];
    let wrong: Vec<_> = rows
        .iter()
        .flat_map(|(lang, src, site)| check(*lang, src, &[(site, NONE)]))
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn level2_indexes_one_long_line_with_many_calls() {
    const CALL: &str = "t[i](1)";
    const SITES: usize = 3_000;
    let prefix = format!(
        "{PREAMBLE}fn_t t[] = {{h1}}; void run(int i) {{ {}",
        "(void)t[0];".repeat(8_000)
    );
    let source = format!("{prefix}{} }}", format!("{CALL};").repeat(SITES));
    let files = BTreeMap::from([(
        "a.c".to_owned(),
        ParsedFile::parse("a.c", &source, Language::C).unwrap(),
    )]);
    let graph = CallGraph::build(&files);
    let got: Vec<_> = graph
        .calls
        .values()
        .flatten()
        .filter(|site| site.origin == CallSiteOrigin::IndirectResolution)
        .map(|site| (site.start_byte, site.end_byte, site.callee_name.as_str()))
        .collect();
    let want: Vec<_> = (0..SITES)
        .map(|i| {
            let start = prefix.len() + i * (CALL.len() + 1);
            (start, start + CALL.len(), "h1")
        })
        .collect();
    assert_eq!(got.len(), SITES);
    for (got, want) in got.into_iter().zip(want) {
        assert_eq!(got, want);
    }
}
