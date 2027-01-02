//! A method called on the result of a promoted method (#1257).
//!
//! `c.Ping()` is certain when `Client` embeds `*q.Base`; so is a call on what it returns, when
//! every step of the chain has one proved declaration and the last type means the same
//! declaration in every build. Each call is compared whole: every target with its grade, the
//! drop reason, and the implementers of the manifest.
//!
//! Every program compiles with `go vet ./...`, under each tag set it names. Set
//! `PRISM_GO_VET=1` to check that while the tests run.

use super::call_answers::{program, Files, Program, Targets};

/// What prism says of one call.
#[derive(Clone, Copy)]
pub(super) enum Is<'a> {
    /// One certain target, no site in the manifest.
    Direct(&'a str),
    /// The certain implementers of a call on an interface.
    Iface(&'a [&'a str]),
    /// Possible targets only.
    Possible(&'a [&'a str]),
    /// The one possible target that a name gives: the same-named method of the calling file's
    /// own unrelated type, which is wrong.
    Namesake,
    Dropped(&'a str),
}

fn expected(file: &str, is: Is) -> (Targets, Vec<String>) {
    let of = |list: &[&str], grade: &str| list.iter().map(|t| format!("{t} {grade}")).collect();
    match is {
        Is::Direct(target) => (of(&[target], "exact"), Vec::new()),
        Is::Iface(targets) => (
            of(targets, "exact"),
            targets
                .iter()
                .map(|t| t.split_once(' ').expect("type and file").0.to_string())
                .collect(),
        ),
        Is::Possible(targets) => (of(targets, "nameonly"), Vec::new()),
        Is::Namesake => (
            vec![format!("{} {file} nameonly", namesake(file))],
            Vec::new(),
        ),
        Is::Dropped(reason) => (vec![format!("drop {reason}")], Vec::new()),
    }
}

/// Every call of `cases`, as `(file, call, answer)`, has that answer. All misses are listed.
#[track_caller]
pub(super) fn all(built: &Program, cases: &[(&str, &str, Is)]) {
    let misses: Vec<_> = cases
        .iter()
        .filter_map(|(file, call, is)| {
            let got = built.ask(file, call);
            let want = expected(file, *is);
            (got != want).then(|| format!("{file} `{call}`: got {got:?}, want {want:?}"))
        })
        .collect();
    assert!(misses.is_empty(), "{}", misses.join("\n"));
}

/// The program of `files`, after `go vet` under each of `tags` when `PRISM_GO_VET` is set.
pub(super) fn vetted(files: Files, tags: &[&str]) -> Program {
    if std::env::var_os("PRISM_GO_VET").is_some() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("go.mod"), "module example\n\ngo 1.22\n").unwrap();
        for (path, source) in files {
            let path = root.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, source).unwrap();
        }
        for tag in tags {
            let output = std::process::Command::new("go")
                .args(["vet", "-tags", tag, "./..."])
                .current_dir(root.path())
                .env("GOPROXY", "off")
                .env("GOSUMDB", "off")
                .env("GOTOOLCHAIN", "local")
                .env("GOWORK", "off")
                .output()
                .expect("run offline go vet");
            assert!(
                output.status.success(),
                "go vet -tags {tag}: {}\n{files:#?}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }
    program(files)
}

// The common files.

pub(super) const Q: (&str, &str) = (
    "q/q.go",
    "package q\n\n\
     type Status struct{ Sub *Deep }\n\n\
     func (*Status) Err() error  { return nil }\n\
     func (*Status) Next() *Deep { return nil }\n\n\
     type Deep struct{ Core }\n\n\
     type Core struct{}\n\n\
     func (*Core) Run()           {}\n\
     func (*Core) Again() *Status { return nil }\n\n\
     type Base struct{ n int }\n\n\
     func (*Base) Ping() *Status                 { return nil }\n\
     func (*Base) Pair() (*Status, error)        { return nil, nil }\n\
     func (*Base) Val() Status                   { return Status{} }\n\
     func (*Base) Face() Doer                    { return nil }\n\
     func (*Base) ping() *Status                 { return nil }\n\n\
     type Doer interface{ Do() }\n\n\
     type Impl struct{}\n\n\
     func (Impl) Do() {}\n\n\
     type Fn func()\n\n\
     func (Fn) Set() *Status { return nil }\n",
);

/// A second type with `Err` in `q`, for the results by position.
pub(super) const Q_ZED: (&str, &str) = (
    "q/zed.go",
    "package q\n\n\
     type Zed struct{}\n\n\
     func (*Zed) Err() error { return nil }\n\n\
     func (*Base) Two() (*Status, *Zed)          { return nil, nil }\n\
     func (*Base) Named() (a, b *Status, z *Zed) { return }\n\
     func (*Base) Zed() *Zed                     { return nil }\n",
);

pub(super) const TYPES: (&str, &str) = (
    "a/types.go",
    "package a\n\nimport \"example/q\"\n\n\
     type Client struct{ *q.Base }\n\n\
     type Other struct{}\n\n\
     func (*Other) Err() error { return nil }\n\
     func (*Other) Run()       {}\n\
     func (*Other) Do(int)     {}\n",
);

const OTHER_ERR: &str = "Other a/types.go";
const STATUS: &str = "Status q/q.go";
const ZED: &str = "Zed q/zed.go";
const RUN: &str = "Core q/q.go";
pub(super) const P: Is = Is::Namesake;
pub(super) const X: Is = Is::Dropped("ExternalReceiver");
pub(super) const M: Is = Is::Dropped("MultiOwnerCollision");

/// The unrelated type of a calling file.
fn namesake(path: &str) -> String {
    let stem = path
        .rsplit('/')
        .next()
        .expect("base name")
        .trim_end_matches(".go");
    format!("N_{stem}")
}

/// A file of package `a` without a namesake: a name then gives no target.
pub(super) fn bare(path: &'static str, body: &str) -> (&'static str, String) {
    (path, format!("package a\n\n{body}"))
}

/// A file of package `a` with its own `Err`, `Run` and `Do` on a type that nothing embeds.
pub(super) fn file(path: &'static str, body: &str) -> (&'static str, String) {
    let n = namesake(path);
    let source = format!(
        "package a\n\n{body}\ntype {n} struct{{}}\n\n\
         func (*{n}) Err() error {{ return nil }}\n\
         func (*{n}) Run()       {{}}\n\
         func (*{n}) Do(int)     {{}}\n"
    );
    (path, source)
}

pub(super) fn with<'a>(
    base: &[(&'a str, &'a str)],
    more: &'a [(&'a str, String)],
) -> Vec<(&'a str, &'a str)> {
    let mut files = base.to_vec();
    files.extend(more.iter().map(|(path, source)| (*path, source.as_str())));
    files
}

// 1. Red: certain `q.Status.Err` afterwards.

#[test]
fn a_call_on_a_promoted_result_is_certain_wherever_the_receiver_is_written() {
    let more = [
        file(
            "a/more.go",
            "func New() *Client { return nil }\n\nvar V Client\n",
        ),
        file("a/direct.go", "func Direct(c *Client) { c.Ping().Err() }\n"),
        file(
            "a/local.go",
            "func Local(c *Client) {\n\ts := c.Ping()\n\ts.Err()\n}\n",
        ),
        file(
            "a/pair.go",
            "func Pair(c *Client) {\n\ts, err := c.Pair()\n\ts.Err()\n\tprintln(err)\n}\n",
        ),
        file(
            "a/var.go",
            "func Var(c Client) {\n\tvar s = c.Ping()\n\ts.Err()\n}\n",
        ),
        file(
            "a/value.go",
            "func Value(c *Client) {\n\ts := c.Val()\n\ts.Err()\n}\n",
        ),
        file(
            "a/if.go",
            "func If(c *Client) {\n\tif s := c.Ping(); s != nil {\n\t\tdefer s.Err()\n\t}\n}\n",
        ),
        file("a/own.go", "func (c *Client) Own() { c.Ping().Err() }\n"),
        file(
            "a/literal.go",
            "func Literal() {\n\tc := &Client{}\n\tc.Ping().Err()\n}\n",
        ),
        file(
            "a/ctor.go",
            "func Ctor() {\n\tc := New()\n\tc.Ping().Err()\n}\n",
        ),
        file("a/pkgvar.go", "func PkgVar() { V.Ping().Err() }\n"),
        file(
            "a/closure.go",
            "func Closure(c *Client) {\n\tfunc() { c.Ping().Err() }()\n}\n",
        ),
        file(
            "a/copy.go",
            "func Copy(c *Client) {\n\td := c\n\td.Ping().Err()\n}\n",
        ),
    ];
    let built = vetted(&with(&[Q, TYPES], &more), &[""]);
    let status = Is::Direct(STATUS);
    all(
        &built,
        &[
            ("a/direct.go", "c.Ping().Err()", status),
            ("a/local.go", "s.Err()", status),
            ("a/pair.go", "s.Err()", status),
            ("a/var.go", "s.Err()", status),
            ("a/value.go", "s.Err()", status),
            ("a/if.go", "s.Err()", status),
            ("a/own.go", "c.Ping().Err()", status),
            ("a/literal.go", "c.Ping().Err()", status),
            ("a/ctor.go", "c.Ping().Err()", status),
            ("a/pkgvar.go", "V.Ping().Err()", status),
            ("a/closure.go", "c.Ping().Err()", status),
            ("a/copy.go", "d.Ping().Err()", status),
        ],
    );
}

#[test]
fn a_call_on_a_promoted_result_is_certain_for_every_shape_of_the_embed() {
    let more = [
        file(
            "a/func.go",
            "import \"example/q\"\n\ntype FnClient struct{ q.Fn }\n\n\
             func FnCall(c *FnClient) { c.Set().Err() }\n",
        ),
        file(
            "a/alias.go",
            "import \"example/q\"\n\ntype Base = q.Base\n\ntype AliasClient struct{ *Base }\n\n\
             func Alias(c *AliasClient) { c.Ping().Err() }\n",
        ),
        file(
            "a/nested.go",
            "import \"example/q\"\n\ntype Mid struct{ *q.Base }\n\ntype Nested struct{ Mid }\n\n\
             func Nest(c *Nested) { c.Ping().Err() }\n",
        ),
        file(
            "a/same.go",
            "import (\n\t\"bytes\"\n\n\t\"example/q\"\n)\n\ntype Same struct {\n\t*bytes.Buffer\n\
             \t*q.Base\n}\n\nfunc Level(c *Same) { c.Ping().Err() }\n",
        ),
    ];
    let built = vetted(&with(&[Q, TYPES], &more), &[""]);
    let status = Is::Direct(STATUS);
    all(
        &built,
        &[
            ("a/func.go", "c.Set().Err()", status),
            ("a/alias.go", "c.Ping().Err()", status),
            ("a/nested.go", "c.Ping().Err()", status),
            ("a/same.go", "c.Ping().Err()", status),
        ],
    );
}

// 2. Red: chains, and the depth.

/// `calls` method results after `start`, each step on the type the one before returns.
fn chain(start: &str, calls: usize) -> String {
    let steps = ["Ping", "Next", "Again"];
    (0..calls).fold(start.to_string(), |chain, i| {
        format!(
            "{chain}.{}()",
            steps[if i == 0 { 0 } else { 1 + (i - 1) % 2 }]
        )
    })
}

/// The same over locals `d1` to `d<calls>`, and the name of the last one.
fn chain_over_locals(start: &str, calls: usize) -> (String, String) {
    let steps = ["Ping", "Next", "Again"];
    let mut body = String::new();
    let mut from = start.to_string();
    for i in 0..calls {
        let to = format!("d{}", i + 1);
        let step = steps[if i == 0 { 0 } else { 1 + (i - 1) % 2 }];
        body.push_str(&format!("\t{to} := {from}.{step}()\n"));
        from = to;
    }
    (body, from)
}

#[test]
fn chains_of_promoted_results_are_certain() {
    let more = [
        file(
            "a/four.go",
            "func Four(c *Client) { c.Ping().Next().Again().Err() }\n",
        ),
        file(
            "a/five.go",
            "func Five(c *Client) { c.Ping().Next().Again().Next().Run() }\n",
        ),
        file(
            "a/locals.go",
            "func Locals(c *Client) {\n\td := c.Ping().Next()\n\te := d.Again()\n\te.Err()\n}\n",
        ),
    ];
    let built = vetted(&with(&[Q, TYPES], &more), &[""]);
    all(
        &built,
        &[
            (
                "a/four.go",
                "c.Ping().Next().Again().Err()",
                Is::Direct(STATUS),
            ),
            (
                "a/five.go",
                "c.Ping().Next().Again().Next().Run()",
                Is::Direct(RUN),
            ),
            ("a/locals.go", "e.Err()", Is::Direct(STATUS)),
        ],
    );
}

/// Eight method results are followed, also those read through locals; a package function that
/// starts the chain uses none of them. Nine stay as before.
#[test]
fn the_depth_counts_every_method_result() {
    let (eight_locals, eighth) = chain_over_locals("c", 8);
    let (nine_locals, ninth) = chain_over_locals("c", 9);
    let line = |name: &str, body: &str| format!("func {name}(c *Client) {{ {body} }}\n");
    let eight = chain("c", 8);
    let nine = chain("c", 9);
    let mk_eight = chain("Mk()", 8);
    let mk_nine = chain("Mk()", 9);
    let more = [
        file("a/mk.go", "func Mk() *Client { return nil }\n"),
        file("a/eight.go", &line("Eight", &format!("{eight}.Run()"))),
        file("a/nine.go", &line("Nine", &format!("{nine}.Err()"))),
        file(
            "a/eightlocals.go",
            &format!("func EightLocals(c *Client) {{\n{eight_locals}\t{eighth}.Run()\n}}\n"),
        ),
        file(
            "a/ninelocals.go",
            &format!("func NineLocals(c *Client) {{\n{nine_locals}\t{ninth}.Err()\n}}\n"),
        ),
        file(
            "a/mkeight.go",
            &format!("func MkEight() {{ {mk_eight}.Run() }}\n"),
        ),
        file(
            "a/mknine.go",
            &format!("func MkNine() {{ {mk_nine}.Err() }}\n"),
        ),
    ];
    let built = vetted(&with(&[Q, TYPES], &more), &[""]);
    let run_call = format!("{eight}.Run()");
    let nine_call = format!("{nine}.Err()");
    let mk_run_call = format!("{mk_eight}.Run()");
    let mk_nine_call = format!("{mk_nine}.Err()");
    let eighth_call = format!("{eighth}.Run()");
    let ninth_call = format!("{ninth}.Err()");
    all(
        &built,
        &[
            ("a/eight.go", &run_call, Is::Direct(RUN)),
            ("a/nine.go", &nine_call, P),
            ("a/eightlocals.go", &eighth_call, Is::Direct(RUN)),
            ("a/ninelocals.go", &ninth_call, X),
            ("a/mkeight.go", &mk_run_call, Is::Direct(RUN)),
            ("a/mknine.go", &mk_nine_call, P),
        ],
    );
}

// Red: a result by its position.

#[test]
fn a_local_takes_the_result_at_its_position() {
    let more = [
        file(
            "a/two.go",
            "func Two(c *Client) {\n\tx, y := c.Two()\n\ty.Err()\n\tx.Err()\n}\n",
        ),
        file(
            "a/blank.go",
            "func Blank(c *Client) {\n\t_, y := c.Two()\n\ty.Err()\n}\n",
        ),
        file(
            "a/var.go",
            "func VarTwo(c *Client) {\n\tvar x, y = c.Two()\n\ty.Err()\n\t_ = x\n}\n",
        ),
        file(
            "a/named.go",
            "func Named(c *Client) {\n\t_, _, z := c.Named()\n\tz.Err()\n}\n",
        ),
        file(
            "a/both.go",
            "func Both(c *Client) {\n\tx, y := c.Ping(), c.Zed()\n\tx.Err()\n\ty.Err()\n}\n",
        ),
    ];
    let built = vetted(&with(&[Q, Q_ZED, TYPES], &more), &[""]);
    all(
        &built,
        &[
            ("a/two.go", "y.Err()", Is::Direct(ZED)),
            ("a/two.go", "x.Err()", Is::Direct(STATUS)),
            ("a/blank.go", "y.Err()", Is::Direct(ZED)),
            ("a/var.go", "y.Err()", Is::Direct(ZED)),
            ("a/named.go", "z.Err()", Is::Direct(ZED)),
            // Two values on the right are not one call: each name has its own.
            ("a/both.go", "x.Err()", Is::Direct(STATUS)),
            ("a/both.go", "y.Err()", Is::Direct(ZED)),
        ],
    );
}

// 3. Red: starts and ends.

#[test]
fn a_promoted_result_is_certain_from_any_readable_start_to_any_readable_end() {
    let more = [
        file(
            "a/more.go",
            "import \"example/q\"\n\ntype H struct{ c *Client }\n\ntype Own struct{}\n\n\
             func (*Own) Get() *q.Status { return nil }\n\n\
             type S struct {\n\tb *Client\n\to *Own\n}\n\n\
             type W struct{ q.Status }\n\ntype Mk struct{}\n\n\
             func (Mk) Get() *W { return nil }\n",
        ),
        file("a/param.go", "func Param(h *H) { h.c.Ping().Err() }\n"),
        file("a/own.go", "func (h *H) Own() { h.c.Ping().Err() }\n"),
        file(
            "a/field.go",
            "func Field(s *S) {\n\tt := s.b\n\tt.Ping().Err()\n}\n",
        ),
        file(
            "a/get.go",
            "func Get(s *S) {\n\tt := s.o\n\tu := t.Get()\n\tu.Err()\n}\n",
        ),
        file("a/last.go", "func Last(m Mk) { m.Get().Err() }\n"),
        file(
            "a/lastlocal.go",
            "func LastLocal(m Mk) {\n\tw := m.Get()\n\tw.Err()\n}\n",
        ),
        file(
            "a/face.go",
            "func Face(c *Client) {\n\td := c.Face()\n\td.Do()\n}\n",
        ),
    ];
    let built = vetted(&with(&[Q, TYPES], &more), &[""]);
    let status = Is::Direct(STATUS);
    all(
        &built,
        &[
            ("a/param.go", "h.c.Ping().Err()", status),
            ("a/own.go", "h.c.Ping().Err()", status),
            ("a/field.go", "t.Ping().Err()", status),
            ("a/get.go", "u.Err()", status),
            ("a/last.go", "m.Get().Err()", status),
            ("a/lastlocal.go", "w.Err()", status),
            ("a/face.go", "d.Do()", Is::Iface(&["Impl q/q.go"])),
        ],
    );
}

// 4. Controls: the same before and after.

#[test]
fn calls_outside_the_rule_keep_their_answers() {
    let more = [
        file(
            "a/more.go",
            "type G struct{}\n\nfunc (*G) Ping() *Other { return nil }\n",
        ),
        file("a/face.go", "func Face(c *Client) { c.Face().Do() }\n"),
        file(
            "a/copy.go",
            "func Copy(c *Client) {\n\tu := c.Ping()\n\tw := u\n\tw.Err()\n}\n",
        ),
        file("a/sub.go", "func Sub(c *Client) { c.Ping().Sub.Run() }\n"),
        file(
            "a/value.go",
            "func Value(c *Client) {\n\tf := c.Ping\n\tf().Err()\n}\n",
        ),
        file(
            "a/range.go",
            "func Range(cs []*Client) {\n\tfor _, c := range cs {\n\t\tc.Ping().Err()\n\t}\n}\n",
        ),
        file(
            "a/assert.go",
            "func Assert(x any) {\n\tc := x.(*Client)\n\tc.Ping().Err()\n}\n",
        ),
        file(
            "a/switch.go",
            "func Switch(x any) {\n\tswitch c := x.(type) {\n\tcase *Client:\n\t\t\
             c.Ping().Err()\n\t}\n}\n",
        ),
        file(
            "a/near.go",
            "import (\n\t\"bytes\"\n\n\t\"example/q\"\n)\n\ntype Mid struct{ *q.Base }\n\n\
             type Near struct {\n\t*bytes.Buffer\n\tMid\n}\n\nfunc Deeper(c *Near) { c.Ping().Err() }\n",
        ),
        file(
            "a/declared.go",
            "func Declared() {\n\ttype Client struct{ G }\n\tvar c Client\n\tc.Ping().Err()\n}\n",
        ),
        file(
            "a/block.go",
            "func Block(c *Client) {\n\t_ = c\n\t{\n\t\tc := &G{}\n\t\tc.Ping().Err()\n\t}\n}\n",
        ),
        file(
            "a/field.go",
            "import \"example/q\"\n\ntype Fielded struct {\n\tPing func() *Other\n\t*q.Base\n}\n\n\
             func Field(c *Fielded) { c.Ping().Err() }\n",
        ),
        file(
            "a/deeper.go",
            "import \"example/q\"\n\ntype Low struct{}\n\nfunc (Low) ping() *Other { return nil }\n\n\
             type OwnLow struct{ Low }\n\ntype Both struct {\n\t*q.Base\n\tOwnLow\n}\n\n\
             func Private(c *Both) { c.ping().Err() }\n",
        ),
        file(
            "a/guess.go",
            "import \"example/q\"\n\ntype Actual struct{ *q.Base }\n\ntype S struct{}\n\n\
             func (*S) Ping() *Other { return nil }\n\n\
             func NewS() Actual { return Actual{} }\n\n\
             func Parenthesized() {\n\tvar s = (NewS())\n\ts.Ping().Err()\n}\n",
        ),
        file(
            "a/guesspair.go",
            "func Pair() {\n\tvar s, n = NewS(), 1\n\ts.Ping().Err()\n\tprintln(n)\n}\n",
        ),
        file(
            "a/embedded.go",
            "type Holder struct{ c *Client }\n\ntype Outer struct{ Holder }\n\n\
             func Embedded(s *Outer) { s.c.Ping().Err() }\n",
        ),
    ];
    let built = vetted(&with(&[Q, TYPES], &more), &[""]);
    all(
        &built,
        &[
            ("a/face.go", "c.Face().Do()", P),
            ("a/assert.go", "c.Ping().Err()", P),
            ("a/switch.go", "c.Ping().Err()", P),
            ("a/near.go", "c.Ping().Err()", P),
            ("a/declared.go", "c.Ping().Err()", P),
            ("a/block.go", "c.Ping().Err()", Is::Direct(OTHER_ERR)),
            ("a/field.go", "c.Ping().Err()", Is::Direct(OTHER_ERR)),
            ("a/deeper.go", "c.ping().Err()", P),
        ],
    );
    // A copy, a field, an element or a function on the way (`element_result_test.rs`).
    let status = Is::Direct(STATUS);
    all(
        &built,
        &[
            ("a/copy.go", "w.Err()", status),
            ("a/value.go", "f().Err()", status),
            ("a/sub.go", "c.Ping().Sub.Run()", Is::Direct(RUN)),
            ("a/range.go", "c.Ping().Err()", status),
            ("a/guess.go", "s.Ping().Err()", status),
            ("a/guesspair.go", "s.Ping().Err()", status),
            ("a/embedded.go", "s.c.Ping().Err()", status),
        ],
    );
}

#[test]
fn generic_types_and_embedded_interfaces_keep_their_answers() {
    let generic = (
        "q/generic.go",
        "package q\n\n\
         type GB[T any] struct{ v T }\n\n\
         func (*GB[T]) Ping() *Status { return nil }\n\n\
         type R2[T any] struct{ v T }\n\n\
         func (*R2[T]) Err() error { return nil }\n\n\
         func (*Base) R2() *R2[int] { return nil }\n\n\
         type TP[T any] struct{}\n\n\
         func (*TP[T]) Get() T {\n\tvar v T\n\treturn v\n}\n\n\
         type Pinger interface{ Ping() *Status }\n",
    );
    let more = [
        bare(
            "a/gembed.go",
            "import \"example/q\"\n\ntype GClient struct{ *q.GB[int] }\n\n\
             func GEmbed(c *GClient) { c.Ping().Err() }\n",
        ),
        bare(
            "a/grecv.go",
            "import \"example/q\"\n\ntype C2[T any] struct{ *q.Base }\n\n\
             func (c *C2[T]) Recv() { c.Ping().Err() }\n",
        ),
        bare("a/gresult.go", "func GResult(c *Client) { c.R2().Err() }\n"),
        bare(
            "a/gparam.go",
            "import \"example/q\"\n\ntype TPClient struct{ *q.TP[*q.Status] }\n\n\
             func GParam(c *TPClient) { c.Get().Err() }\n",
        ),
        file(
            "a/iface.go",
            "import \"example/q\"\n\ntype IClient struct{ q.Pinger }\n\n\
             func IFace(c *IClient) { c.Ping().Err() }\n",
        ),
    ];
    let built = vetted(&with(&[Q, generic, TYPES], &more), &[""]);
    all(
        &built,
        &[
            ("a/gembed.go", "c.Ping().Err()", M),
            ("a/grecv.go", "c.Ping().Err()", M),
            (
                "a/gresult.go",
                "c.R2().Err()",
                Is::Direct("R2[T] q/generic.go"),
            ),
            ("a/gparam.go", "c.Get().Err()", M),
            ("a/iface.go", "c.Ping().Err()", P),
        ],
    );
}
