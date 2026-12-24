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
        ("indexed row field is unsupported",
         "struct row { const char *n; fn_t proc[1]; }; static struct row t[] = {{\"a[0] = {\", {h1}}, {\"b\", {h2}}}; void run(int i) { t[i].proc[0](1); }",
         &[("t[i].proc[0](1)", NONE)]),
        ("only the selected designator, including field after subscript",
         "struct row { fn_t other, cb; }; struct row t[] = {{.other=h2, .cb=h1}, {.other=h2}}; void run(int i) { t[i].cb(1); t[i].other(1); }",
         &[("t[i].cb(1)", ONE), ("t[i].other(1)", TWO)]),
        ("literal braces and another declarator",
         "struct { char c; fn_t f; } t[] = {{'{', h1}}, u[] = {{'}', h2}}; void run(int i) { t[i].f(1); u[i].f(1); }",
         &[("t[i].f(1)", ONE), ("u[i].f(1)", TWO)]),
        ("block-scope array despite balanced braces",
         "void run(int i) { fn_t t[] = { /* } */ h1 }; helper(); h2(1); t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("pointer to a wrapped compound literal is not a file-scope array",
         "void run(int i) { fn_t *t = ((fn_t[]){ (fn_t)h1, &h2 }); t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("pointer to an array compound literal is not an array declaration",
         "void run(int i) { fn_t (*const t)[2] = &(fn_t[2]){h1, h2}; (*t)[i](1); }",
         &[("(*t)[i](1)", NONE)]),
        ("multidimensional array",
         "fn_t t[][2] = {{ h1, h2 }}; void run(int i, int j) { t[i][j](1); }",
         &[("t[i][j](1)", NONE)]),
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
        ("duplicate top-level slot and field designator",
         "struct Row { fn_t f; }; struct Row t[1] = {[0]={h2}, [0]={.f=\n h2, .f=\n h1}}; void run(int i) { t[i].f(1); }",
         &[("t[i].f(1)", NONE)]),
        ("mixed positional and designated initializers",
         "struct Row { fn_t first, f, last; }; struct Row t[] = {{h2, h1, h2}, {.last=h2, .f=\n h1}, {.first=h1, h2, h1}}; void run(int i) { t[i].f(1); }",
         &[("t[i].f(1)", NONE)]),
        ("positional continuation after a designator refuses the table",
         "typedef struct { fn_t first, f, last; } Row; Row t[] = {{.first=h2, h1, h2}}; void run(int i) { t[i].f(1); }",
         &[("t[i].f(1)", NONE)]),
        ("two block-scope arrays",
         "struct Row { fn_t f, g; }; void run(int i) { { struct Row { fn_t g, f; }; struct Row t[] = {{h2, h1}}; t[i].f(1); } struct Row t[] = {{h2, h1}}; t[i].f(1); }",
         &[("t[i].f(1)", NONE), ("t[i].f(1)", NONE)]),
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
        ("designators without a same-file layout",
         "External t[] = {{.g=h2, .f=\n h1}, {.g=h2, h2}}; void run(int i) { t[i].f(1); }",
         &[("t[i].f(1)", NONE)]),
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
        ("one row without inner braces refuses the table",
         "struct Row { fn_t earlier[1]; fn_t f; }; struct Row t[] = {{h1, h2}, {{h2}, h1}}; void run(int i) { t[i].f(1); }",
         &[("t[i].f(1)", NONE)]),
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
         &[("t[i].f(1)", NONE)]),
        ("base subobject before the fields",
         "struct Base { fn_t g; }; struct Row : Base { fn_t f; }; Row t[] = {{{h2}, h1}}; void run(int i) { t[i].f(1); }",
         &[("t[i].f(1)", NONE)]),
        ("same-spelled static member does not consume an initializer",
         "struct Row { static fn_t s; fn_t g, f; }; Row t[] = {{h2, h1}}; void run(int i) { t[i].f(1); }",
         &[("t[i].f(1)", NONE)]),
        ("nearer struct hides an outer typedef",
         "using Fn = void (*)(int); typedef struct { Fn f, g; } Row; void run(int i) { struct Row { Fn g, f; }; Row t[] = {{h2, h1}}; t[i].f(1); }",
         &[("t[i].f(1)", NONE)]),
    ]);
}

#[test]
fn level2_refuses_ambiguous_bindings() {
    check_rows(Language::C, &[
        ("parameter shadows global",
         "fn_t t[] = {h1}; void run(fn_t *t, int i) { (t[i])(1); }",
         &[("(t[i])(1)", NONE)]),
        ("block array shadow refuses calls before and after it",
         "fn_t t[] = {h1}; void run(int i) { t[i](1); { fn_t t[1]; t[i](1); } t[i](1); }",
         &[("t[i](1)", NONE), ("t[i](1)", NONE), ("t[i](1)", NONE)]),
        ("later local declarator refuses even the earlier call",
         "fn_t t[] = {h1}; void run(int i) { int x = (t[i](1), 0), *t = &x; (void)t; }",
         &[("t[i](1)", NONE)]),
        ("for initializer shadow refuses both calls",
         "fn_t t[] = {h1}; void run(int i) { for (fn_t t[] = {h2}; i; --i) t[0](1); t[0](1); }",
         &[("t[0](1)", NONE), ("t[0](1)", NONE)]),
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
        ("pointer to array parsed as an assignment expression",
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
        ("block-scope table containing a call result",
         "fn_t choose(fn_t cb) { return h2; } void run(int i) { fn_t t[] = {choose(h1), h2}; (t[i])(1); }",
         &[("(t[i])(1)", NONE)]),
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
         &[("C :: t[i](1)", NONE)]),
        ("class selected before a same-spelled global, with parameter shadowing",
         "fn_t t[] = {h2}; struct C { static fn_t t[]; void run(int); void shadow(fn_t*, int); void in(int i) { t[i](1); } }; fn_t C::t[] = {h1}; void C::run(int i) { t[i](1); } void C::shadow(fn_t *t, int i) { t[i](1); }",
         &[("t[i](1)", NONE), ("t[i](1)", NONE), ("t[i](1)", NONE)]),
        ("static table defined in the class",
         "struct C { inline static fn_t t[] = {h1}; void run(int i) { t[i](1); } }; void run(int i) { C::t[i](1); }",
         &[("t[i](1)", NONE), ("C::t[i](1)", NONE)]),
        ("another class",
         "struct Other { static fn_t t[]; }; fn_t Other::t[] = {h1}; void run(fn_t *t, int i) { (t[i])(1); }",
         &[("(t[i])(1)", NONE)]),
        ("new and global new arrays",
         "void run(int i) { fn_t *t = new fn_t[2]{h1,h2}; fn_t *u = (::new fn_t[1]{h2}); t[i](1); u[i](1); }",
         &[("t[i](1)", NONE), ("u[i](1)", NONE)]),
        ("scalar new is a constructor call",
         "struct Opts { fn_t cb; int n; }; struct Worker { Worker(Opts); void operator()(int); }; void run(Worker **t, int i) { t[0] = new Worker({h1, 3}); (*t[i])(1); Worker *u = new Worker({h2, 3}); u[0](1); }",
         &[("(*t[i])(1)", NONE), ("u[0](1)", NONE)]),
        ("lambda body and static cast",
         "void run(int i) { fn_t t[] = {[](int x) { h1(x); }, static_cast<fn_t>(h2)}; t[i](1); }",
         &[("t[i](1)", NONE)]),
    ]);
}

#[test]
fn level2_is_not_applied_outside_c() {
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

#[test]
fn level2_c_certificate_reads() {
    check_rows(Language::C, &[
        ("extern before call and again after the definition",
         "extern fn_t t[]; void run(int i) { t[i](1); } fn_t t[] = {h1}; extern fn_t t[];",
         &[("t[i](1)", ONE)]),
        ("Redis shape with a header count macro and ordinary field reads",
         "#include \"server.h\"\ntypedef void cb(int); typedef struct { char *field; cb *setter, *getter, *isPresent; } auxFieldHandler; auxFieldHandler auxFieldHandlers[] = {{\"shard-id\", h1, h2, h1}, {\"nodename\", h1, h2, h2}}; void read(const char *); void run(int j) { for (; j < numElements(auxFieldHandlers); j++) { read(auxFieldHandlers[j].field); auxFieldHandlers[j].setter(1); auxFieldHandlers[j].getter(1); auxFieldHandlers[j].isPresent(1); } }",
         &[("auxFieldHandlers[j].setter(1)", ONE), ("auxFieldHandlers[j].getter(1)", TWO), ("auxFieldHandlers[j].isPresent(1)", BOTH)]),
        ("kernel style symbolic slots and designated fields",
         "enum { CMD_A, CMD_B }; struct cmd { fn_t run, unused; }; static const struct cmd cmds[] = { [CMD_A] = { .run = h1 }, [CMD_B] = { .run = h2 } }; void run(int i) { (*cmds[i].run)(1); }",
         &[("(*cmds[i].run)(1)", BOTH)]),
        ("sizeof and an in-file count macro",
         "#define ARRAY_SIZE(x) (sizeof(x) / sizeof((x)[0]))\nfn_t t[] = {h1}; void run(int i) { i += sizeof(t) + sizeof t + ARRAY_SIZE((t)); t[i](1); }",
         &[("t[i](1)", ONE)]),
        ("reads passed by value and field names in their own namespace",
         "struct Row { char name[8]; fn_t f; }; struct Row t[] = {{\"cm\" \"d\", h1}}; struct Other { fn_t t; }; void pass(struct Row, const char *); void run(int i) { struct Row copy = t[i]; struct Other x = {.t=h2}; pass(t[i], t[i].name); (void)x.t; t[i].f(1); }",
         &[("t[i].f(1)", ONE)]),
        ("cast, address and null literals",
         "#define NULL ((void *)0)\nfn_t t[] = {(fn_t)(&h1), &h2, NULL, 0}; void run(int i) { t[i](1); }",
         &[("t[i](1)", BOTH)]),
        ("named function declarators",
         "void h1(int); void run(int i) { extern void h1(int); } fn_t t[] = {h1}; void call(int i) { t[i](1); }",
         &[("t[i](1)", ONE)]),
        ("inactive branch does not contribute a synthetic call",
         "fn_t t[] = {h1}; void run(int i) {\n#if 0\n t[i](1);\n#else\n t[i](1);\n#endif\n}",
         &[("t[i](1)", NONE), ("t[i](1)", ONE)]),
        ("known_limit_equal_enumerators_with_distinct_spellings",
         "enum { CMD_A = 0, CMD_ALIAS = 0 }; fn_t t[] = {[CMD_A]=h1, [CMD_ALIAS]=h2}; void run(int i) { t[i](1); }",
         &[("t[i](1)", BOTH)]),
    ]);
}

#[test]
fn level2_c_certificate_refuses_uses() {
    check_rows(Language::C, &[
        ("slot write anywhere in the file",
         "fn_t t[] = {h1}; void run(int i) { t[i](1); } void setup(void) { t[0] = h2; }",
         &[("t[i](1)", NONE)]),
        ("member write through parentheses",
         "struct Row { fn_t f; }; struct Row t[] = {{h1}}; void run(int i) { ((t[i]).f) = h2; t[i].f(1); }",
         &[("t[i].f(1)", NONE)]),
        ("row increment on another field",
         "struct Row { fn_t f; int n; }; struct Row t[] = {{h1, 0}}; void run(int i) { ++t[i].n; t[i].f(1); }",
         &[("t[i].f(1)", NONE)]),
        ("slot address",
         "fn_t t[] = {h1}; void run(int i) { fn_t *p = &(t[i]); *p=h2; t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("member address",
         "struct Row { fn_t f; }; struct Row t[] = {{h1}}; void run(int i) { fn_t *p=&t[i].f; *p=h2; t[i].f(1); }",
         &[("t[i].f(1)", NONE)]),
        ("bare name in pointer operand or pointer stepping",
         "fn_t t[] = {h1}; void run(int i) { *(t + i) = h2; t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("bare name in initializer",
         "fn_t t[] = {h1}; fn_t *alias = t; void run(int i) { t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("bare name beside another argument",
         "fn_t t[] = {h1}; void run(int i) { UNKNOWN(t, 1); t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("known function taking the table",
         "fn_t t[] = {h1}; void init(fn_t *p) { p[0]=h2; } void run(int i) { init(t); t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("same-file function pointer taking the table",
         "fn_t t[] = {h1}; void (*init)(fn_t *); void run(int i) { init(t); t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("bare name in in-file macro without sizeof",
         "#define COUNT(x) ((x)[0](1), 1)\nfn_t t[] = {h1}; void run(int i) { COUNT(t); t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("sizeof macro with a write",
         "#define COUNT(x) ((x)[0] = h2, sizeof(x))\nfn_t t[] = {h1}; void run(int i) { COUNT(t); t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("sizeof macro with increment or decrement",
         "#define COUNT(x) (sizeof(x), ++*(x))\nfn_t t[] = {h1}; void run(int i) { COUNT(t); t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("sizeof macro with statement expression",
         "#define COUNT(x) ({ sizeof(x); })\nfn_t t[] = {h1}; void run(int i) { COUNT(t); t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("table spelling in macro text",
         "#define REPLACE() (t[0] = h2)\nfn_t t[] = {h1}; void run(int i) { REPLACE(); t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("macro name is file-wide even if its definition is in a block",
         "fn_t t[] = {h1}, other[] = {h2}; void run(int i) { {\n#define t other\n t[i](1); } t[i](1); }",
         &[("t[i](1)", NONE), ("t[i](1)", NONE)]),
        ("table spelling in a type role",
         "fn_t t[] = {h1}; struct t { int f; }; void run(int i) { t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("pointer-to-array shadow parsed as an expression by tree-sitter",
         "fn_t t[] = {h1}; void run(int i) { { fn_t (*t)[2] = &(fn_t[2]){h2,h2}; (*t)[i](1); } t[i](1); }",
         &[("(*t)[i](1)", NONE), ("t[i](1)", NONE)]),
        ("nonfunction declaration of an initializer name, even outside the call",
         "fn_t t[] = {h1,h2}; void shadow(fn_t h1) { h1(1); } void run(int i) { t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("function syntax in a parameter declares a pointer",
         "fn_t t[] = {h1,h2}; void shadow(void h1(int)) { h1(1); } void run(int i) { t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("initializer macro shadows a known function name",
         "#define h1 h2\nfn_t t[] = {h1,h2}; void run(int i) { t[i](1); }",
         &[("t[i](1)", NONE)]),
    ]);
}

#[test]
fn level2_c_certificate_refuses_declarations_and_initializers() {
    check_rows(Language::C, &[
        ("parse error in table declaration",
         "fn_t t[1 @] = {h1}; void run(int i) { t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("parse error in initializer",
         "fn_t t[] = {h1, @}; void run(int i) { t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("parse error in containing function only",
         "fn_t t[] = {h1}; void run(int i) { t[i](1); int bad @; } void fine(int i) { t[i](1); }",
         &[("t[i](1)", NONE), ("t[i](1)", ONE)]),
        ("preprocessor around declaration",
         "#ifdef EXTRA\nfn_t t[] = {h1};\n#endif\nvoid run(int i) { t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("preprocessor inside row initializer",
         "struct Row { fn_t f, g; }; struct Row t[] = {{\n#ifdef EXTRA\nh1,\n#endif\nh2}}; void run(int i) { t[i].g(1); }",
         &[("t[i].g(1)", NONE)]),
        ("duplicate scalar slots",
         "fn_t t[1] = {[0]=h1, [0]=h2}; void run(int i) { t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("duplicate symbolic slots",
         "enum { A }; fn_t t[1] = {[A]=h1, [A]=h2}; void run(int i) { t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("computed slot",
         "fn_t t[1] = {[1-1]=h1, [0]=h2}; void run(int i) { t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("GNU range slot",
         "fn_t t[2] = {[0 ... 1]=h1, [0]=h2, [1]=h2}; void run(int i) { t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("octal spelling of a decimal slot",
         "fn_t t[2] = {[01]=h1, [1]=h2}; void run(int i) { t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("mixed positional and indexed slots",
         "fn_t t[2] = {h1, [1]=h2}; void run(int i) { t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("repeated member designator alone",
         "struct Row { fn_t f; }; struct Row t[] = {{.f=\n h1, .f=\n h2}}; void run(int i) { t[i].f(1); }",
         &[("t[i].f(1)", NONE)]),
        ("designators into an anonymous union",
         "struct Row { union { fn_t f; fn_t g; }; }; struct Row t[] = {{.f=\n h1, .g=h2}}; void run(int i) { t[i].f(1); }",
         &[("t[i].f(1)", NONE)]),
        ("two initialized declarations",
         "fn_t t[] = {h1}; fn_t t[] = {h2}; void run(int i) { t[i](1); }",
         &[("t[i](1)", NONE)]),
    ]);
}

#[test]
fn level2_certificate_walk_is_iterative_on_a_small_stack() {
    std::thread::Builder::new()
        .stack_size(1024 * 1024)
        .spawn(|| {
            let mut source = format!("{PREAMBLE}fn_t t[] = {{h1}}; void run(int i) {{");
            source.push_str(&"{".repeat(5_000));
            source.push_str("t[i]();");
            source.push_str(&"}".repeat(5_001));
            let mut parser = tree_sitter::Parser::new();
            parser
                .set_language(&Language::C.tree_sitter_language())
                .unwrap();
            let tree = parser.parse(&source, None).unwrap();
            let start = source.find("t[i]()").unwrap();
            let tables = DispatchTables::new(
                tree.root_node(),
                &source,
                &BTreeSet::from(["h1".to_owned()]),
            );
            assert_eq!(
                tables
                    .targets((start, start + "t[i]()".len()))
                    .collect::<Vec<_>>(),
                ONE
            );
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn level2_closing_graph_rows() {
    check_rows(Language::C, &[
        ("1 multidimensional char array",
         "struct Row { char names[2][4]; fn_t f, g, k; }; struct Row t[] = {{\"foo\", \"bar\", h1, h2}}; void run(int i) { t[i].f(1); t[i].g(1); t[i].k(1); }",
         &[("t[i].f(1)", NONE), ("t[i].g(1)", NONE), ("t[i].k(1)", NONE)]),
        ("1 array of char pointers",
         "struct Row { const char *names[2]; fn_t f, g, k; }; struct Row t[] = {{\"foo\", \"bar\", h1, h2}}; void run(int i) { t[i].g(1); }",
         &[("t[i].g(1)", NONE)]),
        ("1 multidimensional typedef",
         "typedef char Names[2][4]; struct Row { Names names; fn_t f, g, k; }; struct Row t[] = {{\"foo\", \"bar\", h1, h2}}; void run(int i) { t[i].g(1); }",
         &[("t[i].g(1)", NONE)]),
        ("1 array of typedef arrays",
         "typedef char Word[4]; struct Row { Word names[2]; fn_t f, g, k; }; struct Row t[] = {{\"foo\", \"bar\", h1, h2}}; void run(int i) { t[i].g(1); }",
         &[("t[i].g(1)", NONE)]),
        ("1 single char arrays and explicitly braced aggregate",
         "typedef char Word[4]; struct Row { Word name; char names[2][4]; fn_t f, g; }; struct Row t[] = {{\"foo\", {\"foo\", \"bar\"}, h1, h2}}; void run(int i) { t[i].f(1); t[i].g(1); }",
         &[("t[i].f(1)", ONE), ("t[i].g(1)", TWO)]),
        ("1 signed and unsigned single char arrays",
         "struct Row { unsigned char magic[4]; signed char name[4]; fn_t f; }; struct Row t[] = {{\"ABCD\", \"abc\", h1}}; void run(int i) { t[i].f(1); }",
         &[("t[i].f(1)", ONE)]),
        ("2 registration macro",
         "void reg(fn_t *p, unsigned long n) { if (n) p[0] = h2; }\n#define REGISTER(x) reg((x), sizeof(x) / sizeof((x)[0]))\nfn_t t[] = {h1}; void init(void) { REGISTER(t); } void run(int i) { t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("2 comment is not sizeof",
         "#define COMMENT(x) 0 /* sizeof */\nfn_t t[] = {h1}; void run(int i) { COMMENT(t); t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("2 address in a count macro",
         "#define COUNT(x) (sizeof(x) + !!((&(x))[0][0]))\nfn_t t[] = {h1}; void run(int i) { COUNT(t); t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("2 count cast with comments",
         "#define COUNT(x) (int)(sizeof(x) / sizeof((x)[0])) /* &= fn( */\nfn_t t[] = {h1}; void run(int i) { COUNT(t); t[i](1); }",
         &[("t[i](1)", ONE)]),
        ("3 macro writes slot",
         "#define WRITE(x,v) ((x)=(v))\nfn_t t[] = {h1}; void run(int i) { WRITE(t[0], h2); t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("3 macro passes field address",
         "#define ADDRESS(x) (&(x))\nstruct Row { fn_t f; }; struct Row t[] = {{h1}}; void run(int i) { *ADDRESS((t[0].f)) = h2; t[i].f(1); }",
         &[("t[i].f(1)", NONE)]),
        ("3 macro calls another function",
         "#define READ(x) probe(x)\nfn_t t[] = {h1}; void run(int i) { READ(t[i]); t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("3 ordinary callee and read macro",
         "#include <string.h>\n#define READ(x) ((x)) /* & ++ = f() */\nstruct Row { const char *name; fn_t f; }; struct Row t[] = {{\"foo\", h1}}; void run(int i) { READ(t[i].f); memcmp(\"foo\", t[i].name, 3); t[i].f(1); }",
         &[("t[i].f(1)", ONE)]),
        ("4 asm output",
         "fn_t t[] = {h1}; void patch(void) { __asm__(\"mov %1, %0\" : \"=m\"(t[0]) : \"r\"(h2)); } void run(int i) { t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("4 asm input",
         "fn_t t[] = {h1}; void read(void) { __asm__(\"\" : : \"r\"(t[0])); } void run(int i) { t[i](1); }",
         &[("t[i](1)", ONE)]),
        ("5 certified field and bare local",
         "struct Row { fn_t cb; }; struct Row t[] = {{h1}}; void run(int i) { \n fn_t cb = h2;\n t[i].cb(1);\n cb(1); }",
         &[("t[i].cb(1)", ONE), ("cb(1)", TWO)]),
        ("5 uncertified field keeps local fallback",
         "struct Row { fn_t cb; }; struct Row t[] = {{h1}}; void run(int i) { fn_t cb = h2; t[0].cb = h2; t[i].cb(1); }",
         &[("t[i].cb(1)", TWO)]),
        ("5 empty certified field keeps no fallback",
         "struct Row { fn_t cb; }; struct Row t[] = {{0}};\nstruct Row elsewhere = {.cb = h1};\nvoid run(int i) { fn_t cb = h2; t[i].cb(1); }",
         &[("t[i].cb(1)", NONE)]),
        ("6 field macro",
         "struct Row { fn_t call, alt; }; struct Row t[] = {{h1, h2}};\n#define call alt\nvoid run(int i) { t[i].call(1); }",
         &[("t[i].call(1)", NONE)]),
        ("6 unused sibling field macro",
         "struct Row { fn_t call, alt; }; struct Row t[] = {{h1, h2}};\n#define alt call\nvoid run(int i) { t[i].call(1); }",
         &[("t[i].call(1)", NONE)]),
        ("6 tag macro",
         "struct Row { fn_t call, alt; }; struct Actual { fn_t alt, call; };\n#define Row Actual\nstruct Row t[] = {{h1, h2}}; void run(int i) { t[i].call(1); }",
         &[("t[i].call(1)", NONE)]),
        ("6 row typedef macro",
         "typedef struct { fn_t call, alt; } Row; typedef struct { fn_t alt, call; } Actual;\n#define Row Actual\nRow t[] = {{h1, h2}}; void run(int i) { t[i].call(1); }",
         &[("t[i].call(1)", NONE)]),
        ("6 row typedef macro cannot turn refusal into scalar certification",
         "typedef struct { fn_t f; } Row;\n#define Row fn_t\nRow t[] = {h1}; void run(int i) { t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("6 unrelated macro",
         "typedef struct Row { fn_t f; } Entry;\n#define Other f\nEntry t[] = {{h1}}; void run(int i) { t[i].f(1); }",
         &[("t[i].f(1)", ONE)]),
        ("7 field typedef chain",
         "typedef fn_t handler_t; struct Row { handler_t f; }; struct Row t[] = {{h1}}; void run(int i) { t[i].f(1); }",
         &[("t[i].f(1)", ONE)]),
        ("7 row typedef chain",
         "typedef struct Row { fn_t f; } Row; typedef Row Command; Command t[] = {{h1}}; void run(int i) { t[i].f(1); }",
         &[("t[i].f(1)", ONE)]),
        ("7 cyclic typedef spellings",
         "typedef B A; typedef A B; A t[] = {{h1}}; void run(int i) { t[i].f(1); }",
         &[("t[i].f(1)", NONE)]),
        ("10 arrow through pointer field",
         "struct Stats { int hits; }; struct Row { struct Stats *s; fn_t f; }; static struct Stats stats; struct Row t[] = {{&stats, h1}}; void run(int i) { t[i].s->hits++; t[i].f(1); }",
         &[("t[i].f(1)", ONE)]),
        ("10 dereference pointer field",
         "struct Row { int *p; fn_t f; }; static int n; struct Row t[] = {{&n, h1}}; void run(int i) { *t[i].p = 1; t[i].f(1); }",
         &[("t[i].f(1)", ONE)]),
        ("10 direct field write",
         "struct Row { int *p; fn_t f; }; static int n; struct Row t[] = {{&n, h1}}; void run(int i) { t[i].p = 0; t[i].f(1); }",
         &[("t[i].f(1)", NONE)]),
        ("10 dereference array field still writes the row",
         "struct Row { int p[1]; fn_t f; }; struct Row t[] = {{{0}, h1}}; void run(int i) { *t[i].p = 1; t[i].f(1); }",
         &[("t[i].f(1)", NONE)]),
        ("11 name in a macro string and comment",
         "#define MESSAGE \"unknown t entry\"\n#define N 1 /* t */\nfn_t t[] = {h1}; void run(int i) { t[i](1); }",
         &[("t[i](1)", ONE)]),
        ("11 name in a macro expression",
         "#define SLOT t[0]\nfn_t t[] = {h1}; void run(int i) { t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("12 plain character slots",
         "fn_t t[128] = {['a']=h1, ['b']=h2}; void run(int i) { t[i](1); }",
         &[("t[i](1)", BOTH)]),
        ("12 mixed character and decimal slots",
         "fn_t t[128] = {['a']=h1, [97]=h2}; void run(int i) { t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("12 duplicate character slots",
         "fn_t t[128] = {['a']=h1, ['a']=h2}; void run(int i) { t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("12 decimal slots",
         "fn_t t[128] = {[97]=h1, [98]=h2}; void run(int i) { t[i](1); }",
         &[("t[i](1)", BOTH)]),
    ]);
}

#[test]
fn level2_closing_certificate_rows() {
    let mut wrong = Vec::new();
    let known = BTreeSet::from(["h1".to_owned(), "h2".to_owned()]);
    let call = "t[i].f(1)";
    for (row, fields, values, want) in [
        (
            "8 zero terminator",
            "int flags;",
            "{.name=\"a\", .f=h1}, {0}",
            ONE,
        ),
        (
            "8 NULL terminator",
            "",
            "{.name=\"a\", .f=h1}, {NULL, NULL}",
            ONE,
        ),
        (
            "8 all designated",
            "",
            "{.name=\"a\", .f=h1}, {.f=h2}",
            BOTH,
        ),
        (
            "8 mixed entries within one row",
            "",
            "{.name=\"a\", h1}",
            NONE,
        ),
        (
            "9 designated header type",
            "flag_t flags;",
            "{.name=\"a\", .flags=1, .f=h1}",
            ONE,
        ),
        (
            "9 positional header type",
            "flag_t flags;",
            "{\"a\", 1, h1}",
            NONE,
        ),
        (
            "9 known positional type",
            "unsigned int flags;",
            "{\"a\", 1, h1}",
            ONE,
        ),
    ] {
        let source = format!(
            "#include \"header.h\"\n#include <stddef.h>\n{PREAMBLE}\
             struct Row {{ const char *name; {fields} fn_t f; }};\
             struct Row t[] = {{{values}}}; void run(int i) {{ {call}; }}"
        );
        let parsed = ParsedFile::parse("a.c", &source, Language::C).unwrap();
        let tables = DispatchTables::new(parsed.tree.root_node(), &source, &known);
        let start = source.find(call).unwrap();
        let got: BTreeSet<_> = tables.targets((start, start + call.len())).collect();
        if got.iter().copied().collect::<Vec<_>>() != want {
            wrong.push(format!("{row}: want {want:?}, got {got:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn pr1178_designated_callback_types() {
    check_rows(Language::C, &[
        ("header typedef on called field",
         "#include \"header.h\"\nstruct Row { callback_t cb; }; struct Row t[] = {{.cb=h1}}; void run(int i) { t[i].cb(1); }",
         &[("t[i].cb(1)", ONE)]),
        ("header typedef on both fields",
         "#include \"header.h\"\nstruct Row { callback_t cb, other; }; struct Row t[] = {{.other=h2, .cb=h1}}; void run(int i) { t[i].cb(1); }",
         &[("t[i].cb(1)", ONE)]),
        ("nonfunction value on a designated header-typed sibling",
         "#include \"header.h\"\nstruct Row { callback_t cb; flags_t flags; }; struct Row t[] = {{.flags=1, .cb=h1}}; void run(int i) { t[i].cb(1); }",
         &[("t[i].cb(1)", ONE)]),
        ("designated aggregate sibling with elided braces",
         "struct Inner { fn_t f; }; struct Row { struct Inner inner; fn_t cb; }; struct Row t[] = {{.inner=h2, .cb=\n h1}}; void run(int i) { t[i].cb(1); }",
         &[("t[i].cb(1)", ONE)]),
        ("same-file callback typedef",
         "typedef fn_t callback_t; struct Row { callback_t cb; }; struct Row t[] = {{.cb=h1}}; void run(int i) { t[i].cb(1); }",
         &[("t[i].cb(1)", ONE)]),
    ]);
}

#[test]
fn pr1178_incomplete_initializers_refuse_certification() {
    let known = BTreeSet::from(["h1".to_owned(), "h2".to_owned()]);
    let mut wrong = Vec::new();
    for (row, body, call, certified) in [
        ("braced unresolved callback", "void external(int); struct Row { fn_t cb; }; struct Row t[] = {{h1}, {{external}}};", "t[i].cb(1)", false),
        ("compound literal field expression", "fn_t t[] = {h1, (struct {fn_t cb;}){h2}.cb};", "t[i](1)", false),
        ("function spelled but absent from the index", "void external(int); fn_t t[] = {h1, external};", "t[i](1)", false),
        ("designated header-typed callback with an unresolved symbol", "#include \"header.h\"\nvoid external(int); struct Row { callback_t cb; }; struct Row t[] = {{.cb=h1}, {.cb=external}};", "t[i].cb(1)", false),
        ("braced positional header type", "#include \"header.h\"\nstruct Row { flags_t flags; fn_t cb; }; struct Row t[] = {{{1}, h1}};", "t[i].cb(1)", false),
        ("omitted and zero callback slots", "#define NULL ((void *)0)\nstruct Row { fn_t cb; int flag; }; struct Row t[] = {{.cb=h1}, {.flag=1}, {}, {.cb=(fn_t)0}, {.cb=NULL}, {.cb={0}}};", "t[i].cb(1)", true),
    ] {
        let source = format!("{PREAMBLE}{body} void run(int i) {{ {call}; }}");
        let parsed = ParsedFile::parse("a.c", &source, Language::C).unwrap();
        assert!(!parsed.tree.root_node().has_error(), "{row}");
        let tables = DispatchTables::new(parsed.tree.root_node(), &source, &known);
        let start = source.find(call).unwrap();
        let got = tables.certifies((start, start + call.len()));
        if got != certified {
            wrong.push(format!("{row}: want certified={certified}, got {got}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn pr1178_macro_rows() {
    check_rows(Language::C, &[
        ("parenthesized registration in a count macro",
         "void reg(fn_t *p, unsigned long n) { if (n) p[0] = h2; }\n#define REGISTER(x) (reg)((x), sizeof(x) / sizeof((x)[0]))\nfn_t t[] = {h1}; void run(int i) { REGISTER(t); t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("count cast to a C type word",
         "#define COUNT(x) (int)(sizeof(x) / sizeof((x)[0]))\nfn_t t[] = {h1}; void run(int i) { COUNT(t); t[i](1); }",
         &[("t[i](1)", ONE)]),
        ("count cast to a type ending in _t",
         "#include <stddef.h>\n#define COUNT(x) (size_t)(sizeof(x) / sizeof((x)[0]))\nfn_t t[] = {h1}; void run(int i) { COUNT(t); t[i](1); }",
         &[("t[i](1)", ONE)]),
        ("LF splice between macro name and parameters",
         "#define WRITE\\\n(x) ((x)=h2)\nfn_t t[] = {h1}; void run(int i) { WRITE(t[0]); t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("CRLF splice between macro name and parameters",
         "#define WRITE\\\r\n(x) ((x)=h2)\nfn_t t[] = {h1}; void run(int i) { WRITE(t[0]); t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("space after splice leaves an object-like macro",
         "void read_slot(fn_t);\n#define READ\\\n (read_slot)\nfn_t t[] = {h1}; void run(int i) { READ(t[0]); t[i](1); }",
         &[("t[i](1)", ONE)]),
    ]);
}

#[test]
fn pr1178_last_macro_operators() {
    let mut wrong = Vec::new();
    for (operator, want) in [
        ("==", ONE),
        ("!=", ONE),
        ("<=", ONE),
        (">=", ONE),
        ("&&", ONE),
        ("+=", NONE),
        ("&=", NONE),
        ("<<=", NONE),
    ] {
        let source = format!(
            "{PREAMBLE}struct Row {{ int flag; fn_t run; }};\n\
            #define CHECK(r) ((r).flag {operator} 1)\n\
            struct Row t[] = {{{{1, h1}}}}; void dispatch(int i) {{ CHECK(t[i]); t[i].run(1); }}"
        );
        wrong.extend(
            check(Language::C, &source, &[("t[i].run(1)", want)])
                .into_iter()
                .map(|msg| format!("{operator}: {msg}")),
        );
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn pr1178_last_scalar_field_types() {
    let mut wrong = Vec::new();
    for (ty, want) in [
        ("size_t", ONE),
        ("ssize_t", ONE),
        ("ptrdiff_t", ONE),
        ("intptr_t", ONE),
        ("uintptr_t", ONE),
        ("int8_t", ONE),
        ("int16_t", ONE),
        ("int32_t", ONE),
        ("int64_t", ONE),
        ("uint8_t", ONE),
        ("uint16_t", ONE),
        ("uint32_t", ONE),
        ("uint64_t", ONE),
        ("bool", ONE),
        ("unknown_t", NONE),
    ] {
        let source = format!(
            "#include \"types.h\"\n{PREAMBLE}struct Row {{ {ty} flag; fn_t run; }};\n\
            struct Row t[] = {{{{1, h1}}}}; void dispatch(int i) {{ t[i].run(1); }}"
        );
        wrong.extend(
            check(Language::C, &source, &[("t[i].run(1)", want)])
                .into_iter()
                .map(|msg| format!("{ty}: {msg}")),
        );
    }
    for (values, want) in [("{h1, h2}", NONE), ("{{h1, h2}, h1}", ONE)] {
        let source = format!(
            "{PREAMBLE}typedef struct {{ fn_t a, b; }} size_t;\n\
            struct Row {{ size_t first; fn_t run; }}; struct Row t[] = {{{values}}};\n\
            void dispatch(int i) {{ t[i].run(1); }}"
        );
        wrong.extend(
            check(Language::C, &source, &[("t[i].run(1)", want)])
                .into_iter()
                .map(|msg| format!("local size_t with {values}: {msg}")),
        );
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn pr1178_last_initializer_rows() {
    check_rows(Language::C, &[
        ("3 zero sentinel after a char array row",
         "struct Row { char name[4]; fn_t cb; }; struct Row t[] = {{\"a\", h1}, {0}}; void run(int i) { t[i].cb(1); }",
         &[("t[i].cb(1)", ONE)]),
        ("3 NULL sentinel after an aggregate-first row",
         "#include <stddef.h>\nstruct Inner { fn_t f; }; struct Row { struct Inner first; fn_t cb; }; struct Row t[] = {{{h2}, h1}, {NULL}}; void run(int i) { t[i].cb(1); }",
         &[("t[i].cb(1)", ONE)]),
        ("3 aggregate brace elision with nonzero entry",
         "struct Inner { fn_t f; }; struct Row { struct Inner first; fn_t cb; }; struct Row t[] = {{{h2}, h1}, {h2}}; void run(int i) { t[i].cb(1); }",
         &[("t[i].cb(1)", NONE)]),
        ("4 integer null constants",
         "fn_t t[] = {h1, 0L, 0UL, 0x0}; void run(int i) { t[i](1); }",
         &[("t[i](1)", ONE)]),
        ("4 nonzero integer",
         "fn_t t[] = {h1, (fn_t)1UL}; void run(int i) { t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("5 scalar callback in braces",
         "struct Row { fn_t cb; }; struct Row t[] = {{h1}, {{h2}}}; void run(int i) { t[i].cb(1); }",
         &[("t[i].cb(1)", BOTH)]),
    ]);
}

#[test]
fn pr1178_last_macro_aliases() {
    check_rows(Language::C, &[
        ("6 chained writer",
         "#define WRITE_SLOT(x) ((x) = h2)\n#define W WRITE_SLOT\n#define ALIAS W\nfn_t t[] = {h1}; void run(int i) { ALIAS(t[0]); t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("6 chained reader",
         "#define READ_SLOT(x) ((x) != 0)\n#define R READ_SLOT\n#define ALIAS R\nfn_t t[] = {h1}; void run(int i) { ALIAS(t[0]); t[i](1); }",
         &[("t[i](1)", ONE)]),
        ("6 cyclic aliases",
         "void W(fn_t);\n#define W AGAIN\n#define AGAIN W\nfn_t t[] = {h1}; void run(int i) { W(t[0]); t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("6 conditional aliases disagree",
         "#define READ(x) ((x) != 0)\n#define WRITE(x) ((x) = h2)\n#if MODE\n#define W READ\n#else\n#define W WRITE\n#endif\nfn_t t[] = {h1}; void run(int i) { W(t[0]); t[i](1); }",
         &[("t[i](1)", NONE)]),
        ("7 field typedef hidden by a macro",
         "typedef struct { fn_t a, b; } Two; typedef fn_t Word;\n#define Word Two\nstruct Row { Word x; fn_t f; }; struct Row t[] = {{h1, h2}}; void run(int i) { t[i].f(1); }",
         &[("t[i].f(1)", NONE)]),
        ("7 field typedef without the macro",
         "typedef fn_t Word; struct Row { Word x; fn_t f; }; struct Row t[] = {{h1, h2}}; void run(int i) { t[i].f(1); }",
         &[("t[i].f(1)", TWO)]),
    ]);
}

#[test]
fn pr1178_last_same_line() {
    // Level 4 matches fields by name. Narrowing its line guard could give bad.cb
    // a target from other.cb, including on a line that main's Level 2 resolved.
    check_rows(Language::C, &[
        ("8 certified row and legacy call on one line",
         "void ext(int); struct Good { fn_t invoke; }; struct Bad { fn_t cb; };\nstruct Good good[] = {{h1}};\nstruct Bad bad[] = {{.cb = ext}, {.cb = h2}};\nvoid run(int i) { good[0].invoke(1); bad[i].cb(1); }",
         &[("good[0].invoke(1)", ONE), ("bad[i].cb(1)", NONE)]),
        ("8 legacy call on another line",
         "void ext(int); struct Good { fn_t invoke; }; struct Bad { fn_t cb; };\nstruct Good good[] = {{h1}};\nstruct Bad bad[] = {{.cb = ext}, {.cb = h2}};\nvoid run(int i) { good[0].invoke(1);\nbad[i].cb(1); }",
         &[("good[0].invoke(1)", ONE), ("bad[i].cb(1)", TWO)]),
        ("8 scalar dispatch suppresses fallback from another object",
         "void ext(int); fn_t good[] = {h1};\nstruct Bad { fn_t cb; }; struct Bad bad[] = {{.cb = ext}};\nstruct Bad other = {.cb = h2};\nvoid run(int i) { good[0](1); bad[i].cb(1); }",
         &[("good[0](1)", ONE), ("bad[i].cb(1)", NONE)]),
        ("8 scalar dispatch on another line exposes legacy field matching",
         "void ext(int); fn_t good[] = {h1};\nstruct Bad { fn_t cb; }; struct Bad bad[] = {{.cb = ext}};\nstruct Bad other = {.cb = h2};\nvoid run(int i) { good[0](1);\nbad[i].cb(1); }",
         &[("good[0](1)", ONE), ("bad[i].cb(1)", TWO)]),
    ]);
}
