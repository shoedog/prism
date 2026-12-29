//! Calls through an embedded interface that keep the answer they had, each beside a program of the
//! same shape that gets one (#1257). The rule stands in `resolution/go/embedded_interface.rs`.

use super::call_answers::{program, vetted, Files, Program, Targets, LINUX, OTHER};
use super::embedded_interface_test::{source, targets, API, APP, BOTH, CALLS, NAMED};

fn exact(targets: &Targets) -> bool {
    targets.iter().any(|target| target.ends_with(" exact"))
}

fn asked(imports: &[&str], decl: &str, interface: &str, more: Files) -> Program {
    let source = source(imports, decl, interface);
    let mut files = vec![("api/api.go", API), (APP, source.as_str())];
    files.extend(more);
    vetted(&files, &["", "special"])
}

#[track_caller]
fn no_certain_target(program: &Program, what: &str) {
    for (call, targets) in CALLS.iter().zip(targets(program).0) {
        assert!(!exact(&targets), "{call}: {what}: {targets:?}");
    }
}

/// `interface` is the type of the named field, whose answer is `named`; the calls through the
/// embed have the same one, or none.
#[track_caller]
fn beside_the_named_field(
    (imports, decl, interface): (&[&str], &str, &str),
    more: Files,
    named: &[&str],
    answered: bool,
) {
    let program = asked(imports, decl, interface, more);
    let (calls, field) = targets(&program);
    assert_eq!(field, named, "the named field: {decl}");
    if !answered {
        return no_certain_target(&program, decl);
    }
    for (call, targets) in CALLS.iter().zip(calls) {
        assert_eq!(targets, named, "{call}: {decl}");
    }
}

const ONE: &[&str] = &["example/api"];

/// Another supplier of the name, nearer than the interface, is the target or hides it.
#[test]
fn a_nearer_supplier() {
    let own = "type T struct{ api.Doer }\n\nfunc (*T) Do(s string) string { return s }";
    let nearer = "type T struct {\n\tNear\n\tMid\n}\n\ntype Mid struct{ api.Doer }\n\n\
        type Near struct{}\n\nfunc (Near) Do(s string) string { return s }";
    for (decl, target) in [
        (own, "T app/app.go exact"),
        (nearer, "Near app/app.go exact"),
    ] {
        let program = asked(ONE, decl, "api.Doer", &[]);
        for (call, targets) in CALLS.iter().zip(targets(&program).0) {
            assert_eq!(targets, [target], "{call}: {decl}");
        }
    }
    let field = "type T struct {\n\tapi.Doer\n\tDo func(string) string\n}";
    let low = "type T struct {\n\tMid\n\tLow\n}\n\ntype Mid struct{ api.Doer }\n\n\
        type Low struct{ Do func(string) string }";
    // The first does not compile, because the field and the embed are of one depth in it.
    for decl in [low, field] {
        let source = source(ONE, decl, "api.Doer");
        no_certain_target(&program(&[("api/api.go", API), (APP, &source)]), decl);
    }
}

/// Go rejects these calls: two suppliers at one depth, twice the same interface, one struct by two
/// ways, an embed of the name.
#[test]
fn no_single_way() {
    for decl in [
        "type T struct {\n\tapi.Doer\n\tapi.Good\n}",
        "type T struct {\n\tA\n\tB\n}\n\ntype A struct{ api.Doer }\n\ntype B struct{ api.Doer }",
        "type T struct {\n\tA\n\tB\n}\n\ntype A struct{ C }\n\ntype B struct{ *C }\n\ntype C struct{ api.Doer }",
        "type T struct {\n\tMid\n\tDo\n}\n\ntype Mid struct{ api.Doer }\n\ntype Do struct{}",
    ] {
        let source = source(ONE, decl, "api.Doer");
        no_certain_target(&program(&[("api/api.go", API), (APP, &source)]), decl);
    }
}

/// An embed that is not read could have the method. Known limit: beside the interface, at its own
/// depth, it can not in a program that compiles.
#[test]
fn an_unread_embed_above_or_beside() {
    let above = "type T struct {\n\tsync.Mutex\n\tMid\n}\n\ntype Mid struct{ api.Doer }";
    let beside = "type T struct {\n\tsync.Mutex\n\tapi.Doer\n}";
    let generic = "type T struct {\n\tBox[int]\n\tMid\n}\n\ntype Mid struct{ api.Doer }\n\n\
        type Box[E any] struct{ e E }\n\nfunc (Box[E]) Do(s string) string { return s }";
    for decl in [above, beside] {
        beside_the_named_field(
            (&["example/api", "sync"], decl, "api.Doer"),
            &[],
            &BOTH,
            false,
        );
    }
    no_certain_target(&asked(ONE, generic, "api.Doer", &[]), generic);
}

/// A declaration for each build, of the struct, of the way or of the interface; and one that not
/// every build of the caller has.
#[test]
fn a_declaration_of_some_builds() {
    let mid = "package app\n\nimport \"example/api\"\n\ntype Mid struct{ api.Doer }\n";
    let other =
        "package app\n\nimport \"example/api\"\n\ntype Mid struct {\n\tn int\n\tapi.Doer\n}\n";
    let (linux, not) = (format!("{LINUX}{mid}"), format!("{OTHER}{other}"));
    let split = [("app/a.go", linux.as_str()), ("app/b.go", not.as_str())];
    let one = [("app/a.go", mid)];
    beside_the_named_field((ONE, "type T struct{ Mid }", "api.Doer"), &one, &BOTH, true);
    beside_the_named_field(
        (ONE, "type T struct{ Mid }", "api.Doer"),
        &split,
        &BOTH,
        false,
    );

    let per = "package api\n\ntype Per interface{ Do(s string) string }\n";
    let (linux, not) = (format!("{LINUX}{per}"), format!("{OTHER}{per}"));
    let split = [("api/a.go", linux.as_str()), ("api/b.go", not.as_str())];
    let one = [("api/a.go", per)];
    let source = source(ONE, "type T struct{ api.Per }", "api.Per");
    for (more, answered) in [(&one[..], true), (&split[..], false)] {
        let mut files = vec![("api/api.go", API), (APP, source.as_str())];
        files.extend(more);
        let calls = targets(&vetted(&files, &[""])).0;
        assert!(
            calls.iter().all(|targets| exact(targets) == answered),
            "{calls:?}"
        );
    }

    // The struct and the interface that only one build has, asked from a file of every build.
    let source = source_of_every_build();
    let tagged = format!("{LINUX}{mid}");
    let program = program(&[("api/api.go", API), (APP, &source), ("app/a.go", &tagged)]);
    no_certain_target(&program, "a struct of one build");
}

fn source_of_every_build() -> String {
    source(ONE, "type T struct{ Mid }", "api.Doer")
}

/// The file of the caller, of one build, sees the struct that every build has.
#[test]
fn control_a_caller_of_one_build() {
    let source = format!(
        "{LINUX}{}",
        source(ONE, "type T struct{ api.Doer }", "api.Doer")
    );
    let (calls, named) = targets(&program(&[("api/api.go", API), (APP, &source)]));
    assert_eq!(named, BOTH);
    assert_eq!(calls, [named.clone(), named.clone(), named]);
}

/// Go compiles the package with its test files too, in which the struct has the method itself.
#[test]
fn a_method_in_a_test_file() {
    let of = |ty: &str| format!("package app\n\nfunc ({ty}) Do(s string) string {{ return s }}\n");
    let decl = "type T struct{ api.Doer }\n\ntype Else struct{}";
    let named: &[&str] = &["Else app/app_test.go exact"];
    for (ty, answered) in [("T", false), ("Else", true)] {
        let more = of(ty);
        let program = asked(ONE, decl, "api.Doer", &[("app/app_test.go", &more)]);
        let calls = targets(&program).0;
        assert!(
            calls.iter().all(|t| exact(t) == answered),
            "{ty}: {calls:?}"
        );
        // Known limit, as for the named field: the implementer of the test file is not told.
        assert!(calls.iter().flatten().all(|t| !named.contains(&t.as_str())));
    }
}

/// Known limit: an alias is not followed. A method that is written on an alias of the struct
/// belongs to the struct.
#[test]
fn aliases() {
    let embed = "type T struct{ Alias }\n\ntype Alias = api.Doer";
    beside_the_named_field((ONE, embed, "api.Doer"), &[], &BOTH, false);
    let receiver = "type T struct{ api.Doer }\n\ntype Also = T\n\nfunc (Also) Do(s string) string { return s }";
    let program = asked(ONE, receiver, "api.Doer", &[]);
    for targets in targets(&program).0 {
        assert!(
            targets.iter().all(|t| !BOTH.contains(&t.as_str())),
            "{targets:?}"
        );
    }
}

/// An interface that is not read whole, and one with type parameters.
#[test]
fn an_interface_that_is_not_read() {
    let std = "type Both interface {\n\tapi.Doer\n\tio.Closer\n}\n\ntype T struct{ Both }";
    let generic = "type Gen[E any] interface{ Do(e E) string }\n\ntype T struct{ Gen[string] }";
    no_certain_target(&asked(&["example/api", "io"], std, "Both", &[]), std);
    let used = format!("var _ api.Doer\n\n{generic}");
    no_certain_target(&asked(ONE, &used, "Gen[string]", &[]), generic);
}

/// No implementer: the call has no target, for the reason that it had.
#[test]
fn an_interface_without_an_implementer() {
    let decl = "type Lone interface{ Do(s string) (string, error) }\n\ntype T struct{ Lone }";
    let program = asked(&[], decl, "Lone", &[]);
    let reasons = CALLS.map(|call| program.ask(APP, call).0);
    assert_eq!(reasons[0], ["drop UnknownName"]);
    assert!(reasons.iter().all(|targets| !exact(targets)), "{reasons:?}");
}

const TWO: &str = "type Two interface {\n\tDo(s string) string\n\tName() string\n}\n\n\
    type T struct{ Two }\n\ntype Plain struct{}\n\n\
    func (Plain) Do(s string) string { return s }\nfunc (Plain) Name() string       { return \"\" }\n\n";
const PLAIN: [&str; 1] = ["Plain app/app.go exact"];

/// A generic type implements the interface, or helps another type to. The search for implementers
/// passes it over, so the answer would lack a body. The named field has that gap; it is pinned here.
#[test]
fn a_generic_type_that_can_implement() {
    let method = "func (S) Do(s string) string { return s }";
    let name = |receiver: &str| format!("func ({receiver}) Name() string {{ return \"\" }}");
    let of = |receiver: &str| format!("func ({receiver}) Do(s string) string {{ return s }}");
    let g = "type G[E any] struct{}\n\n";
    let embeds = "type S struct{ G[int] }\n\n";
    for (more, answered) in [
        // By itself, on the value and on the pointer, and with a promoted method.
        (format!("{g}{}\n{}", of("G[E]"), name("G[E]")), false),
        (format!("{g}{}\n{}", of("*G[E]"), name("*G[E]")), false),
        (
            format!(
                "type G[E any] struct{{ Base }}\n\ntype Base struct{{}}\n\n{}\n\n{}",
                name("Base"),
                of("G[E]")
            ),
            false,
        ),
        // Embedded, once and twice, with the method that the outer type lacks.
        (format!("{g}{}\n\n{embeds}{method}", name("G[E]")), false),
        (
            format!(
                "{g}{}\n\ntype Mid struct{{ *G[int] }}\n\ntype S struct{{ Mid }}\n\n{method}",
                name("*G[E]")
            ),
            false,
        ),
        // An instance decides the signature: `G[string]` has both.
        (
            format!(
                "{g}func (G[E]) Do(e E) string {{ return \"\" }}\n{}",
                name("G[E]")
            ),
            false,
        ),
        // The generic struct declares no method itself.
        (
            format!(
                "type G[E any] struct{{ Base }}\n\ntype Base struct{{}}\n\n{}\n\n{embeds}{method}",
                name("Base")
            ),
            false,
        ),
        // Without one of the methods, or with another signature.
        (format!("{g}{}", name("G[E]")), true),
        (format!("{g}{}", of("G[E]")), true),
        (
            format!("{g}func (G[E]) Other() {{}}\n\n{embeds}{method}"),
            true,
        ),
        (
            format!("{g}{}\n\n{embeds}func (S) Do(n int) {{}}", name("G[E]")),
            true,
        ),
    ] {
        let decl = format!("{TWO}{more}");
        beside_the_named_field((&[], &decl, "Two"), &[], &PLAIN, answered);
    }
}

/// The same with an embed from outside the repository, which can have the methods that the type
/// lacks: `os.File` has `Name`. It has none that names a type of the repository.
#[test]
fn an_embed_from_outside_that_can_implement() {
    let hidden = "type S struct{ *os.File }\n\nfunc (S) Do(s string) string { return s }";
    let decl = format!("{TWO}{hidden}");
    beside_the_named_field((&["os"], &decl, "Two"), &[], &PLAIN, false);
    let own = "type Mine int\n\ntype Two interface {\n\tDo(s string) string\n\tName(Mine) string\n}\n\n\
        type T struct{ Two }\n\ntype Plain struct{}\n\nfunc (Plain) Do(s string) string { return s }\n\
        func (Plain) Name(Mine) string { return \"\" }\n\n";
    let named_here = format!("{own}{hidden}");
    beside_the_named_field((&["os"], &named_here, "Two"), &[], &PLAIN, true);
    // What declares every method itself is an implementer, whatever it embeds.
    let itself = format!("{decl}\n\nfunc (S) Name() string {{ return \"\" }}");
    let both = [PLAIN[0], "S app/app.go exact"];
    beside_the_named_field((&["os"], &itself, "Two"), &[], &both, true);
    // `os.File` hides the `Name` below it, which has another signature.
    let below =
        "type S struct {\n\t*os.File\n\tMid\n}\n\ntype Mid struct{ Low }\n\ntype Low struct{}\n\n\
        func (Low) Name(n int) {}\n\nfunc (S) Do(s string) string { return s }";
    let below = format!("{TWO}{below}");
    beside_the_named_field((&["os"], &below, "Two"), &[], &PLAIN, false);
    let private = named_here.replace("Name(Mine)", "name()");
    beside_the_named_field((&["os"], &private, "Two"), &[], &PLAIN, true);
    let lacks = format!("{TWO}type S struct{{ *os.File }}\n\nfunc (S) Do(n int) {{}}");
    beside_the_named_field((&["os"], &lacks, "Two"), &[], &PLAIN, true);
}

/// Known limits of the named field too: an implementer that only a test file declares is not told,
/// and a method with a body for each build has them all.
#[test]
fn limits_of_the_named_field() {
    let fake =
        "package api\n\ntype Fake struct{}\n\nfunc (Fake) Do(s string) string { return s }\n";
    let decl = "type T struct{ api.Doer }";
    beside_the_named_field(
        (ONE, decl, "api.Doer"),
        &[("api/fake_test.go", fake)],
        &BOTH,
        true,
    );
    let body = "package api\n\nfunc (Split) Do(s string) string { return s }\n";
    let (linux, not) = (format!("{LINUX}{body}"), format!("{OTHER}{body}"));
    let more = [
        ("api/split.go", "package api\n\ntype Split struct{}\n"),
        ("api/a.go", linux.as_str()),
        ("api/b.go", not.as_str()),
    ];
    let each = [
        "Good api/api.go exact",
        "Ptr api/api.go exact",
        "Split api/a.go exact",
        "Split api/b.go exact",
    ];
    beside_the_named_field((ONE, decl, "api.Doer"), &more, &each, true);
}

/// The published type is the interface, by its name; a type of the function with that name hides it.
#[test]
fn a_local_type_of_the_name() {
    let source = source(ONE, "type T struct{ api.Doer }", "api.Doer");
    for (local, answered) in [("type Else int", true), ("type Doer int", false)] {
        let call = format!("\t{local}\n\tx.f.Do(s)");
        let source = source.replacen("\tx.f.Do(s)", &call, 1);
        let program = program(&[("api/api.go", API), (APP, &source)]);
        assert_eq!(exact(&program.ask(APP, CALLS[1]).0), answered, "{local}");
        assert_eq!(program.ask(APP, NAMED).0, BOTH);
    }
}

/// Out of this rule: a parameter, a local, an element, a result, and three written fields.
#[test]
fn other_receivers_keep_their_answer() {
    let app = "package app\n\nimport \"example/mid\"\n\ntype hold struct {\n\tm    mid.Mid\n\th    *hold\n\tlist []mid.Mid\n}\n\n\
        func (x *hold) field()   { x.m.Do(\"\") }\nfunc (x *hold) three()   { x.h.h.m.Do(\"\") }\n\
        func (x *hold) element() { x.list[0].Do(\"\") }\n\nfunc param(p mid.Mid) { p.Do(\"\") }\n\n\
        func local() {\n\tl := mid.Mid{}\n\tl.Do(\"\")\n}\n\nfunc get() mid.Mid { return mid.Mid{} }\n\n\
        func result() { get().Do(\"\") }\n";
    let mid = "package mid\n\nimport \"example/api\"\n\ntype Mid struct{ api.Doer }\n";
    let program = vetted(
        &[("api/api.go", API), ("mid/mid.go", mid), (APP, app)],
        &[""],
    );
    assert_eq!(program.ask(APP, "x.m.Do(\"\")").0, BOTH);
    for call in [
        "x.h.h.m.Do(\"\")",
        "x.list[0].Do(\"\")",
        "p.Do(\"\")",
        "l.Do(\"\")",
        "get().Do(\"\")",
    ] {
        let targets = program.ask(APP, call).0;
        assert!(!exact(&targets), "{call}: {targets:?}");
    }
}

/// A private name belongs to its package: `x.do()` is not the `do` of an interface of another one,
/// also where that one is nearer.
#[test]
fn a_private_method_of_another_package() {
    let api = "package api\n\ntype Sealed interface{ do() }\n\ntype Good struct{}\n\nfunc (Good) do() {}\n\n\
        var _ Sealed = Good{}\n";
    let app = "package app\n\nimport \"example/api\"\n\ntype T struct {\n\tapi.Sealed\n\tMid\n}\n\n\
        type Mid struct{ Low }\n\ntype Low struct{}\n\nfunc (Low) do() {}\n\nfunc (x *T) own() { x.do() }\n\n\
        type one struct{ f T }\n\nfunc (x *one) call() { x.f.do() }\n\n\
        type inner interface{ do() }\n\ntype U struct{ inner }\n\nfunc (y *U) own() { y.do() }\n";
    let program = vetted(&[("api/api.go", api), (APP, app)], &[""]);
    for call in ["x.do()", "x.f.do()"] {
        let targets = program.ask(APP, call).0;
        assert!(
            !targets.iter().any(|t| t.starts_with("Good")),
            "{targets:?}"
        );
    }
    let own = program.ask(APP, "y.do()").0;
    assert!(own.contains(&"Low app/app.go exact".to_string()), "{own:?}");
    assert!(!own.iter().any(|t| t.starts_with("Good")), "{own:?}");
}

/// Each row keeps a certain control beside the composition that the named-field pool misses.
#[track_caller]
fn fold_composition(imports: &[&str], interface: &str, control: &str, hidden: &str, more: Files) {
    let decl = |supplier: &str| format!("{interface}\n{supplier}");
    beside_the_named_field((imports, &decl(control), "Two"), more, &PLAIN, true);
    beside_the_named_field((imports, &decl(hidden), "Two"), more, &PLAIN, false);
}

const SPLIT: &str = "type Two interface{ Do(string) string; N() }
type T struct{ Two }
type Plain struct{}
func (Plain) Do(s string) string { return s }
func (Plain) N() {}
";

const BASE: &str = "type Base struct{}
func (Base) Do(s string) string { return s }
";

macro_rules! composition {
    ($name:ident, $interface:expr, $imports:expr, $more:expr, $shared:expr, $control:expr, $hidden:expr) => {
        #[test]
        fn $name() {
            let shared = $shared;
            fold_composition(
                $imports,
                $interface,
                &format!("{shared}\n{}", $control),
                &format!("{shared}\n{}", $hidden),
                $more,
            );
        }
    };
}

composition!(
    local_readable,
    SPLIT,
    &[],
    &[],
    format!("{BASE}\ntype Companion struct{{}}\nfunc (Companion) N() {{}}"),
    "func get() any { type Hidden struct{ Base }; return Hidden{} }",
    "func get() Two { type Hidden struct{ Base; Companion }; return Hidden{} }"
);
composition!(
    anonymous_readable,
    SPLIT,
    &[],
    &[],
    format!("{BASE}\ntype Companion struct{{}}\nfunc (Companion) N() {{}}"),
    "func get() any { return struct{ Base }{} }",
    "func get() Two { return struct{ Base; Companion }{} }"
);
composition!(
    local_instantiated_embed,
    SPLIT,
    &[],
    &[],
    format!("{BASE}\ntype G[E any] struct{{}}\nfunc (G[E]) N() {{}}"),
    "func get() any { type Hidden struct{ G[int] }; return Hidden{} }",
    "func get() Two { type Hidden struct{ Base; G[int] }; return Hidden{} }"
);
composition!(
    local_outside_embed,
    TWO,
    &["os"],
    &[],
    BASE,
    "func get() any { type Hidden struct{ *os.File }; return Hidden{} }",
    "func get() Two { type Hidden struct{ Base; *os.File }; return Hidden{} }"
);
composition!(
    anonymous_outside_embed,
    TWO,
    &["os"],
    &[],
    BASE,
    "func get() any { return struct{ *os.File }{} }",
    "func get() Two { return struct{ Base; *os.File }{} }"
);
composition!(
    generic_defined_struct,
    SPLIT,
    &[],
    &[],
    "type Base struct{}\nfunc (Base) N() {}\ntype G[E any] struct{ Base }",
    "type Hidden G[int]",
    "type Hidden G[int]\nfunc (Hidden) Do(s string) string { return s }\nvar _ Two = Hidden{}"
);
composition!(
    generic_alias_embed, SPLIT, &[], &[],
    "type G[E any] struct{}\nfunc (G[E]) N() {}\ntype Ready = G[int]",
    "type Hidden struct{ Ready }",
    "type Hidden struct{ Ready }\nfunc (Hidden) Do(s string) string { return s }\nvar _ Two = Hidden{}"
);
composition!(
    generic_private_method, &SPLIT.replace("N()", "seal()"), &["example/q"],
    &[("q/q.go", "package q\ntype Foreign struct{}\nfunc (Foreign) seal() {}")],
    "type Deep struct{}\nfunc (Deep) seal() {}\ntype Mid struct{ Deep }",
    "type Hidden[E any] struct{ q.Foreign }\nfunc (Hidden[E]) Do(s string) string { return s }",
    "type Hidden[E any] struct{ q.Foreign; Mid }\nfunc (Hidden[E]) Do(s string) string { return s }\nvar _ Two = Hidden[int]{}"
);
composition!(
    generic_array_length,
    &SPLIT.replace("N()", "N([1+1]int)"),
    &[],
    &[],
    "type Base struct{}\nfunc (Base) N([2]int) {}\ntype Hidden[E any] struct{ Base }",
    "",
    "func (Hidden[E]) Do(s string) string { return s }\nvar _ Two = Hidden[int]{}"
);
composition!(
    generic_decimal_length_is_different, &SPLIT.replace("N()", "N([3]int)"), &[], &[],
    "type Base struct{}\nfunc (Base) N([2]int) {}",
    "type Hidden[E any] struct{ Base }\nfunc (Hidden[E]) Do(s string) string { return s }",
    "type Hidden[E any] struct{ Base }\nfunc (Hidden[E]) Do(s string) string { return s }\nfunc (Hidden[E]) N([3]int) {}\nvar _ Two = Hidden[int]{}"
);
composition!(
    generic_receiver_comment,
    SPLIT,
    &[],
    &[],
    "type Hidden[E any] struct{}\nfunc (Hidden[E]) Do(s string) string { return s }",
    "",
    "func (Hidden /* receiver */ [E]) N() {}\nvar _ Two = Hidden[int]{}"
);
composition!(
    generic_receiver_comment_on_called_method,
    SPLIT,
    &[],
    &[],
    "type Hidden[E any] struct{}\nfunc (Hidden [E]) N() {}",
    "",
    "func (Hidden /* receiver */ [E]) Do(s string) string { return s }\nvar _ Two = Hidden[int]{}"
);
composition!(
    alias_receiver_supplies_the_called_method,
    TWO,
    &["os"],
    &[],
    "type Hidden struct{ *os.File }\ntype Alias = Hidden",
    "",
    "func (Alias) Do(s string) string { return s }\nvar _ Two = Hidden{}"
);
composition!(
    alias_receiver_supplies_the_companion_method,
    SPLIT,
    &[],
    &[],
    "type Hidden struct{}\nfunc (Hidden) Do(s string) string { return s }\ntype Alias = Hidden",
    "func (Alias) Else() {}",
    "func (Alias) N() {}\nvar _ Two = Hidden{}"
);

#[test]
fn alias_receiver_hides_an_embedded_method() {
    let decl = format!(
        "{SPLIT}type Base struct{{}}\nfunc (Base) N() {{}}
type Decoy struct{{ Base }}
func (Decoy) Do(s string) string {{ return s }}
type Alias = Decoy\n"
    );
    let named = ["Decoy app/app.go exact", PLAIN[0]];
    beside_the_named_field((&[], &decl, "Two"), &[], &named, true);
    let hidden = format!("{decl}func (Alias) N(int) {{}}");
    beside_the_named_field((&[], &hidden, "Two"), &[], &named, false);
}

#[test]
fn alias_receiver_keeps_a_right_possible_target() {
    let main = source(&[], &SPLIT.replace(
        "type Plain struct{}\nfunc (Plain) Do(s string) string { return s }\nfunc (Plain) N() {}",
        "",
    ), "Two");
    let plain = "package app\ntype Plain struct{}\nfunc (Plain) Do(s string) string { return s }\nfunc (Plain) N() {}";
    let supplier = "package app
type Hidden struct{ f T }
type Alias = Hidden
func (h Hidden) Do(s string) string { return h.f.Do(s) }
";
    let call = "h.f.Do(s)";
    for (method, open) in [
        ("", false),
        ("func (Alias) N() {}\nvar _ Two = Hidden{}", true),
    ] {
        let hidden = format!("{supplier}{method}");
        let program = vetted(
            &[
                (APP, &main),
                ("app/plain.go", plain),
                ("app/hidden.go", &hidden),
            ],
            &[""],
        );
        if open {
            program.possible("app/hidden.go", call, &["Hidden app/hidden.go"]);
        } else {
            program.certain("app/hidden.go", call, &["Plain app/plain.go"]);
        }
    }
}

#[test]
fn tagged_override_does_not_cover_the_type() {
    let decl = format!(
        "{TWO}type Hidden struct{{ *os.File }}\nfunc (Hidden) Do(s string) string {{ return s }}"
    );
    let source = source(&["os"], &decl, "Two");
    let override_method =
        "package app\nfunc (Hidden) Name() int { return 0 }\nfunc get() Two { return Plain{} }";
    let tagged = format!("//go:build alternate\n\n{override_method}");
    for (override_source, more, open) in [
        (override_method, "package app", false),
        (
            tagged.as_str(),
            "//go:build !alternate\n\npackage app\nfunc get() Two { return Hidden{} }",
            true,
        ),
    ] {
        let program = vetted(
            &[
                (APP, &source),
                ("app/override.go", override_source),
                ("app/normal.go", more),
            ],
            &["", "alternate"],
        );
        if open {
            no_certain_target(&program, "tagged override");
        } else {
            for call in CALLS {
                assert_eq!(program.ask(APP, call).0, PLAIN, "{call}");
            }
        }
    }
}

composition!(
    generic_defined_struct_preserves_the_embedded_body,
    SPLIT,
    &[],
    &[],
    format!("{BASE}\ntype G[E any] struct{{ Base }}\ntype Hidden G[int]"),
    "",
    "func (Hidden) N() {}\nvar _ Two = Hidden{}"
);
composition!(
    a_generic_interface_instance_supplies_a_companion, SPLIT, &[], &[],
    "type G[E any] interface{ N() }",
    "type Hidden struct{ G[int] }",
    "type Hidden struct{ G[int] }\nfunc (Hidden) Do(s string) string { return s }\nvar _ Two = Hidden{}"
);
composition!(
    an_unnamed_argument_from_a_standard_library_embed,
    &SPLIT.replace("N()", "Read([]byte) (int, error)").replace(
        "Read([]byte) (int, error) {}",
        "Read([]byte) (int, error) { return 0, nil }"
    ),
    &["bytes"],
    &[],
    "type Hidden struct{ bytes.Buffer }",
    "",
    "func (Hidden) Do(s string) string { return s }\nvar _ Two = (*Hidden)(nil)"
);
composition!(
    a_builtin_interface_embed,
    &SPLIT
        .replace("N()", "Error() string")
        .replace("Error() string {}", "Error() string { return \"\" }"),
    &[],
    &[],
    "type Hidden struct{ error }",
    "",
    "func (Hidden) Do(s string) string { return s }\nvar _ Two = Hidden{}"
);

#[test]
fn instantiated_generic_alias_preserves_the_embedded_body() {
    use super::call_answers::vet_module;
    use super::element_receiver_test::write;
    let inherited = "type G[E any] struct{}
func (G[E]) Do(s string) string { return s }
type GA[E any] = G[E]
type Hidden struct{ GA[int] }
";
    for (method, open) in [
        ("", false),
        ("func (Hidden) N() {}\nvar _ Two = Hidden{}", true),
    ] {
        let decl = format!("{SPLIT}{inherited}{method}");
        let app = source(&[], &decl, "Two");
        let root = tempfile::tempdir().unwrap();
        write(root.path(), "module example\n\ngo 1.24\n", &[(APP, &app)]);
        vet_module(root.path(), &[""]);
        let program = program(&[(APP, &app)]);
        if open {
            no_certain_target(&program, method);
        } else {
            assert_eq!(
                targets(&program).0,
                CALLS.map(|_| PLAIN.map(str::to_string).to_vec())
            );
        }
    }
}

#[test]
fn a_local_embedder_keeps_a_right_possible_target() {
    let app = source(&[], TWO, "Two");
    let base = "package app
type Base struct{ f T }
func (b Base) Do(s string) string { return b.f.Do(s) }
";
    let control = "package app\nimport \"os\"\nfunc get() any { type Local struct{ *os.File }; return Local{} }";
    let local = "package app\nimport \"os\"\nfunc get() Two { type Local struct{ Base; *os.File }; return Local{} }";
    for (supplier, open) in [(control, false), (local, true)] {
        let program = vetted(
            &[
                (APP, &app),
                ("app/base.go", base),
                ("app/local.go", supplier),
            ],
            &[""],
        );
        if open {
            program.possible("app/base.go", "b.f.Do(s)", &["Base app/base.go"]);
        } else {
            program.certain("app/base.go", "b.f.Do(s)", &["Plain app/app.go"]);
        }
    }
}

#[test]
fn a_non_decimal_signature_cannot_disprove_a_non_generic_type() {
    for (length, open) in [("3", false), ("1+1", true)] {
        let decl = format!(
            "{}\ntype Hidden struct{{}}
             func (Hidden) Do(s string) string {{ return s }}
             func (Hidden) N([2]int) {{}}
             {}",
            SPLIT.replace("N()", &format!("N([{length}]int)")),
            if open { "var _ Two = Hidden{}" } else { "" },
        );
        beside_the_named_field((&[], &decl, "Two"), &[], &PLAIN, !open);
    }
}

#[test]
fn unread_signature_names_do_not_hide_a_structural_difference() {
    let cases = [
        (
            "context.Context, string",
            "context.Context, *http.Request",
            "",
        ),
        ("context.Context", "context.Context, string", ""),
        ("context.Context", "context.Context", " int"),
        ("[]context.Context", "map[string]context.Context", ""),
        ("[]context.Context", "*context.Context", ""),
        ("[]context.Context", "...context.Context", ""),
        ("chan<- context.Context", "<-chan context.Context", ""),
        (
            "func(context.Context) string",
            "func(context.Context) *http.Request",
            "",
        ),
        ("[2]context.Context", "[3]context.Context", ""),
        ("context.Context, Token", "context.Context, time.Time", ""),
        ("context.Context, int", "context.Context, time.Time", ""),
    ];
    let mut failures = Vec::new();
    for (required, written, result) in cases {
        let decl = |params: &str, result: &str| {
            format!(
                "{}\ntype Token int
                 type Hidden struct{{}}
                 func (Hidden) Do(s string) string {{ return s }}
                 func (Hidden) N({params}){result} {{ panic(\"fixture\") }}",
                SPLIT.replace("N()", &format!("N({required})"))
            )
        };
        // An equivalent nondecimal dimension also keeps a signature with an unread name open.
        let same = required.replace("[2]", "[1+1]");
        for (params, result, open) in [(same.as_str(), "", true), (written, result, false)] {
            let decl = decl(params, result);
            let decl = if open {
                decl.replace("type Hidden struct", "type Hidden[E any] struct")
                    .replace("(Hidden)", "(Hidden[E])")
                    + "\nvar _ Two = Hidden[int]{}"
            } else {
                decl
            };
            let imports: Vec<_> = [
                ("context.", "context"),
                ("http.", "net/http"),
                ("time.", "time"),
            ]
            .into_iter()
            .filter_map(|(qualifier, path)| decl.contains(qualifier).then_some(path))
            .collect();
            let program = asked(&imports, &decl, "Two", &[]);
            let (calls, named) = targets(&program);
            assert_eq!(named, PLAIN, "{decl}");
            for (call, actual) in CALLS.iter().zip(calls) {
                if (open && exact(&actual)) || (!open && actual != named) {
                    failures.push((required, params.to_string(), result, open, call, actual));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn an_own_body_hides_the_deeper_body_in_every_build() {
    let decl = format!(
        "{TWO}{BASE}
         type Hidden struct{{ Base; *os.File }}
         func (Hidden) Name() string {{ return \"\" }}"
    );
    let override_body = "package app\nfunc (Hidden) Do(s string) string { return s }";
    let tagged = format!("//go:build alternate\n\n{override_body}");
    let control = format!(
        "{TWO}{BASE}
         type Hidden struct{{ Base; *os.File }}
         var _ Two = Hidden{{}}"
    );
    beside_the_named_field((&["os"], &control, "Two"), &[], &PLAIN, false);
    beside_the_named_field(
        (&["os"], &control, "Two"),
        &[("app/_override.go", override_body)],
        &PLAIN,
        false,
    );
    let app = source(&["os"], &decl, "Two");
    let both = ["Hidden app/override.go exact", PLAIN[0]];
    for (body, open) in [(tagged.as_str(), true), (override_body, false)] {
        let program = vetted(
            &[(APP, &app), ("app/override.go", body)],
            &["", "alternate"],
        );
        if open {
            no_certain_target(&program, "override applies to only one build");
        } else {
            let (calls, named) = targets(&program);
            assert_eq!(named, both);
            for (call, actual) in CALLS.iter().zip(calls) {
                assert_eq!(actual, named, "{call}");
            }
        }
    }
}

/// Types of a function body are not in the index of the package. `type plain Config`, common
/// around encoders, has the fields of `Config` and what they promote, but none of its methods.
#[test]
fn types_of_a_function_body_that_can_implement() {
    let shared = format!(
        "{SPLIT}{BASE}
type Companion struct{{}}
func (Companion) N() {{}}
type Outer struct{{ Base }}
type Both struct{{ Base; Companion }}
func (Both) Do() {{}}
type Text string
func (Text) N() {{}}
type Alias = Outer
type Box[E any] struct{{ Base }}
type Boxed = Box[int]
type Again Box[int]"
    );
    // The declarations of a function body, the type it returns, and whether that is a `Two`.
    let bodies = [
        (
            "type Inner struct{ Base }; type H struct{ Inner; Companion }",
            "H",
            true,
        ),
        (
            "type Inner struct{ Base }; type H struct{ Inner }",
            "H",
            false,
        ),
        (
            "type Inner = Base; type H struct{ Inner; Companion }",
            "H",
            true,
        ),
        (
            "type Inner = struct{ Base }; type H struct{ Inner; Companion }",
            "H",
            true,
        ),
        (
            "type Inner = *Base; type H struct{ Inner; Companion }",
            "H",
            true,
        ),
        (
            "type Inner Outer; type H struct{ Inner; Companion }",
            "H",
            true,
        ),
        (
            "type Inner Outer; type H struct{ *Inner; Companion }",
            "H",
            true,
        ),
        (
            "type Inner Outer; type More Inner; type H struct{ More; Companion }",
            "H",
            true,
        ),
        ("type Inner Outer; type H struct{ Inner }", "H", false),
        // The method of `Base` itself is not inherited.
        (
            "type Inner Base; type H struct{ Inner; Companion }",
            "H",
            false,
        ),
        ("type Inner Text; type H struct{ Base; Inner }", "H", false),
        // `Both.Do` hides the promoted one; `H` does not have it.
        ("type H Both", "H", true),
        ("type H = Both", "H", false),
        ("type Inner Both; type H struct{ Inner }", "H", true),
        ("type H Outer", "H", false),
        ("type Inner Two; type H struct{ Inner }", "H", false),
        ("type H string", "H(\"\")", false),
        // An alias, an instance or parentheses stand between.
        (
            "type Inner Alias; type H struct{ Inner; Companion }",
            "H",
            true,
        ),
        ("type Inner Alias; type H struct{ Inner }", "H", false),
        (
            "type Inner (Outer); type H struct{ Inner; Companion }",
            "H",
            true,
        ),
        (
            "type Inner Box[int]; type H struct{ Inner; Companion }",
            "H",
            true,
        ),
        (
            "type Inner Boxed; type H struct{ Inner; Companion }",
            "H",
            true,
        ),
        (
            "type Inner Again; type H struct{ Inner; Companion }",
            "H",
            true,
        ),
    ];
    let mut failures = Vec::new();
    for (types, value, open) in bodies {
        let value = if value == "H" { "H{}" } else { value };
        let result = if open { "Two" } else { "any" };
        let decl = format!("{shared}\nfunc get() {result} {{ {types}; return {value} }}");
        let program = asked(&[], &decl, "Two", &[]);
        let (calls, named) = targets(&program);
        assert_eq!(named, PLAIN, "{types}");
        for (call, actual) in CALLS.iter().zip(calls) {
            if exact(&actual) == open || (!open && actual != named) {
                failures.push(format!("{types}: {call}: {actual:?}"));
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// A base that is not read can hold every body of the repository, whatever hides it: the call
/// stays open. A type of the package over such a base is a known limit.
#[test]
fn a_type_of_a_function_body_over_an_unread_type() {
    let shared = format!(
        "{SPLIT}{BASE}
type Companion struct{{}}
func (Companion) N() {{}}
type Outer struct{{ Base }}
type Both struct{{ Base; Companion }}
func (Both) Do() {{}}
type Box[E any] struct{{ Base }}
type Boxed = Box[int]"
    );
    let nine = (1..9).fold("type B0[E any] struct{ Base }".to_string(), |text, n| {
        format!("{text}\ntype B{n}[E any] B{}[E]", n - 1)
    }) + "\ntype B9[E any] B8[E]";
    let versioned = "import \"example/types/v2\"\ntype Alias = types.Shape";
    let types = "package types\n\ntype Base struct{}\nfunc (Base) Do(s string) string { return s }
type Shape struct{ Base }\n";
    let holder = "struct{ Inner; Companion }";
    for (more, base, holder) in [
        ("type Wrapped Boxed", "Wrapped", holder),
        ("type Wrapped = Boxed", "Wrapped", holder),
        ("type Shape = (Outer)", "Shape", holder),
        ("type Shape (Outer)", "Shape", holder),
        (nine.as_str(), "B9[int]", holder),
        (versioned, "Alias", holder),
        ("import \"example/types/v2\"", "types . Shape", holder),
    ] {
        let decl = format!(
            "{shared}\n{more}\nfunc get() Two {{ type Inner {base}; type H {holder}; return H{{}} }}"
        );
        // Imports stand before the other declarations.
        let (imports, decl) = match decl.contains("import ") {
            true => (
                &["example/types/v2"][..],
                decl.replace("import \"example/types/v2\"\n", ""),
            ),
            false => (&[][..], decl),
        };
        let program = asked(imports, &decl, "Two", &[("types/v2/types.go", types)]);
        let (calls, named) = targets(&program);
        assert_eq!(named, PLAIN, "{more}");
        for (call, actual) in CALLS.iter().zip(calls) {
            assert!(!exact(&actual), "{more}: {call}: {actual:?}");
        }
    }
    // A file whose names have no reading: a comment with a line end stands in a list.
    let hidden = "package hidden\n\nimport \"example/app\"\n
const (\n\ta = 1\n\tb /*\n*/ c = 2\n)\n
type Base struct{}\nfunc (Base) Do(s string) string { return s }
type Companion struct{}\nfunc (Companion) N() {}
type Both struct{ Base; Companion }\nfunc (Both) Do() {}
func Get() app.Two { type Inner Both; return Inner{} }\n";
    for (from, to) in [("/*", "/*"), ("b /*\n*/ c", "c")] {
        let hidden = hidden.replace(from, to);
        let program = asked(&[], &shared, "Two", &[("hidden/hidden.go", &hidden)]);
        no_certain_target(&program, "a file without a reading");
    }
    // One embed is enough, and a package can have its own `byte`.
    let own = "type Wrapped Boxed\nfunc (Wrapped) N() {}";
    for (more, types, holder) in [
        (own, "", "struct{ Wrapped }"),
        (own, "", "struct{ *Wrapped }"),
        (own, "type Inner = Wrapped; ", "struct{ Inner }"),
        ("type byte (Box[int])", "type Inner byte; ", holder),
    ] {
        let decl =
            format!("{shared}\n{more}\nfunc get() Two {{ {types}type H {holder}; return H{{}} }}");
        no_certain_target(&asked(&[], &decl, "Two", &[]), more);
    }
    // A file that the caller's build does not read says nothing.
    let local = "package app\n\nfunc scratch() any { type Inner Wrapped; return Inner{} }\n";
    let wrapped = format!("{shared}\ntype Wrapped Boxed");
    for (file, certain) in [
        ("app/scratch.go", false),
        ("app/scratch_test.go", true),
        ("app/_scratch.go", true),
    ] {
        let (calls, named) = targets(&asked(&[], &wrapped, "Two", &[(file, local)]));
        assert_eq!(named, PLAIN, "{file}");
        for (call, actual) in CALLS.iter().zip(calls) {
            assert_eq!(exact(&actual), certain, "{file}: {call}: {actual:?}");
        }
    }
    // The limit: the same base below a type of the package. The named field has the same answer.
    let limit = "type Wrapped Boxed\ntype H struct{ Wrapped; Companion }\nvar _ Two = H{}";
    let program = asked(&[], &format!("{shared}\n{limit}"), "Two", &[]);
    let (calls, named) = targets(&program);
    assert_eq!(named, PLAIN);
    assert_eq!(calls, [(); 3].map(|()| named.clone()));
}

/// `type Inner error` keeps the method of `error`, as a type over any other interface does.
#[test]
fn a_type_of_a_function_body_over_an_interface() {
    let shared = format!(
        "type Two interface{{ Do(string) string; Error() string }}
type T struct{{ Two }}
type Plain struct{{}}
func (Plain) Do(s string) string {{ return s }}
func (Plain) Error() string {{ return \"\" }}
{BASE}
type Fails interface{{ Error() string }}
type Other interface{{ Name() string }}"
    );
    for (over, open) in [("error", true), ("Fails", true), ("Other", false)] {
        let result = if open { "Two" } else { "any" };
        let types = format!("type Inner {over}; type H struct{{ Base; Inner }}");
        let decl = format!("{shared}\nfunc get() {result} {{ {types}; return H{{}} }}");
        let (calls, named) = targets(&asked(&[], &decl, "Two", &[]));
        assert_eq!(named, PLAIN, "{over}");
        for (call, actual) in CALLS.iter().zip(calls) {
            assert_eq!(exact(&actual), !open, "{over}: {call}: {actual:?}");
        }
    }
}

/// `Arg` in `func (Hidden[Arg]) Do(Arg)` is the parameter of the receiver, not the alias.
#[test]
fn a_type_parameter_of_the_receiver_hides_an_alias() {
    for (alias, imports) in [("[]byte", &[][..]), ("time.Time", &["time"][..])] {
        for (written, open) in [("Arg", true), ("[]Arg", false), ("Second", false)] {
            let decl = format!(
                "{SPLIT}
type Arg = {alias}
type Second = {alias}
type Hidden[A any] struct{{}}
func (*Hidden[Arg]) Do({written}) string {{ return \"\" }}
func (*Hidden[A]) N() {{}}
{}",
                if open {
                    "var _ Two = &Hidden[string]{}"
                } else {
                    ""
                }
            );
            let (calls, named) = targets(&asked(imports, &decl, "Two", &[]));
            assert_eq!(named, PLAIN, "{alias} {written}");
            for (call, actual) in CALLS.iter().zip(calls) {
                assert_eq!(
                    exact(&actual),
                    !open,
                    "{alias} {written}: {call}: {actual:?}"
                );
            }
        }
    }
}
