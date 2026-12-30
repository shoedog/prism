//! Programs where the proof has no premise: each call keeps the answer that it has without the
//! rule, compared whole.

use super::super::call_answers::{program, reviewed_answer, vetted, Program};
use super::{built, keeps, proved, with_senders};

/// `keeps` for every call of `use.go`.
#[track_caller]
fn all_keep(program: &Program, rows: &[(&str, &str)]) {
    for (call, expected) in rows {
        keeps(program, "a/use.go", "", call, expected);
    }
}

/// Several types, `nil`, `default` and a switch without a name: the name has the operand's type.
/// The last function is not valid Go: its operand is concrete, and the earlier readers follow it.
#[test]
fn clause_field_multi_default_nil() {
    let source = with_senders(
        "type Box struct{ F Leaf }\n\ntype Wrap struct{ F Rival }\n\ntype I interface{}\n\n\
         func multi(x I) {\n\tswitch v := x.(type) {\n\tcase *Box, *Wrap:\n\
         \t\tv.F.Send(\"1\")\n\tcase nil:\n\t\tv.F.Send(\"2\")\n\tdefault:\n\
         \t\tv.F.Send(\"3\")\n\t}\n}\n\n\
         func concrete(p *Box) {\n\tswitch v := p.(type) {\n\tcase nil:\n\t\tv.F.Send(\"4\")\n\
         \tdefault:\n\t\tv.F.Send(\"5\")\n\tcase *Wrap, nil:\n\t\tv.F.Send(\"6\")\n\t}\n}\n\n\
         func noAlias(v *Box, x I) {\n\tswitch x.(type) {\n\tcase *Wrap:\n\
         \t\tv.F.Send(\"7\")\n\t}\n}\n",
    );
    let built = program(&[("a/use.go", &source)]);
    all_keep(
        &built,
        &[
            ("v.F.Send(\"1\")", "Source Send | drop ExternalReceiver"),
            ("v.F.Send(\"2\")", "Source Send | drop ExternalReceiver"),
            ("v.F.Send(\"3\")", "Source Send | drop ExternalReceiver"),
            (
                "v.F.Send(\"4\")",
                "Source Send | a/use.go:5 FieldTyped Exact",
            ),
            (
                "v.F.Send(\"5\")",
                "Source Send | a/use.go:5 FieldTyped Exact",
            ),
            (
                "v.F.Send(\"6\")",
                "Source Send | a/use.go:5 FieldTyped Exact",
            ),
            (
                "v.F.Send(\"7\")",
                "Source Send | a/use.go:5 FieldTyped Exact",
            ),
        ],
    );
}

/// A local type, or a type parameter, hides the package's `Box` at the clause.
#[test]
fn clause_field_shadowed_type() {
    let source = with_senders(
        "type Box struct{ F Leaf }\n\n\
         func local(x any) {\n\ttype Box struct{ F Rival }\n\tswitch v := x.(type) {\n\
         \tcase *Box:\n\t\tv.F.Send(\"1\")\n\t}\n}\n\n\
         func enclosing(x any) {\n\ttype Box struct{ F Rival }\n\tfunc() {\n\
         \t\tswitch v := x.(type) {\n\t\tcase *Box:\n\t\t\tv.F.Send(\"2\")\n\t\t}\n\t}()\n}\n",
    );
    let built = built(&[("a/use.go", &source)]);
    all_keep(
        &built,
        &[
            ("v.F.Send(\"1\")", "Source Send | drop MultiOwnerCollision"),
            ("v.F.Send(\"2\")", "Source Send | drop MultiOwnerCollision"),
        ],
    );
    // Not valid Go: a type parameter, and a local that hides the clause's qualifier.
    let q = "package q\n\ntype Box struct{ F Leaf }\n\ntype Leaf struct{}\n\n\
        func (Leaf) Send(s string) string { return s }\n";
    let source = format!(
        "package a\n\nimport \"example/q\"\n\ntype Box struct{{ F Leaf }}\n\n{}\n\
         func generic[Box any](x any) {{\n\tswitch v := x.(type) {{\n\tcase *Box:\n\
         \t\tv.F.Send(\"1\")\n\t}}\n}}\n\n\
         func hidden(x any, q int) {{\n\tswitch v := x.(type) {{\n\tcase *q.Box:\n\
         \t\tv.F.Send(\"2\")\n\t}}\n}}\n",
        super::SENDERS
    );
    let built = program(&[("a/use.go", &source), ("q/q.go", q)]);
    all_keep(
        &built,
        &[
            ("v.F.Send(\"1\")", "Source Send | drop MultiOwnerCollision"),
            ("v.F.Send(\"2\")", "Source Send | drop MultiOwnerCollision"),
        ],
    );
}

/// An alias, a generic type, a type of another module or of none, a dot import, an element, a
/// result, a third field, a promoted field, a pointer to a pointer and a defined struct type.
#[test]
fn clause_field_unsupported() {
    let dot = "package dot\n\ntype Dotted struct{ F Leaf }\n\ntype Leaf struct{}\n\n\
        func (Leaf) Send(s string) string { return s }\n";
    let source = "package a\n\nimport (\n\t. \"example/dot\"\n\t\"net/url\"\n)\n\n\
        type Own struct{}\n\nfunc (Own) Send(s string) string { return s }\n\n\
        type Rival struct{}\n\nfunc (Rival) Send(s string) string { return s }\n\n\
        func (Rival) Username() string { return \"\" }\n\n\
        type Box struct {\n\tF  Own\n\tFs []Own\n\tG  Gen[int]\n\tA  AliasOwn\n\tU  *url.Userinfo\n\
        \tW  Wrap\n\tInner\n}\n\n\
        type Aliased struct{ F Own }\n\ntype AliasBox = Aliased\n\ntype AliasOwn = Own\n\ntype Literal = struct{ F Own }\n\n\
        type Defined Box\n\ntype Gen[T any] struct{ F Own }\n\ntype Wrap struct{ B *Deep }\n\n\
        type Deep struct{ F Own }\n\ntype Inner struct{ P Own }\n\n\
        func (b *Box) Get() Own { return b.F }\n\n\
        func use(x any) {\n\tswitch v := x.(type) {\n\tcase *AliasBox:\n\t\tv.F.Send(\"alias\")\n\
        \tcase *Literal:\n\t\tv.F.Send(\"literal\")\n\tcase *Defined:\n\t\tv.F.Send(\"defined\")\n\
        \tcase *Gen[int]:\n\t\tv.F.Send(\"generic\")\n\tcase *Dotted:\n\t\tv.F.Send(\"dot\")\n\
        \tcase *url.URL:\n\t\tv.User.Username()\n\tcase *Box:\n\t\tv.A.Send(\"fieldalias\")\n\
        \t\tv.G.F.Send(\"genericfield\")\n\t\tv.U.Username()\n\t\tv.Fs[0].Send(\"index\")\n\
        \t\tv.Get().Send(\"result\")\n\t\tv.W.B.F.Send(\"third\")\n\t\tv.P.Send(\"promoted\")\n\
        \t\tv.Inner.P.Send(\"written embed\")\n\t}\n}\n";
    let built = built(&[("a/use.go", source), ("dot/dot.go", dot)]);
    all_keep(
        &built,
        &[
            (
                "v.F.Send(\"alias\")",
                "Source Send | drop MultiOwnerCollision",
            ),
            (
                "v.F.Send(\"literal\")",
                "Source Send | drop MultiOwnerCollision",
            ),
            (
                "v.F.Send(\"defined\")",
                "Source Send | drop MultiOwnerCollision",
            ),
            (
                "v.F.Send(\"generic\")",
                "Source Send | drop MultiOwnerCollision",
            ),
            (
                "v.F.Send(\"dot\")",
                "Source Send | drop MultiOwnerCollision",
            ),
            (
                "v.User.Username()",
                "Source Username | a/use.go:16 R6SingleOwner NameOnly",
            ),
            (
                "v.A.Send(\"fieldalias\")",
                "Source Send | drop MultiOwnerCollision",
            ),
            (
                "v.G.F.Send(\"genericfield\")",
                "Source Send | drop MultiOwnerCollision",
            ),
            (
                "v.U.Username()",
                "Source Username | a/use.go:16 R6SingleOwner NameOnly",
            ),
            (
                "v.Fs[0].Send(\"index\")",
                "Source Send | drop MultiOwnerCollision",
            ),
            (
                "v.Get().Send(\"result\")",
                "Source Send | drop MultiOwnerCollision",
            ),
            (
                "v.W.B.F.Send(\"third\")",
                "Source Send | drop MultiOwnerCollision",
            ),
            (
                "v.P.Send(\"promoted\")",
                "Source Send | drop MultiOwnerCollision",
            ),
            (
                "v.Inner.P.Send(\"written embed\")",
                "Source Send | drop MultiOwnerCollision",
            ),
        ],
    );
    // Not valid Go: a pointer to a pointer has no method.
    let source = with_senders(
        "type Box struct{ F **Leaf }\n\nfunc use(x any) {\n\tswitch v := x.(type) {\n\
         \tcase *Box:\n\t\tv.F.Send(\"1\")\n\t}\n}\n",
    );
    let built = program(&[("a/use.go", &source)]);
    all_keep(
        &built,
        &[("v.F.Send(\"1\")", "Source Send | drop MultiOwnerCollision")],
    );
}

/// The field's type is an interface, or takes the method from one, or from an embed, or the name
/// is a field with a function.
#[test]
fn clause_field_terminal_controls() {
    let source = with_senders(
        "type Sender interface{ Send(string) string }\n\ntype WithEmbed struct{ Sender }\n\n\
         type Promoted struct{ Leaf }\n\ntype Valued struct{ Send func(string) string }\n\n\
         type Box struct {\n\tI  Sender\n\tE  WithEmbed\n\tP  Promoted\n\tFn Valued\n}\n\n\
         func use(x any) {\n\tswitch v := x.(type) {\n\tcase *Box:\n\t\tv.I.Send(\"i\")\n\
         \t\tv.E.Send(\"e\")\n\t\tv.P.Send(\"p\")\n\t\tv.Fn.Send(\"fn\")\n\t}\n}\n",
    );
    let built = built(&[("a/use.go", &source)]);
    all_keep(
        &built,
        &[
            ("v.I.Send(\"i\")", "Source Send | drop MultiOwnerCollision"),
            ("v.E.Send(\"e\")", "Source Send | drop MultiOwnerCollision"),
            ("v.P.Send(\"p\")", "Source Send | drop MultiOwnerCollision"),
            (
                "v.Fn.Send(\"fn\")",
                "Source Send | drop MultiOwnerCollision",
            ),
        ],
    );
}

/// A private field and a private method of another package. Not valid Go.
#[test]
fn clause_field_private_names_of_another_package() {
    let q = "package q\n\ntype Box struct {\n\thidden Leaf\n\tF      Leaf\n}\n\n\
        type Leaf struct{}\n\nfunc (Leaf) Send(s string) string { return s }\n\n\
        func (Leaf) send(s string) string { return s }\n";
    let caller = "package a\n\nimport \"example/q\"\n\ntype Rival struct{}\n\n\
        func (Rival) Send(s string) string { return s }\n\nfunc (Rival) send(s string) string { return s }\n\n\
        func use(x any) {\n\tswitch v := x.(type) {\n\tcase *q.Box:\n\t\tv.hidden.Send(\"field\")\n\
        \t\tv.F.send(\"method\")\n\t}\n}\n";
    let built = program(&[("a/use.go", caller), ("q/q.go", q)]);
    all_keep(
        &built,
        &[
            (
                "v.hidden.Send(\"field\")",
                "Source Send | a/use.go:7 R6SingleOwner NameOnly",
            ),
            (
                "v.F.send(\"method\")",
                "Source send | a/use.go:9 R6SingleOwner NameOnly",
            ),
        ],
    );
}

const DROPPED: &str = "Source Send | drop MultiOwnerCollision";
const CALLER: &str = "package a\n\nimport \"example/q\"\n\nfunc use(x any) {\n\
    \tswitch v := x.(type) {\n\tcase *q.Box:\n\t\tv.F.Send(\"1\")\n\t}\n}\n";
const LEAF: &str = "type Leaf struct{}\n\nfunc (Leaf) Send(s string) string { return s }\n";
const RIVAL: &str = "type Rival struct{}\n\nfunc (Rival) Send(s string) string { return s }\n";
const BOX: &str = "type Box struct{ F Leaf }\n";

/// Declarations that differ between builds, that Go ignores, or that only tests have.
#[test]
fn clause_field_build_partition() {
    let types = format!("package q\n\n{LEAF}\n{RIVAL}");
    let linux = format!("//go:build linux\n\npackage q\n\n{BOX}");
    let other = "//go:build !linux\n\npackage q\n\ntype Box struct{ F Rival }\n";
    let built = vetted(
        &[
            ("a/use.go", CALLER),
            ("q/q.go", &types),
            ("q/box_a.go", &linux),
            ("q/box_b.go", other),
        ],
        &["", "linux"],
    );
    keeps(&built, "a/use.go", "", "v.F.Send(\"1\")", DROPPED);

    // The method in one build each.
    let leaf = format!("package q\n\ntype Leaf struct{{}}\n\n{BOX}\n{RIVAL}");
    let linux = "//go:build linux\n\npackage q\n\nfunc (Leaf) Send(s string) string { return s }\n";
    let other =
        "//go:build !linux\n\npackage q\n\nfunc (Leaf) Send(s string) string { return s }\n";
    let built = vetted(
        &[
            ("a/use.go", CALLER),
            ("q/q.go", &leaf),
            ("q/send_a.go", linux),
            ("q/send_b.go", other),
        ],
        &["", "linux"],
    );
    keeps(&built, "a/use.go", "", "v.F.Send(\"1\")", DROPPED);

    // Not valid Go for another package: only an ignored file, or only a test, declares.
    let ignored = format!("package q\n\n{BOX}");
    for (name, extra) in [
        ("q/_box.go", ignored.as_str()),
        ("q/box_test.go", ignored.as_str()),
    ] {
        let built = program(&[("a/use.go", CALLER), ("q/q.go", &types), (name, extra)]);
        keeps(&built, "a/use.go", "", "v.F.Send(\"1\")", DROPPED);
    }

    // The external test package of `q` has a `Box` of its own; the caller's is that of `q`.
    let q = format!("package q\n\n{LEAF}\n{BOX}");
    let external = format!("package q_test\n\n{RIVAL}\ntype Box struct{{ F Rival }}\n");
    let built = vetted(
        &[
            ("a/use.go", CALLER),
            ("q/q.go", &q),
            ("q/x_test.go", &external),
        ],
        &[""],
    );
    proved(&built, "a/use.go", "", "v.F.Send(\"1\")", "q/q.go:5");
}

/// The tag `cgo` can be set while cgo is off; Go then builds the caller and leaves out each file
/// that imports `C`, in any spelling. So a declaration in such a file proves nothing.
#[test]
fn clause_field_declared_beside_cgo() {
    let caller = format!("//go:build cgo\n\n{CALLER}");
    let method = "func (Leaf) Send(s string) string { return s }\n";
    let bare = format!("package q\n\ntype Leaf struct{{}}\n\n{RIVAL}");
    for import in ["import \"C\"", "import `C`", r#"import "\x43""#] {
        let built = program(&[
            ("a/use.go", &caller),
            ("q/q.go", &format!("{bare}\n{BOX}")),
            ("q/send.go", &format!("package q\n\n{import}\n\n{method}")),
        ]);
        keeps(&built, "a/use.go", "", "v.F.Send(\"1\")", DROPPED);
        let built = program(&[
            ("a/use.go", &caller),
            ("q/q.go", &format!("{bare}\n{method}")),
            ("q/box.go", &format!("package q\n\n{import}\n\n{BOX}")),
        ]);
        keeps(&built, "a/use.go", "", "v.F.Send(\"1\")", DROPPED);
    }
    // Any other import leaves the proof as it is.
    let send = format!("package q\n\nimport _ \"strings\"\n\n{method}");
    let built = vetted(
        &[
            ("a/use.go", &caller),
            ("q/q.go", &format!("{bare}\n{BOX}")),
            ("q/send.go", &send),
        ],
        &["cgo"],
    );
    proved(&built, "a/use.go", "", "v.F.Send(\"1\")", "q/send.go:5");
}

/// A type that prism cannot read as Go does: a package with a file that does not parse, an
/// import that the strict facts cannot answer, and a generic type written without its arguments.
#[test]
fn clause_field_unreadable() {
    let caller = |import: &str| {
        format!(
            "package a\n\nimport q \"{import}\"\n\nfunc use(x any) {{\n\tswitch v := x.(type) {{\n\
             \tcase *q.Box:\n\t\tv.F.Send(\"1\")\n\t}}\n}}\n"
        )
    };
    let q = format!("package q\n\n{LEAF}\n{BOX}\n{RIVAL}");

    let built = program(&[
        ("a/use.go", &caller("example/q")),
        ("q/q.go", &q),
        ("q/broken.go", "package q\n\nfunc (\n"),
    ]);
    keeps(&built, "a/use.go", "", "v.F.Send(\"1\")", DROPPED);

    // An unread `go.mod` leaves the import facts without a say. The strict check then refuses a
    // qualified spelling, at the clause and at the field.
    let unread = ("tools/go.mod", "module \"tools\n");
    let built = vetted(
        &[("a/use.go", &caller("example/q")), ("q/q.go", &q), unread],
        &[""],
    );
    keeps(&built, "a/use.go", "", "v.F.Send(\"1\")", DROPPED);
    let local = "package a\n\nimport k \"example/k\"\n\ntype Box struct{ F k.Leaf }\n\n\
        func use(x any) {\n\tswitch v := x.(type) {\n\tcase *Box:\n\t\tv.F.Send(\"1\")\n\t}\n}\n";
    let leaf = format!("package k\n\n{LEAF}\n{RIVAL}");
    let built = vetted(&[("a/use.go", local), ("k/k.go", &leaf), unread], &[""]);
    keeps(&built, "a/use.go", "", "v.F.Send(\"1\")", DROPPED);

    // Not valid Go: neither the clause nor the field gives the type arguments.
    let generic = "package q\n\ntype Leaf[T any] struct{}\n\nfunc (Leaf[T]) Send(s string) {}\n\n\
        type Box struct{ F Leaf }\n";
    let generic = format!("{generic}\n{RIVAL}");
    let clause = format!("package q\n\n{LEAF}\n{RIVAL}\ntype Box[T any] struct{{ F Leaf }}\n");
    for types in [&generic, &clause] {
        let built = program(&[("a/use.go", &caller("example/q")), ("q/q.go", types)]);
        keeps(&built, "a/use.go", "", "v.F.Send(\"1\")", DROPPED);
    }
}

/// The answers of `assert`ed values and of a typed parameter stay as they are.
#[test]
fn clause_field_assertion_controls() {
    let source = with_senders(
        "type Box struct{ F Leaf }\n\n\
         func local(x any) {\n\tf := x.(*Box)\n\tf.F.Send(\"local\")\n}\n\n\
         func two(x any) {\n\tif f, ok := x.(*Box); ok {\n\t\tf.F.Send(\"two\")\n\t}\n}\n\n\
         func direct(x any) { x.(*Box).F.Send(\"direct\") }\n\n\
         func typed(v *Box) { v.F.Send(\"typed\") }\n",
    );
    let built = built(&[("a/use.go", &source)]);
    all_keep(
        &built,
        &[
            (
                "f.F.Send(\"local\")",
                "Source Send | a/use.go:5 FieldTyped Exact",
            ),
            (
                "f.F.Send(\"two\")",
                "Source Send | a/use.go:5 FieldTyped Exact",
            ),
            (
                "x.(*Box).F.Send(\"direct\")",
                "Source Send | drop MultiOwnerCollision",
            ),
            (
                "v.F.Send(\"typed\")",
                "Source Send | a/use.go:5 FieldTyped Exact",
            ),
        ],
    );
}

/// A review that does not load a file of the chain gives no other certain target.
#[test]
fn clause_field_scoped_review() {
    let types = format!("package q\n\n{LEAF}\n{RIVAL}");
    let boxed = "package q\n\ntype Box struct{ F Leaf }\n";
    let root = tempfile::tempdir().unwrap();
    let write = |path: &str, source: &str| {
        let path = root.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, source).unwrap();
    };
    write("go.mod", "module example\n\ngo 1.22\n");
    write("a/use.go", CALLER);
    write("q/q.go", &types);
    write("q/box.go", boxed);
    let all = ["q/q.go", "q/box.go"];
    let call = ("a/use.go", CALLER, "v.F.Send(\"1\")");
    for supplied in [&[][..], &["q/q.go"], &["q/box.go"], &all[..]] {
        let reviewed: Vec<_> = std::iter::once("a/use.go")
            .chain(supplied.iter().copied())
            .collect();
        let (mut targets, listed) = reviewed_answer(root.path(), &reviewed, &all, call);
        targets.retain(|target| target.ends_with(" exact"));
        assert!(listed.is_empty(), "{reviewed:?}");
        let expected: &[&str] = if supplied.len() == 2 {
            &["Leaf q/q.go exact"]
        } else {
            &[]
        };
        assert_eq!(targets, expected, "{reviewed:?}");
    }
}
