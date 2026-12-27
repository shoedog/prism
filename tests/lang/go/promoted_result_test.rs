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
enum Is<'a> {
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
fn all(built: &Program, cases: &[(&str, &str, Is)]) {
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
fn vetted(files: Files, tags: &[&str]) -> Program {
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

const Q: (&str, &str) = (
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
const Q_ZED: (&str, &str) = (
    "q/zed.go",
    "package q\n\n\
     type Zed struct{}\n\n\
     func (*Zed) Err() error { return nil }\n\n\
     func (*Base) Two() (*Status, *Zed)          { return nil, nil }\n\
     func (*Base) Named() (a, b *Status, z *Zed) { return }\n\
     func (*Base) Zed() *Zed                     { return nil }\n",
);

const TYPES: (&str, &str) = (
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
const ZED: &str = "Zed q/q.go";
const RUN: &str = "Core q/q.go";
const P: Is = Is::Namesake;
const X: Is = Is::Dropped("ExternalReceiver");
const M: Is = Is::Dropped("MultiOwnerCollision");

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
fn bare(path: &'static str, body: &str) -> (&'static str, String) {
    (path, format!("package a\n\n{body}"))
}

/// A file of package `a` with its own `Err`, `Run` and `Do` on a type that nothing embeds.
fn file(path: &'static str, body: &str) -> (&'static str, String) {
    let n = namesake(path);
    let source = format!(
        "package a\n\n{body}\ntype {n} struct{{}}\n\n\
         func (*{n}) Err() error {{ return nil }}\n\
         func (*{n}) Run()       {{}}\n\
         func (*{n}) Do(int)     {{}}\n"
    );
    (path, source)
}

fn with<'a>(base: &[(&'a str, &'a str)], more: &'a [(&'a str, String)]) -> Vec<(&'a str, &'a str)> {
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
            // Control: two values on the right are not one call.
            ("a/both.go", "x.Err()", P),
            ("a/both.go", "y.Err()", P),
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
            ("a/copy.go", "w.Err()", P),
            ("a/sub.go", "c.Ping().Sub.Run()", P),
            ("a/value.go", "f().Err()", P),
            ("a/range.go", "c.Ping().Err()", P),
            ("a/assert.go", "c.Ping().Err()", P),
            ("a/switch.go", "c.Ping().Err()", P),
            ("a/near.go", "c.Ping().Err()", P),
            ("a/declared.go", "c.Ping().Err()", P),
            ("a/block.go", "c.Ping().Err()", Is::Direct(OTHER_ERR)),
            ("a/field.go", "c.Ping().Err()", P),
            ("a/deeper.go", "c.ping().Err()", P),
            ("a/guess.go", "s.Ping().Err()", P),
            ("a/guesspair.go", "s.Ping().Err()", P),
            ("a/embedded.go", "s.c.Ping().Err()", P),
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
            ("a/gresult.go", "c.R2().Err()", M),
            ("a/gparam.go", "c.Get().Err()", M),
            ("a/iface.go", "c.Ping().Err()", P),
        ],
    );
}

// 5. Controls that a missing condition breaks. Each stays as it is.

fn nearer(client: &str, embedded: &str) -> Vec<(&'static str, String)> {
    vec![
        ("a/types.go", client.to_string()),
        (
            "a/d.go",
            format!(
                "//go:build direct\n\npackage a\n\nfunc (*{embedded}) Ping() *Other {{ return nil }}\n"
            ),
        ),
        file("a/direct.go", "func Direct(c *Client) { c.Ping().Err() }\n"),
        file(
            "a/local.go",
            "func Local(c *Client) {\n\ts := c.Ping()\n\ts.Err()\n}\n",
        ),
    ]
}

/// (a) A nearer method in one build.
#[test]
fn a_nearer_method_in_one_build_keeps_the_answer() {
    let files = nearer(TYPES.1, "Client");
    let built = vetted(&with(&[Q], &files), &["", "direct"]);
    all(
        &built,
        &[
            ("a/direct.go", "c.Ping().Err()", P),
            ("a/local.go", "s.Err()", X),
        ],
    );
    let on_mid = TYPES.1.replace(
        "type Client struct{ *q.Base }",
        "type Client struct{ Mid }\n\ntype Mid struct{ *q.Base }",
    );
    let files = nearer(&on_mid, "Mid");
    let built = vetted(&with(&[Q], &files), &["", "direct"]);
    all(&built, &[("a/direct.go", "c.Ping().Err()", P)]);
}

/// (b) A nearer method, or a field, that only a test declares.
#[test]
fn a_nearer_selector_in_a_test_keeps_the_answer() {
    let more = [
        file(
            "a/z_test.go",
            "func (*Client) Ping() *Other { return nil }\n",
        ),
        file("a/direct.go", "func Direct(c *Client) { c.Ping().Err() }\n"),
        file(
            "a/local.go",
            "func Local(c *Client) {\n\ts := c.Ping()\n\ts.Err()\n}\n",
        ),
    ];
    let built = vetted(&with(&[Q, TYPES], &more), &[""]);
    all(
        &built,
        &[
            ("a/direct.go", "c.Ping().Err()", P),
            ("a/local.go", "s.Err()", X),
        ],
    );

    // The result type has `Err` by an embed, and a test file of its package declares one on it.
    let q = (
        "q/q.go",
        "package q\n\ntype Inner struct{}\n\nfunc (*Inner) Err() error { return nil }\n\n\
         type Res struct{ Inner }\n\ntype Base struct{}\n\n\
         func (*Base) Ping() *Res { return nil }\n",
    );
    let test = (
        "q/z_test.go",
        "package q\n\nfunc (*Res) Err() error { return nil }\n",
    );
    let more = [file(
        "a/direct.go",
        "func Direct(c *Client) { c.Ping().Err() }\n",
    )];
    let built = vetted(&with(&[q, test, TYPES], &more), &[""]);
    all(&built, &[("a/direct.go", "c.Ping().Err()", P)]);

    // A field `Ping` in an embed that only the test build of its struct declares.
    let types = TYPES.1.replace(
        "type Client struct{ *q.Base }",
        "type Client struct {\n\tMid\n\tBranch\n}\n\ntype Branch struct{ *q.Base }",
    );
    let more = [
        (
            "a/mid.go",
            "//go:build !shadow\n\npackage a\n\ntype Mid struct{}\n".to_string(),
        ),
        (
            "a/mid_test.go",
            "//go:build shadow\n\npackage a\n\ntype Mid struct{ Ping func() *Other }\n".to_string(),
        ),
        file("a/direct.go", "func Direct(c *Client) { c.Ping().Err() }\n"),
    ];
    let types_file = ("a/types.go", types.as_str());
    let built = vetted(&with(&[Q, types_file], &more), &["", "shadow"]);
    all(&built, &[("a/direct.go", "c.Ping().Err()", P)]);
}

/// The result type of `Base.Ping` is `Result`; the files of `q` say what `Result` is.
fn result_name(q_files: &[(&'static str, String)], tags: &[&str]) -> Program {
    let alias = (
        "q/result.go",
        "package q\n\ntype Result = Choice\n".to_string(),
    );
    let mut files = q_files.to_vec();
    files.push(alias);
    tagged_result_name(TYPES, &files, tags)
}

fn tagged_result_name(
    types: (&str, &str),
    q_files: &[(&'static str, String)],
    tags: &[&str],
) -> Program {
    let q = (
        "q/q.go",
        "package q\n\ntype Base struct{}\n\nfunc (*Base) Ping() *Result { return nil }\n",
    );
    let more = [
        bare("a/direct.go", "func Direct(c *Client) { c.Ping().Err() }\n"),
        bare(
            "a/local.go",
            "func Local(c *Client) {\n\ts := c.Ping()\n\ts.Err()\n}\n",
        ),
    ];
    let mut files = with(&[q, types], &more);
    files.extend(
        q_files
            .iter()
            .map(|(path, source)| (*path, source.as_str())),
    );
    vetted(&files, tags)
}

fn item(tag: &str, name: &str, fields: &str) -> String {
    let constraint = match tag {
        "" => String::new(),
        tag => format!("//go:build {tag}\n\n"),
    };
    format!(
        "{constraint}package q\n\ntype {name} struct{{{fields}}}\n\n\
         func (*{name}) Err() error {{ return nil }}\n"
    )
}

/// (c) A result name that means another type in another build.
#[test]
fn a_result_name_that_changes_with_the_build_keeps_the_answer() {
    let unchanged = [
        ("a/direct.go", "c.Ping().Err()", M),
        ("a/local.go", "s.Err()", X),
    ];
    let types = [
        ("q/item.go", item("", "Item", "")),
        ("q/zed.go", item("", "Zed", "")),
    ];
    let noflip = "//go:build !flip\n\npackage q\n\ntype Choice = Item\n";
    let flip = "//go:build flip\n\npackage q\n\ntype Choice = Zed\n";
    let mut files = types.to_vec();
    files.push(("q/noflip.go", noflip.to_string()));
    files.push(("q/flip.go", flip.to_string()));
    all(&result_name(&files, &["", "flip"]), &unchanged);

    // `Zed` and `Choice` are of `m/r`, which one build of `q` imports with a dot.
    let plain = "//go:build !flip\n\npackage q\n\ntype Result = Item\n";
    let dot = "//go:build flip\n\npackage q\n\nimport . \"example/r\"\n\ntype Result = Choice\n";
    let r = "package r\n\ntype Zed struct{}\n\nfunc (*Zed) Err() error { return nil }\n\n\
             type Choice = Zed\n";
    let files = vec![
        ("q/item.go", item("", "Item", "")),
        ("q/noflip.go", plain.to_string()),
        ("q/flip.go", dot.to_string()),
        ("r/r.go", r.to_string()),
    ];
    all(
        &tagged_result_name(TYPES, &files, &["", "flip"]),
        &unchanged,
    );

    // `Item` is declared once per tag, and nothing else has `Err`.
    let files = vec![
        (
            "q/choice.go",
            "package q\n\ntype Choice = Item\n".to_string(),
        ),
        ("q/noflip.go", item("!flip", "Item", "")),
        ("q/flip.go", item("flip", "Item", " n int ")),
    ];
    let alias = (
        "q/result.go",
        "package q\n\ntype Result = Choice\n".to_string(),
    );
    let mut files = files.to_vec();
    files.push(alias);
    let client = "package a\n\nimport \"example/q\"\n\ntype Client struct{ *q.Base }\n";
    all(
        &tagged_result_name(("a/types.go", client), &files, &["", "flip"]),
        &[
            (
                "a/direct.go",
                "c.Ping().Err()",
                Is::Possible(&["Item q/flip.go", "Item q/noflip.go"]),
            ),
            ("a/local.go", "s.Err()", X),
        ],
    );
}

/// Red, beside (c): the same names without a tag name one type.
#[test]
fn a_result_name_that_is_one_type_in_every_build_is_certain() {
    let files = vec![
        (
            "q/choice.go",
            "package q\n\ntype Choice = Item\n".to_string(),
        ),
        ("q/item.go", item("", "Item", "")),
    ];
    let built = result_name(&files, &[""]);
    all(
        &built,
        &[
            (
                "a/direct.go",
                "c.Ping().Err()",
                Is::Direct("Item q/item.go"),
            ),
            ("a/local.go", "s.Err()", Is::Direct("Item q/item.go")),
        ],
    );
}

/// (d) An embed that means another type in another build.
#[test]
fn an_embed_that_changes_with_the_build_keeps_the_answer() {
    let r = (
        "r/r.go",
        "//go:build flip\n\npackage r\n\ntype Out struct{}\n\n\
         func (*Out) Err() error { return nil }\n\ntype Base struct{}\n\n\
         func (*Base) Ping() *Out { return nil }\n",
    );
    let doc = ("r/doc.go", "package r\n\ntype Anchor struct{}\n");
    let types = TYPES.1.replace(
        "import \"example/q\"\n\ntype Client struct{ *q.Base }",
        "import . \"example/r\"\n\nvar _ Anchor\n\ntype Client struct{ Base }",
    );
    let more = [
        (
            "a/noflip.go",
            "//go:build !flip\n\npackage a\n\nimport \"example/q\"\n\ntype Base struct{ *q.Base }\n"
                .to_string(),
        ),
        file("a/direct.go", "func Direct(c *Client) { c.Ping().Err() }\n"),
    ];
    let built = vetted(
        &with(&[Q, r, doc, ("a/types.go", types.as_str())], &more),
        &["", "flip"],
    );
    all(&built, &[("a/direct.go", "c.Ping().Err()", P)]);

    // An alias of two types, declared in `a` and in `q`.
    let second = (
        "q/second.go",
        "package q\n\ntype Second struct{}\n\nfunc (*Second) Ping() *Zed { return nil }\n",
    );
    let base = [Q, Q_ZED, second];
    let types = TYPES.1.replace(
        "import \"example/q\"\n\ntype Client struct{ *q.Base }",
        "type Client struct{ *Embed }",
    );
    let alias = |tag: &str, to: &str| {
        format!("//go:build {tag}\n\npackage a\n\nimport \"example/q\"\n\ntype Embed = q.{to}\n")
    };
    let more = [
        ("a/noflip.go", alias("!flip", "Base")),
        ("a/flip.go", alias("flip", "Second")),
        file("a/direct.go", "func Direct(c *Client) { c.Ping().Err() }\n"),
    ];
    let built = vetted(
        &with(
            &[&base[..], &[("a/types.go", types.as_str())]].concat(),
            &more,
        ),
        &["", "flip"],
    );
    all(&built, &[("a/direct.go", "c.Ping().Err()", P)]);
    let types = TYPES.1.replace(
        "type Client struct{ *q.Base }",
        "type Client struct{ *q.Embed }",
    );
    let alias =
        |tag: &str, to: &str| format!("//go:build {tag}\n\npackage q\n\ntype Embed = {to}\n");
    let more = [
        ("q/noflip.go", alias("!flip", "Base")),
        ("q/flip.go", alias("flip", "Second")),
        file("a/direct.go", "func Direct(c *Client) { c.Ping().Err() }\n"),
    ];
    let built = vetted(
        &with(
            &[&base[..], &[("a/types.go", types.as_str())]].concat(),
            &more,
        ),
        &["", "flip"],
    );
    all(&built, &[("a/direct.go", "c.Ping().Err()", P)]);
}

/// (e) A type in the middle, or at the start, that means another type in another build.
#[test]
fn a_type_on_the_way_that_changes_with_the_build_keeps_the_answer() {
    let q = (
        "q/q.go",
        "package q\n\ntype Status struct{}\n\nfunc (*Status) Err() error { return nil }\n\n\
         type Result = Choice\n\ntype Base struct{}\n\nfunc (*Base) Mk() *Result { return nil }\n",
    );
    let of =
        |tag: &str, name: &str| format!("//go:build {tag}\n\npackage q\n\ntype Choice = {name}\n");
    let type_go = |name: &str| {
        format!(
            "package q\n\ntype {name} struct{{}}\n\nfunc (*{name}) Go() *Status {{ return nil }}\n"
        )
    };
    let more = [
        ("q/noflip.go", of("!flip", "Item")),
        ("q/flip.go", of("flip", "Zed")),
        ("q/item.go", type_go("Item")),
        ("q/zed.go", type_go("Zed")),
        file(
            "a/direct.go",
            "func Direct(c *Client) { c.Mk().Go().Err() }\n",
        ),
        file(
            "a/start.go",
            "import \"example/q\"\n\nfunc Start(c *q.Result) { c.Go().Err() }\n",
        ),
    ];
    let built = vetted(&with(&[q, TYPES], &more), &["", "flip"]);
    all(
        &built,
        &[
            ("a/direct.go", "c.Mk().Go().Err()", P),
            ("a/start.go", "c.Go().Err()", P),
        ],
    );
}

/// (f) Array lengths of another package make another method set.
#[test]
fn an_interface_result_with_array_lengths_keeps_the_answer() {
    let q = (
        "q/q.go",
        "package q\n\nconst Size = 4\n\ntype Hasher interface {\n\tHash() [Size]byte\n\t\
         Put([Size]byte)\n}\n\ntype Right struct{}\n\n\
         func (Right) Hash() [Size]byte { return [Size]byte{} }\n\
         func (Right) Put([Size]byte)   {}\n\ntype Base struct{}\n\n\
         func (*Base) Mk() Hasher { return Right{} }\n",
    );
    let r = (
        "r/r.go",
        "package r\n\nconst Size = 8\n\ntype Wrong struct{}\n\n\
         func (Wrong) Hash() [Size]byte { return [Size]byte{} }\n\
         func (Wrong) Put([Size]byte)   {}\n",
    );
    let more = [file(
        "a/direct.go",
        "func Direct(c *Client) { c.Mk().Hash() }\n",
    )];
    let built = vetted(&with(&[q, r, TYPES], &more), &[""]);
    all(&built, &[("a/direct.go", "c.Mk().Hash()", M)]);
}

/// (g) An interface that cannot be read whole, repaired by #1316.
#[test]
fn an_interface_result_that_is_not_whole_keeps_the_answer() {
    let q = (
        "q/q.go",
        "package q\n\ntype Info interface {\n\tHidden\n\tMeta()\n}\n\n\
         type More interface{ Extra() }\n\ntype Good struct{}\n\nfunc (Good) Meta()  {}\n\
         func (Good) Extra() {}\n\nvar _ Info = Good{}\n\ntype Base struct{}\n\n\
         func (*Base) Open() Info { return nil }\n",
    );
    let special = (
        "q/special.go",
        "//go:build special\n\npackage q\n\ntype Hidden interface{}\n",
    );
    let other = (
        "q/other.go",
        "//go:build !special\n\npackage q\n\ntype Hidden = More\n\ntype Decoy struct{}\n\n\
         func (Decoy) Meta() {}\n",
    );
    let more = [
        file(
            "a/direct.go",
            "func Direct(c *Client) { c.Open().Meta() }\n",
        ),
        file(
            "a/local.go",
            "func Local(c *Client) {\n\ti := c.Open()\n\ti.Meta()\n}\n",
        ),
        file(
            "a/field.go",
            "import \"example/q\"\n\ntype S struct{ i q.Info }\n\n\
             func Field(s *S) {\n\tt := s.i\n\tt.Meta()\n}\n",
        ),
        file(
            "a/written.go",
            "import \"example/q\"\n\nfunc Written(i q.Info) { i.Meta() }\n",
        ),
    ];
    for with_tag in [true, false] {
        let mut base = vec![q, other, TYPES];
        let tags: &[&str] = if with_tag {
            base.push(special);
            &["", "special"]
        } else {
            &[""]
        };
        let built = vetted(&with(&base, &more), tags);
        // The written interface keeps both, an older fault (#1299); without the other tag it
        // already refuses.
        let written = if with_tag {
            Is::Iface(&["Decoy q/other.go", "Good q/q.go"])
        } else {
            X
        };
        all(
            &built,
            &[
                ("a/direct.go", "c.Open().Meta()", M),
                ("a/local.go", "i.Meta()", X),
                ("a/field.go", "t.Meta()", M),
                ("a/written.go", "i.Meta()", written),
            ],
        );
    }
}

/// (h) A function that only an ignored file declares, `_ignored.go`, does not exist for Go.
#[test]
fn a_function_in_an_ignored_file_declares_nothing() {
    let q = (
        "q/q.go",
        "package q\n\ntype Base struct{}\n\ntype Wrong struct{}\n\n\
         func (Base) Make() Wrong { return Wrong{} }\n\
         func (Wrong) End() string { return \"\" }\n",
    );
    let more = [
        bare(
            "a/types.go",
            "import \"example/q\"\n\ntype Client struct{ q.Base }\n\ntype Actual struct{}\n\n\
             var New = func() Actual { return Actual{} }\n\n\
             func (Actual) Make() Right { return Right{} }\n\n\
             func NewClient() Client { return Client{} }\n",
        ),
        bare("a/_ignored.go", "func New() Client { return Client{} }\n"),
        bare(
            "a/use.go",
            "type Right struct{}\n\nfunc (Right) End() string { return \"\" }\n\n\
             func Use() {\n\tc := New()\n\tc.Make().End()\n}\n\n\
             func Red() {\n\td := NewClient()\n\td.Make().End()\n}\n",
        ),
    ];
    let built = vetted(&with(&[q], &more), &[""]);
    all(
        &built,
        &[
            (
                "a/use.go",
                "c.Make().End()",
                Is::Possible(&["Right a/use.go"]),
            ),
            // Red: an ordinary constructor.
            ("a/use.go", "d.Make().End()", Is::Direct("Wrong q/q.go")),
        ],
    );
}

/// (i) A method that only an ignored file declares, `r/_ignored.go`, is no supplier.
fn ignored_supplier(ignored: &str) -> Program {
    let q = (
        "q/q.go",
        "package q\n\ntype Info interface {\n\tMeta()\n\tAccept(error)\n}\n\n\
         type Good struct{}\n\nfunc (Good) Meta()        {}\nfunc (Good) Accept(error) {}\n\n\
         var _ Info = Good{}\n\ntype Base struct{}\n\nfunc (*Base) Open() Info { return nil }\n",
    );
    let r = (
        "r/r.go",
        "package r\n\ntype Decoy struct{}\n\nfunc (Decoy) Meta() {}\n",
    );
    let more = [
        ("r/_ignored.go", format!("package r\n\n{ignored}")),
        file(
            "a/direct.go",
            "func Direct(c *Client) { c.Open().Meta() }\n",
        ),
        file(
            "a/local.go",
            "func Local(c *Client) {\n\tx := c.Open()\n\tx.Meta()\n}\n",
        ),
        file(
            "a/field.go",
            "import \"example/q\"\n\ntype S struct{ i q.Info }\n\n\
             func Field(s *S) {\n\tt := s.i\n\tt.Meta()\n}\n",
        ),
        file(
            "a/written.go",
            "import \"example/q\"\n\nfunc Written(i q.Info) { i.Meta() }\n",
        ),
    ];
    vetted(&with(&[q, r, TYPES], &more), &[""])
}

#[test]
fn a_method_in_an_ignored_file_supplies_no_interface() {
    const GOOD: &[&str] = &["Good q/q.go"];
    let cases: &[(&str, &str, Is)] = &[
        ("a/direct.go", "c.Open().Meta()", Is::Iface(GOOD)),
        ("a/local.go", "x.Meta()", Is::Iface(GOOD)),
        ("a/field.go", "t.Meta()", Is::Iface(GOOD)),
        ("a/written.go", "i.Meta()", Is::Iface(GOOD)),
    ];
    all(&ignored_supplier("func (Decoy) Accept(error) {}\n"), cases);
    // The same when the ignored file has a type with both methods and one that embeds it.
    let full = "type Full struct{}\n\nfunc (Full) Meta()        {}\n\
                func (Full) Accept(error) {}\n\ntype Deep struct{ Full }\n";
    all(&ignored_supplier(full), cases);
}

/// (k) Known limit, not repaired here (#1299): the joint check of builds stops at eight tags.
/// `Decoy` has `Meta` only under eight tags and `Accept(int)` only under others, so no build
/// makes it an implementer; with a ninth tag prism cannot tell and keeps it certain.
fn split_builds(accept_tags: &str) -> Program {
    let q = (
        "q/q.go",
        "package q\n\ntype Info interface {\n\tMeta()\n\tAccept(int)\n}\n\n\
         type Good struct{}\n\nfunc (Good) Meta()      {}\nfunc (Good) Accept(int) {}\n\n\
         type Decoy struct{}\n\ntype Base struct{}\n\nfunc (*Base) Open() Info { return Good{} }\n",
    );
    let meta = (
        "q/meta.go",
        "//go:build a1 && a2 && a3 && a4 && a5 && a6 && a7 && a8\n\npackage q\n\n\
         func (Decoy) Meta() {}\n",
    );
    let accept =
        format!("//go:build {accept_tags}\n\npackage q\n\nfunc (Decoy) Accept(int) {{}}\n");
    let more = [file(
        "a/direct.go",
        "func Direct(c *Client) { c.Open().Meta() }\n",
    )];
    let accept = ("q/accept.go", accept.as_str());
    vetted(&with(&[q, meta, accept, TYPES], &more), &[""])
}

#[test]
fn the_known_limit_of_eight_tags_is_pinned() {
    all(
        &split_builds("!a1 && a9"),
        &[(
            "a/direct.go",
            "c.Open().Meta()",
            Is::Iface(&["Decoy q/meta.go", "Good q/q.go"]),
        )],
    );
    all(
        &split_builds("!a1"),
        &[(
            "a/direct.go",
            "c.Open().Meta()",
            Is::Iface(&["Good q/q.go"]),
        )],
    );
}
