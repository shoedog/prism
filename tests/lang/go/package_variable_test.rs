//! A call on a variable or constant of a package (#1257): `v.Default.Run()`, `v.Default.Sub.Go()`,
//! `client.Run()` after `var client = v.New()`.
//!
//! The type is the one that the declaration writes, or the static type of its value, read in the
//! file of the declaration. Programs, names and the way to ask are those of
//! `element_receiver_test.rs`: every program compiles with `go vet ./...`, and `a.Other` has every
//! method that is called. What is not read stands in `package_variable_limits_test.rs`.

use super::element_receiver_test::{answers, KEPT, OTHER_RUN, SHARED, T_RUN};
use super::promoted_result_test::{all, vetted, Is};

const CORE_GO: Is = Is::Direct("Core q/q.go");
const DOERS: Is = Is::Iface(&["Impl q/q.go"]);
const KIND_RUN: Is = Is::Direct("Kind v/kind.go");

/// The variables of a package `v`, whose file has the package `q` under another name.
const V: &str = "package v\n\nimport r \"example/q\"\n\n\
    var Written *r.T\n\nvar Doer r.Doer = r.Impl{}\n\nvar Many, More []*r.T\n\nvar List r.List\n\n\
    func New() *r.T { return nil }\n\nfunc Two() (*r.Core, error) { return nil, nil }\n\n\
    func Doers() r.Doer { return nil }\n\n\
    var (\n\tByCall = New()\n\tByLit = &r.T{}\n\tByValue = r.T{}\n\tByNew = new(r.T)\n)\n\n\
    var Core, Err = Two()\n\nvar First, Second = New(), &r.Core{}\n\nvar Face = Doers()\n\n\
    var Lits = []*r.T{{}}\n\nvar Array = [...]r.T{{}}\n\nvar Made = make(map[string]*r.T)\n\n\
    var Copied = ByCall\n\nvar Pointed = &ByValue\n\nvar Field = ByLit.Sub\n\n\
    var Item = Lits[0]\n\nvar Next = New().Kids[0].Sub\n\n\
    var Asserted = any(nil).(*r.T)\n\nvar Called = func() *r.T { return nil }()\n\n\
    var Conf = &conf{}\n\ntype conf struct{ Main *r.T }\n\nfunc (*conf) Get() *r.T { return nil }\n";

/// A type with constants, and its variables.
const KIND: &str = "package v\n\ntype Kind int\n\nfunc (Kind) Run() {}\n\n\
    const Low Kind = 1\n\nconst (\n\tZero Kind = iota\n\t// One repeats the type.\n\tOne\n\tTwoK\n\n\tPlain = 7\n\tLast = Kind(Plain)\n\tAgain\n)\n\n\
    const Same = Low\n\nvar Conv = Kind(3)\n\ntype Mark int\n\nfunc (Mark) Run() {}\n\n\
    const One1, Two2 = Kind(1), Mark(2)\n";

#[track_caller]
fn with_v(cases: &[(&str, &str, Is)]) {
    let mut files = SHARED.to_vec();
    files.extend([("v/v.go", V), ("v/kind.go", KIND)]);
    let written: Vec<_> = cases
        .iter()
        .enumerate()
        .map(|(at, (body, ..))| {
            let source = format!("package a\n\nimport \"example/v\"\n\n{body}\n");
            (format!("a/case{at}.go"), source)
        })
        .collect();
    files.extend(written.iter().map(|(p, s)| (p.as_str(), s.as_str())));
    let asked: Vec<_> = written
        .iter()
        .zip(cases)
        .map(|((path, _), (_, call, is))| (path.as_str(), *call, *is))
        .collect();
    all(&vetted(&files, &[""]), &asked);
}

#[test]
fn a_variable_of_another_package_has_the_type_of_its_declaration() {
    with_v(&[
        ("func A() { v.Written.Run() }", "v.Written.Run()", T_RUN),
        ("func B() { v.Doer.Do() }", "v.Doer.Do()", DOERS),
        (
            "func C(i int) { v.More[i].Run() }",
            "v.More[i].Run()",
            T_RUN,
        ),
        (
            "func D() {\n\tfor _, t := range v.List {\n\t\tt.Run()\n\t}\n}",
            "t.Run()",
            T_RUN,
        ),
        (
            "func E() { v.Written.Sub.Go() }",
            "v.Written.Sub.Go()",
            CORE_GO,
        ),
        (
            "func F() {\n\tw := v.Written\n\tw.Run()\n}",
            "w.Run()",
            T_RUN,
        ),
        ("func G() { (v.Written).Run() }", "(v.Written).Run()", T_RUN),
        (
            "func H1() { v.Conf.Main.Run() }",
            "v.Conf.Main.Run()",
            T_RUN,
        ),
        (
            "func I() { v.Conf.Get().Run() }",
            "v.Conf.Get().Run()",
            T_RUN,
        ),
        (
            "func J() {\n\tgo func() { v.Written.Run() }()\n}",
            "v.Written.Run()",
            T_RUN,
        ),
    ]);
}

#[test]
fn a_variable_without_a_type_has_the_static_type_of_its_value() {
    with_v(&[
        ("func A() { v.ByCall.Run() }", "v.ByCall.Run()", T_RUN),
        ("func B() { v.ByLit.Run() }", "v.ByLit.Run()", T_RUN),
        ("func C() { v.ByValue.Run() }", "v.ByValue.Run()", T_RUN),
        ("func D() { v.ByNew.Run() }", "v.ByNew.Run()", T_RUN),
        ("func E() { v.Core.Go() }", "v.Core.Go()", CORE_GO),
        ("func F() { v.First.Run() }", "v.First.Run()", T_RUN),
        ("func G() { v.Second.Go() }", "v.Second.Go()", CORE_GO),
        // The value is an interface: every implementer, not the type inside.
        ("func H1() { v.Face.Do() }", "v.Face.Do()", DOERS),
        ("func I() { v.Lits[0].Run() }", "v.Lits[0].Run()", T_RUN),
        ("func J() { v.Array[0].Run() }", "v.Array[0].Run()", T_RUN),
        (
            "func K() { v.Made[\"\"].Run() }",
            "v.Made[\"\"].Run()",
            T_RUN,
        ),
        ("func L() { v.Copied.Run() }", "v.Copied.Run()", T_RUN),
        ("func N() { v.Pointed.Run() }", "v.Pointed.Run()", T_RUN),
        ("func O() { v.Field.Go() }", "v.Field.Go()", CORE_GO),
        ("func P() { v.Item.Run() }", "v.Item.Run()", T_RUN),
        ("func Q1() { v.Next.Go() }", "v.Next.Go()", CORE_GO),
        ("func R() { v.Asserted.Run() }", "v.Asserted.Run()", T_RUN),
        ("func S1() { v.Called.Run() }", "v.Called.Run()", T_RUN),
    ]);
}

#[test]
fn a_constant_has_its_written_or_repeated_type() {
    with_v(&[
        ("func A() { v.Low.Run() }", "v.Low.Run()", KIND_RUN),
        ("func B() { v.Zero.Run() }", "v.Zero.Run()", KIND_RUN),
        ("func C() { v.One.Run() }", "v.One.Run()", KIND_RUN),
        ("func D() { v.TwoK.Run() }", "v.TwoK.Run()", KIND_RUN),
        ("func E() { v.Last.Run() }", "v.Last.Run()", KIND_RUN),
        ("func F() { v.Again.Run() }", "v.Again.Run()", KIND_RUN),
        ("func G() { v.Same.Run() }", "v.Same.Run()", KIND_RUN),
        ("func H1() { v.Conv.Run() }", "v.Conv.Run()", KIND_RUN),
        // Each name has the type of the value at its own position.
        ("func I() { v.One1.Run() }", "v.One1.Run()", KIND_RUN),
        (
            "func J() { v.Two2.Run() }",
            "v.Two2.Run()",
            Is::Direct("Mark v/kind.go"),
        ),
    ]);
}

/// The variable stands in the caller's own package, in the file of the call or in another one.
#[test]
fn a_variable_of_the_own_package_is_typed_by_its_value() {
    let vars = "package a\n\nimport \"example/v\"\n\nvar client = v.New()\n\nvar other = &Other{}\n\n\
                var conf = struct{ n int }{}\n\nvar (\n\talias = v.Copied\n\tcore, _ = v.Two()\n)\n\n\
                type num int\n\nfunc (num) Run() {}\n\nconst (\n\tnone num = iota\n\tsome\n)\n";
    let mut shared = SHARED.to_vec();
    shared.extend([("v/v.go", V), ("v/kind.go", KIND), ("a/vars.go", vars)]);
    answers(
        &shared,
        &[""],
        &[
            ("func A() { client.Run() }", "client.Run()", T_RUN),
            ("func B() { client.Sub.Go() }", "client.Sub.Go()", CORE_GO),
            ("func C() { other.Run() }", "other.Run()", OTHER_RUN),
            ("func D() { alias.Run() }", "alias.Run()", T_RUN),
            ("func E() { core.Go() }", "core.Go()", CORE_GO),
            (
                "func F() { some.Run() }",
                "some.Run()",
                Is::Direct("num a/vars.go"),
            ),
            (
                "var here = &q.T{}\n\nfunc G() { here.Run() }",
                "here.Run()",
                T_RUN,
            ),
            ("func H1() {\n\tc := client\n\tc.Run()\n}", "c.Run()", T_RUN),
            // The value changes, the type does not.
            (
                "var set = &Other{}\n\nfunc I(o *Other) {\n\tset = o\n\tset.Run()\n}",
                "set.Run()",
                OTHER_RUN,
            ),
            (
                "var doer q.Doer = q.Impl{}\n\nfunc J() { doer.Do() }",
                "doer.Do()",
                DOERS,
            ),
        ],
    );
}

/// An alias, a raw string, a package that has another name than its path, a second declaration in
/// a file that Go ignores by its name, and a dot import beside
/// a variable of the own package (open).
#[test]
fn the_import_decides_which_package_the_variable_is_of() {
    let named = "package v\n\nimport \"example/q\"\n\nvar Written *q.Core\n\nvar Run = 1\n";
    let mut files = SHARED.to_vec();
    files.extend([
        ("v/v.go", V),
        ("v/kind.go", KIND),
        (
            "v/_old.go",
            "package v\n\nimport \"example/q\"\n\nvar Written *q.Core\n",
        ),
        ("go-v/v.go", named),
        (
            "a/alias.go",
            "package a\n\nimport w \"example/v\"\n\nfunc A() { w.Written.Run() }\n",
        ),
        (
            "a/raw.go",
            "package a\n\nimport `example/v`\n\nfunc B() { v.Written.Run() }\n",
        ),
        (
            "a/named.go",
            "package a\n\nimport \"example/go-v\"\n\nfunc C() { v.Written.Go() }\n",
        ),
        (
            "a/both.go",
            "package a\n\nimport (\n\tv \"example/go-v\"\n\tw \"example/v\"\n)\n\n\
             func D() { v.Written.Go() }\n\nfunc E() { w.Written.Run() }\n",
        ),
        (
            "a/dot.go",
            "package a\n\nimport . \"example/v\"\n\nfunc F() { lower.Run() }\n\nvar _ = Low\n",
        ),
        (
            "a/lower.go",
            "package a\n\nimport \"example/v\"\n\nvar lower = v.New()\n",
        ),
    ]);
    all(
        &vetted(&files, &[""]),
        &[
            ("a/alias.go", "w.Written.Run()", T_RUN),
            ("a/raw.go", "v.Written.Run()", T_RUN),
            ("a/named.go", "v.Written.Go()", CORE_GO),
            ("a/both.go", "v.Written.Go()", CORE_GO),
            ("a/both.go", "w.Written.Run()", T_RUN),
        ],
    );
    // Known limit: beside a dot import a bare name is not read as one of the own package.
    all(
        &vetted(&files, &[""]),
        &[(
            "a/dot.go",
            "lower.Run()",
            Is::Dropped("MultiOwnerCollision"),
        )],
    );
}

/// The nearer name wins: a parameter or a local, of the package's name or of the variable's.
#[test]
fn control_a_local_name_hides_the_package_and_the_variable() {
    let vars = "package a\n\nimport \"example/v\"\n\ntype holder struct{ Written *Other }\n\n\
                var client = v.New()\n";
    let use_go = "package a\n\nimport \"example/v\"\n\nvar _ = v.Low\n\n\
                  func A(v holder) { v.Written.Run() }\n\n\
                  func B() {\n\tclient := &Other{}\n\tclient.Run()\n}\n\n\
                  func C(client *Other) {\n\tfunc() { client.Sub().Run() }()\n}\n\n\
                  func (o *Other) Sub() *Other { return o }\n";
    let mut files = SHARED.to_vec();
    files.extend([
        ("v/v.go", V),
        ("v/kind.go", KIND),
        ("a/vars.go", vars),
        ("a/use.go", use_go),
    ]);
    all(
        &vetted(&files, &[""]),
        &[
            ("a/use.go", "v.Written.Run()", OTHER_RUN),
            ("a/use.go", "client.Run()", OTHER_RUN),
            ("a/use.go", "client.Sub().Run()", OTHER_RUN),
        ],
    );
}

/// Eight declarations and results are read, not nine. Two variables that name each other, which
/// Go rejects, end there too.
#[test]
fn a_chain_of_variables_ends() {
    let chain: String = (1..=9)
        .map(|n| format!("var v{n} = v{}\n", n - 1))
        .collect();
    let vars = format!("package a\n\nimport \"example/q\"\n\nvar v0 = &q.T{{}}\n\n{chain}");
    let use_go = "package a\n\nfunc A() { v7.Run() }\n\nfunc B() { v8.Run() }\n";
    let mut files = SHARED.to_vec();
    files.extend([("a/vars.go", vars.as_str()), ("a/use.go", use_go)]);
    all(
        &vetted(&files, &[""]),
        &[
            ("a/use.go", "v7.Run()", T_RUN),
            ("a/use.go", "v8.Run()", KEPT),
        ],
    );
    let ring = "package a\n\nvar x = y\n\nvar y = x\n\nfunc A() { x.Run() }\n";
    let mut files = SHARED.to_vec();
    files.push(("a/ring.go", ring));
    super::call_answers::program(&files).dropped("a/ring.go", "x.Run()", "MultiOwnerCollision");
}

/// What follows the variable counts with it: six declarations and two results, not three.
#[test]
fn the_results_after_a_variable_count_with_it() {
    let chain: String = (1..=5)
        .map(|n| format!("var v{n} = v{}\n", n - 1))
        .collect();
    let vars = format!(
        "package a\n\ntype Loop struct{{}}\n\nfunc (*Loop) Next() *Loop {{ return nil }}\n\n\
         func (*Loop) Run() {{}}\n\nvar v0 = &Loop{{}}\n\n{chain}"
    );
    let use_go = "package a\n\nfunc A() { v5.Next().Next().Run() }\n\n\
                  func B() { v5.Next().Next().Next().Run() }\n";
    let mut files = SHARED.to_vec();
    files.extend([("a/vars.go", vars.as_str()), ("a/use.go", use_go)]);
    all(
        &vetted(&files, &[""]),
        &[
            (
                "a/use.go",
                "v5.Next().Next().Run()",
                Is::Direct("Loop a/vars.go"),
            ),
            ("a/use.go", "v5.Next().Next().Next().Run()", KEPT),
        ],
    );
}
