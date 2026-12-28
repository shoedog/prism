//! Which package variables of Go are not read, and why (#1257): another one in another build,
//! packages that a review loaded only in part, generic and nameless types, variables that hold a
//! function. What is read stands in `package_variable_test.rs`; the programs are those of
//! `element_receiver_test.rs`.

use super::call_answers::{answer, program, reviewed_answer, Program};
use super::element_receiver_test::{write, KEPT, OTHER, OTHER_RUN, Q, SHARED, T_RUN};
use super::grouped_package_var_test::review;
use super::promoted_result_test::{all, vetted, Is};
use super::test_support::load_graph;

const V: &str = "package v\n\nimport \"example/q\"\n\nvar Default = &q.T{}\n";

fn with<'a>(more: &[(&'a str, &'a str)], tags: &[&str]) -> Program {
    let mut files = SHARED.to_vec();
    files.extend_from_slice(more);
    vetted(&files, tags)
}

/// Under the tag `flip` the variable has another type, or its type is another one.
#[test]
fn a_variable_of_one_build_is_refused() {
    let flip = "//go:build flip\n\npackage v\n\nimport \"example/q\"\n\nvar D = &q.T{}\n\n\
                var W *q.T\n\ntype E = q.T\n\nfunc mk() *q.T { return nil }\n";
    let flop = "//go:build !flip\n\npackage v\n\nvar D = &Mine{}\n\nvar W *Mine\n\n\
                type E = Mine\n\nfunc mk() *Mine { return nil }\n";
    let both = "package v\n\ntype Mine struct{}\n\nfunc (*Mine) Run() {}\n\nvar X = &E{}\n\n\
                var Y = mk()\n\nvar Z = &Mine{}\n\nvar Copy = D\n";
    let use_go = "package a\n\nimport \"example/v\"\n\nfunc A() { v.D.Run() }\n\n\
                  func B() { v.W.Run() }\n\nfunc C() { v.X.Run() }\n\nfunc D1() { v.Y.Run() }\n\n\
                  func E() { v.Z.Run() }\n\nfunc F() { v.Copy.Run() }\n";
    // The caller stands in the same build as one of the two.
    let use_flip =
        "//go:build flip\n\npackage a\n\nimport \"example/v\"\n\nfunc G() { v.D.Run() }\n";
    let built = with(
        &[
            ("v/flip.go", flip),
            ("v/flop.go", flop),
            ("v/both.go", both),
            ("a/use.go", use_go),
            ("a/use_flip.go", use_flip),
        ],
        &["", "flip"],
    );
    let refused = [
        "v.D.Run()",
        "v.W.Run()",
        "v.X.Run()",
        "v.Y.Run()",
        "v.Copy.Run()",
    ];
    for call in refused {
        built.dropped("a/use.go", call, "MultiOwnerCollision");
    }
    built.direct("a/use.go", "v.Z.Run()", "Mine v/both.go");
    built.direct("a/use_flip.go", "v.D.Run()", "T q/q.go");
}

/// The own package, with a variable of a system, and one that only tests have.
#[test]
fn a_variable_of_a_system_or_of_a_test_file_is_refused_outside_it() {
    let linux = "package a\n\nimport \"example/q\"\n\nvar sys = &q.T{}\n\nfunc A() { sys.Run() }\n";
    let rest = "//go:build !linux\n\npackage a\n\nvar sys = &Other{}\n";
    let test =
        "package a\n\nimport \"example/q\"\n\nvar tested = &q.T{}\n\nfunc C() { tested.Run() }\n";
    let outside = "package a_test\n\nimport \"example/a\"\n\nvar tested = &a.Other{}\n\n\
                   func D() { tested.Run() }\n\nfunc E() { a.Open.Run() }\n";
    let built = with(
        &[
            ("a/sys_linux.go", linux),
            ("a/sys_rest.go", rest),
            ("a/use.go", "package a\n\nimport \"example/q\"\n\nvar Open = &q.T{}\n\nfunc B() { sys.Run() }\n"),
            ("a/in_test.go", test),
            ("a/out_test.go", outside),
        ],
        &[""],
    );
    built.dropped("a/use.go", "sys.Run()", "MultiOwnerCollision");
    all(
        &built,
        &[
            ("a/sys_linux.go", "sys.Run()", T_RUN),
            ("a/in_test.go", "tested.Run()", T_RUN),
            ("a/out_test.go", "tested.Run()", OTHER_RUN),
            ("a/out_test.go", "a.Open.Run()", T_RUN),
        ],
    );
}

/// A type without a plain name of the repository gives no answer.
#[test]
fn generic_nameless_and_outside_types_give_no_answer() {
    let v = "package v\n\nimport (\n\t\"errors\"\n\t\"example/q\"\n\t\"sync\"\n)\n\n\
             type Gen[E any] struct{ E E }\n\nfunc (*Gen[E]) Run() {}\n\n\
             func gen[E any]() *Gen[E] { return nil }\n\nfunc same[E any](e E) E { return e }\n\n\
             var A Gen[int]\n\nvar B = gen[int]()\n\nvar C = &Gen[int]{}\n\nvar D = same(&q.T{})\n\n\
             var E = struct{ T *q.T }{}\n\nvar F struct{ T *q.T }\n\nvar G sync.Mutex\n\n\
             var H = errors.New(\"\")\n\nvar I = func(t *q.T) *q.T { return t }\n\n\
             var J = map[string]func() *q.T{}\n\nvar K = 1 + 2\n\nvar L = <-make(chan *q.T)\n";
    let calls = [
        "v.A.Run()",
        "v.B.Run()",
        "v.C.Run()",
        "v.D.Run()",
        "v.E.T.Run()",
        "v.F.T.Run()",
        "v.I(nil).Run()",
        "v.J[\"\"]().Run()",
        "v.L.Run()",
    ];
    let bodies: String = calls
        .iter()
        .enumerate()
        .map(|(n, call)| format!("\nfunc F{n}() {{ {call} }}\n"))
        .collect();
    let use_go = format!("package a\n\nimport \"example/v\"\n{bodies}");
    let built = with(&[("v/v.go", v), ("a/use.go", &use_go)], &[""]);
    all(&built, &calls.map(|call| ("a/use.go", call, KEPT)));
}

/// `v.Hook()` calls the function that the variable holds, and is no method call.
#[test]
fn control_a_variable_that_holds_a_function_stays_as_it_is() {
    let v = "package v\n\nimport \"example/q\"\n\nvar Go = func() {}\n\n\
             var Load = func() *q.T { return nil }\n\ntype Fn func()\n\nfunc (Fn) Run() {}\n\n\
             var Named Fn = func() {}\n";
    let use_go = "package a\n\nimport \"example/v\"\n\nfunc A() { v.Go() }\n\n\
                  func B() { v.Load().Run() }\n\nfunc C() { v.Named() }\n";
    let built = with(&[("v/v.go", v), ("a/use.go", use_go)], &[""]);
    let exact = |call| {
        let (targets, _) = built.ask("a/use.go", call);
        targets.iter().any(|target| target.ends_with(" exact"))
    };
    for call in ["v.Go()", "v.Load().Run()", "v.Named()"] {
        assert!(!exact(call), "{call}");
    }
}

/// A function of the package with the name of a built-in one gives its own result.
#[test]
fn a_function_named_new_is_read_by_its_declaration() {
    let v = "package v\n\nimport \"example/q\"\n\nfunc new(int) *q.T { return nil }\n\n\
             func make(int) []*q.T { return nil }\n\nvar A = new(1)\n\nvar B = make(1)\n";
    let use_go = "package a\n\nimport \"example/v\"\n\nfunc A() { v.A.Run() }\n\n\
                  func B() { v.B[0].Run() }\n";
    let built = with(&[("v/v.go", v), ("a/use.go", use_go)], &[""]);
    all(
        &built,
        &[
            ("a/use.go", "v.A.Run()", T_RUN),
            ("a/use.go", "v.B[0].Run()", T_RUN),
        ],
    );
}

/// `go run a/tool.go` compiles that file alone: there `conf` is the import, and `rows` the variable
/// of the file. The variables of the package belong to its other files.
#[test]
fn a_file_that_is_run_alone_beside_the_variable_of_the_package() {
    let vars = "package a\n\nimport \"example/q\"\n\nvar rows = &q.T{}\n\nvar conf = &q.T{}\n\n\
                func A() { rows.Run() }\n";
    let own = "//go:build ignore\n\npackage a\n\nvar rows = &Other{}\n\nfunc B() { rows.Run() }\n";
    let import =
        "//go:build ignore\n\npackage a\n\nimport \"example/conf\"\n\nfunc C() { conf.Run() }\n";
    let built = with(
        &[
            ("conf/conf.go", "package conf\n\nfunc Run() {}\n"),
            ("a/vars.go", vars),
            ("a/own.go", own),
            ("a/import.go", import),
        ],
        &[""],
    );
    built.direct("a/own.go", "rows.Run()", "Other a/other.go");
    built.direct("a/vars.go", "rows.Run()", "T q/q.go");
    let (called, _) = built.ask("a/import.go", "conf.Run()");
    assert!(!called.iter().any(|t| t.contains("q/q.go")), "{called:?}");
}

/// The file of the variable takes the type from a dot import, or cannot be read.
#[test]
fn a_file_that_does_not_say_which_type_is_meant_is_refused() {
    let dot = "package v\n\nimport . \"example/q\"\n\nvar Default = &T{}\n";
    let use_go = "package a\n\nimport \"example/v\"\n\nfunc A() { v.Default.Run() }\n";
    let built = with(&[("v/v.go", dot), ("a/use.go", use_go)], &[""]);
    built.dropped("a/use.go", "v.Default.Run()", "MultiOwnerCollision");
    let mut files = SHARED.to_vec();
    files.extend([("v/v.go", V), ("a/use.go", use_go)]);
    program(&files).direct("a/use.go", "v.Default.Run()", "T q/q.go");
    files.push(("v/broken.go", "package v\n\nvar Broken = = 1\n"));
    let (broken, _) = program(&files).ask("a/use.go", "v.Default.Run()");
    assert_eq!(broken, ["drop MultiOwnerCollision"]);
}

/// A review must have read every file of the package of the variable and of its type.
#[test]
fn a_review_of_a_part_of_a_package_leaves_the_variable_open() {
    let use_go = "package a\n\nimport \"example/v\"\n\nfunc A() { v.Default.Run() }\n";
    let files = [
        ("q/q.go", Q),
        ("q/more.go", "package q\n"),
        ("v/v.go", V),
        ("v/more.go", "package v\n"),
        ("a/other.go", OTHER),
        ("a/use.go", use_go),
    ];
    let root = tempfile::tempdir().unwrap();
    write(root.path(), "module example\n\ngo 1.22\n", &files);
    let optional = ["q/more.go", "v/more.go"];
    let of = |without: &str| {
        let mut reviewed = vec!["a/use.go", "a/other.go", "q/q.go", "v/v.go"];
        reviewed.extend(optional.iter().filter(|file| **file != without));
        let call = ("a/use.go", use_go, "v.Default.Run()");
        reviewed_answer(root.path(), &reviewed, &optional, call).0
    };
    assert_eq!(of(""), ["T q/q.go exact"]);
    for without in optional {
        assert_eq!(of(without), ["drop MultiOwnerCollision"], "{without}");
    }
}

/// The two packages are both named `v`: the import of the file says which one is meant. A local
/// type of the caller with the name of the variable's type hides nothing, but is refused.
#[test]
fn the_variable_is_the_one_of_the_imported_package() {
    let w = "package v\n\ntype T struct{}\n\nfunc (*T) Run() {}\n\nvar Default = &T{}\n";
    let use_v = "package a\n\nimport \"example/v\"\n\nfunc A() { v.Default.Run() }\n";
    let use_w = "package a\n\nimport \"example/w\"\n\nfunc B() { v.Default.Run() }\n";
    let local = "package a\n\nimport \"example/v\"\n\n\
                 func C() {\n\ttype T struct{}\n\t_ = T{}\n\tv.Default.Run()\n}\n";
    let built = with(
        &[
            ("v/v.go", V),
            ("w/w.go", w),
            ("a/use_v.go", use_v),
            ("a/use_w.go", use_w),
            ("a/local.go", local),
        ],
        &[""],
    );
    all(
        &built,
        &[
            ("a/use_v.go", "v.Default.Run()", T_RUN),
            ("a/use_w.go", "v.Default.Run()", Is::Direct("T w/w.go")),
            ("a/local.go", "v.Default.Run()", KEPT),
        ],
    );
}

/// `replace` puts a package `real` behind the path `example.test/dep`. The bare import binds
/// `real`, and `dep` is a variable of the caller's package.
#[test]
fn a_replaced_package_is_not_named_by_its_path() {
    let manifest = "module example.test/app\n\ngo 1.22\n\n\
                    require example.test/dep v0.0.0\n\nreplace example.test/dep => ./fork\n";
    let decl = "package main\n\ntype Right struct{}\n\nfunc (Right) Run() {}\n\n\
                type Client struct{ V Right }\n\nvar dep = Client{}\n";
    let fork = "package real\n\nconst Keep = 0\n\ntype Wrong struct{}\n\n\
                func (Wrong) Run() {}\n\nvar V = Wrong{}\n";
    let run = |alias: &str, package: &str| {
        let root = tempfile::tempdir().unwrap();
        let caller = format!(
            "package main\n\nimport {alias}\"example.test/dep\"\n\n\
             func main() {{\n\t_ = {package}.Keep\n\tdep.V.Run()\n}}\n"
        );
        let decl = if alias.is_empty() {
            decl
        } else {
            "package main\n"
        };
        write(
            root.path(),
            manifest,
            &[
                ("main.go", &caller),
                ("decl.go", decl),
                ("fork/go.mod", "module example.test/fork\n\ngo 1.22\n"),
                ("fork/fork.go", fork),
            ],
        );
        answer(&load_graph(root.path()), &caller, "main.go", "dep.V.Run()").0
    };
    let bare = run("", "real");
    assert!(!bare.iter().any(|t| t.contains("Wrong")), "{bare:?}");
    // Known limit: the package behind a `replace` is not read, as for a call `dep.F()[0].Run()`.
    assert_eq!(run("dep ", "dep"), ["Wrong fork/fork.go nameonly"]);
}

/// `dev` has the module path that the caller requires, and Go takes another copy.
#[test]
fn a_copy_of_the_module_that_go_does_not_take_is_not_certain() {
    let app = "module example.test/app\n\ngo 1.22\n\nrequire example.test/dep v1.0.0\n";
    let to_shipped = format!("{app}\nreplace example.test/dep => ./shipped\n");
    let outside = format!("{app}\nreplace example.test/dep => ../outside\n");
    let renamed = format!("{app}\nreplace example.test/dep => ./dev\n");
    let dep = |ty: &str| {
        format!(
            "package dep\n\ntype {ty} struct{{}}\n\nfunc ({ty}) Run() {{}}\n\ntype Kind = {ty}\n\n\
             func New() {ty} {{ return {ty}{{}} }}\n\nvar Default = {ty}{{}}\n\n\
             var Host = host.{ty}{{}}\n\nfunc NewHost() host.{ty} {{ return host.{ty}{{}} }}\n\n\
             type Box struct{{ F host.{ty} }}\n\n\
             type Plain struct{{}}\n\nfunc (Plain) Run() {{}}\n"
        )
        .replace(
            "package dep\n",
            "package dep\n\nimport \"example.test/app/host\"\n",
        )
    };
    let host = "package host\n\ntype Dev struct{}\n\nfunc (Dev) Run() {}\n\n\
                type Shipped struct{}\n\nfunc (Shipped) Run() {}\n";
    let caller = "package main\n\nimport dep \"example.test/dep\"\n\nvar made = dep.New()\n\n\
                  var lit = dep.Kind{}\n\nvar copied = dep.Default\n\n\
                  var all = []dep.Kind{{}}\n\ntype Alias = dep.Kind\n\nvar alias = Alias{}\n\n\
                  type Outer struct{ dep.Kind }\n\nvar outer = Outer{}\n\n\
                  var hosted = dep.NewHost()\n\nvar box = dep.Box{}\n\nvar plain = dep.Plain{}\n\n\
                  func main() {\n\tdep.Default.Run()\n\tmade.Run()\n\t\
                  lit.Run()\n\tcopied.Run()\n\tall[0].Run()\n\talias.Run()\n\touter.Run()\n\t\
                  dep.Host.Run()\n\thosted.Run()\n\tbox.F.Run()\n\tplain.Run()\n}\n";
    let (dev, shipped) = (dep("Dev"), dep("Shipped"));
    let dev_mod = "module example.test/dep\n\ngo 1.22\n";
    let other_mod = "module example.test/renamed\n\ngo 1.22\n";
    for (what, at, manifest, copy) in [
        ("vendor", "", app, "vendor/example.test/dep/dep.go"),
        ("outside", "", &outside, ""),
        ("renamed", "", &renamed, "vendor/example.test/dep/dep.go"),
        ("absolute", "", app, "vendor/example.test/dep/dep.go"),
        ("below the root", "app/", &to_shipped, "app/shipped/dep.go"),
    ] {
        let root = tempfile::tempdir().unwrap();
        let (main, hosts) = (format!("{at}main.go"), format!("{at}host/host.go"));
        let real = root.path().canonicalize().unwrap();
        let absolute = format!(
            "{app}\nreplace example.test/dep => {}/dev\n",
            real.display()
        );
        let manifest = if what == "absolute" {
            &absolute
        } else {
            manifest
        };
        let mut files = vec![
            (main.as_str(), caller),
            (hosts.as_str(), host),
            (
                "dev/go.mod",
                if ["renamed", "absolute"].contains(&what) {
                    other_mod
                } else {
                    dev_mod
                },
            ),
            ("dev/dep.go", dev.as_str()),
        ];
        if !copy.is_empty() {
            files.push((copy, &shipped));
        }
        let top = if at.is_empty() {
            manifest
        } else {
            files.push(("app/go.mod", manifest));
            files.push((
                "app/shipped/go.mod",
                "module example.test/shipped\n\ngo 1.22\n",
            ));
            "module example.test/top\n\ngo 1.22\n"
        };
        write(root.path(), top, &files);
        let graph = load_graph(&real);
        for call in [
            "dep.Default.Run()",
            "made.Run()",
            "lit.Run()",
            "copied.Run()",
            "all[0].Run()",
            "alias.Run()",
            "outer.Run()",
            "dep.Host.Run()",
            "hosted.Run()",
            "box.F.Run()",
            "plain.Run()",
        ] {
            let targets = answer(&graph, caller, &main, call).0;
            let certain = targets.iter().any(|t| t.ends_with(" exact"));
            assert!(!certain, "{what}: {call} {targets:?}");
        }
    }
}

/// Two modules, one below the other: the variables of a module are certain as long as none of its
/// files imports the other one.
#[test]
fn a_variable_of_a_module_that_leads_out_is_not_certain() {
    let v = "package v\n\ntype T struct{}\n\nfunc (T) Run() {}\n\nvar Default = T{}\n";
    let caller = |module: &str| {
        format!("package main\n\nimport \"{module}/v\"\n\nfunc main() {{\n\tv.Default.Run()\n}}\n")
    };
    let (above, below) = (caller("example.test/app"), caller("example.test/app/sub"));
    let sub = "module example.test/app/sub\n\ngo 1.22\n\nrequire example.test/app v0.0.0\n\n\
               replace example.test/app => ../\n";
    let other = "package other\n\nimport _ \"example.test/app/v\"\n";
    let run = |more: &[(&str, &str)]| {
        let root = tempfile::tempdir().unwrap();
        let mut files = vec![
            ("v/v.go", v),
            ("main.go", above.as_str()),
            ("sub/go.mod", sub),
            ("sub/v/v.go", v),
            ("sub/main.go", below.as_str()),
        ];
        files.extend_from_slice(more);
        write(root.path(), "module example.test/app\n\ngo 1.22\n", &files);
        let graph = load_graph(root.path());
        let ask = |caller: &str, file: &str| answer(&graph, caller, file, "v.Default.Run()").0;
        (ask(&above, "main.go"), ask(&below, "sub/main.go"))
    };
    let (up, down) = run(&[]);
    assert_eq!(up, ["T v/v.go exact"]);
    assert_eq!(down, ["T sub/v/v.go exact"]);
    let (up, down) = run(&[("sub/other/other.go", other)]);
    assert_eq!(up, ["T v/v.go exact"]);
    assert!(!down.iter().any(|t| t.ends_with(" exact")), "{down:?}");
}

/// Known limit: a variable of an interface type has the implementers of the whole repository, as a
/// parameter of that type has, also one in a copy of a module that Go does not take.
#[test]
fn an_interface_variable_has_the_implementers_that_a_parameter_has() {
    let root = tempfile::tempdir().unwrap();
    let app = "module example.test/app\n\ngo 1.22\n\nrequire example.test/bridge v1.0.0\n";
    let caller = "package main\n\nimport \"example.test/bridge\"\n\n\
                  type Runner interface{ Run() }\n\nvar Default Runner = bridge.New()\n\n\
                  func main() {\n\tDefault.Run()\n}\n\nfunc with(r Runner) {\n\tr.Run()\n}\n";
    let state =
        "package state\n\ntype Runner interface{ Run() }\n\nfunc open() Runner { return nil }\n\n\
                 var Default = open()\n";
    let user = "package user\n\nimport \"example.test/app/state\"\n\n\
                func f() { state.Default.Run() }\n";
    let copy = "package dep\n\ntype T struct{}\n\nfunc (T) Run() {}\n";
    let files = [
        ("main.go", caller),
        ("state/state.go", state),
        ("user/user.go", user),
        ("copy/go.mod", "module example.test/dep\n\ngo 1.22\n"),
        ("copy/dep.go", copy),
    ];
    write(root.path(), app, &files);
    let graph = load_graph(root.path());
    for (source, file, call) in [
        (caller, "main.go", "Default.Run()"),
        (caller, "main.go", "r.Run()"),
        (user, "user/user.go", "state.Default.Run()"),
    ] {
        let targets = answer(&graph, source, file, call).0;
        assert_eq!(targets, ["T copy/dep.go exact"], "{call}");
    }
}

/// A path with an escape is not read, so the import can lead anywhere.
#[test]
fn an_import_whose_path_is_not_read_leads_out() {
    let v = "package v\n\ntype T struct{}\n\nfunc (T) Run() {}\n\nvar Default = T{}\n";
    let caller = "package a\n\nimport \"example/v\"\n\nfunc f() { v.Default.Run() }\n";
    for (path, certain) in [("example/v", true), ("example/\\x76", false)] {
        let root = tempfile::tempdir().unwrap();
        let other = format!("package b\n\nimport _ \"{path}\"\n");
        let files = [
            ("v/v.go", v),
            ("a/a.go", caller),
            ("b/b.go", other.as_str()),
        ];
        write(root.path(), "module example\n\ngo 1.22\n", &files);
        let targets = answer(
            &load_graph(root.path()),
            caller,
            "a/a.go",
            "v.Default.Run()",
        )
        .0;
        assert_eq!(
            targets == ["T v/v.go exact"],
            certain,
            "{path}: {targets:?}"
        );
    }
}

/// The import that leads out of the module stands in a file that the call does not name.
#[test]
fn an_import_that_leads_out_is_the_same_cold_cached_and_partial() {
    let root = tempfile::tempdir().unwrap();
    let v = "package v\n\ntype T struct{}\n\nfunc (T) Run() {}\n\nvar Default = T{}\n";
    let caller = "package a\n\nimport \"example/v\"\n\nfunc f() { v.Default.Run() }\n";
    let more = [
        ("v/v.go", v),
        ("a/a.go", caller),
        ("b/b.go", "package b\n"),
        ("dep/go.mod", "module example.test/dep\n\ngo 1.22\n"),
        ("dep/dep.go", "package dep\n"),
    ];
    write(root.path(), "module example\n\ngo 1.22\n", &more);
    let files = ["v/v.go", "a/a.go", "b/b.go", "dep/dep.go"];
    let cache = tempfile::tempdir().unwrap();
    let run = |scoped, cache| review(root.path(), &files, scoped, cache, ("f", "v.Default.Run"));
    let exact = |targets: Vec<String>| targets.iter().any(|t| t.ends_with(" exact"));
    assert!(exact(run(false, Some(cache.path()))));
    for (import, expected) in [("import _ \"example.test/dep\"\n", false), ("", true)] {
        let b = format!("package b\n\n{import}");
        std::fs::write(root.path().join("b/b.go"), b).unwrap();
        for scoped in [false, true] {
            assert_eq!(exact(run(scoped, None)), expected, "cold {import} {scoped}");
        }
        for hit in ["partial", "full"] {
            let stored = exact(run(false, Some(cache.path())));
            assert_eq!(stored, expected, "{hit} hit {import}");
        }
    }
}

/// The grammar misreads a part of the caller's file, and with it the binding of the name. The
/// parameter `v` or `V` must not become the variable of the package or of the dot import.
#[test]
fn a_misread_file_does_not_lose_the_parameter() {
    let vars = "package main\n\ntype Wrong struct{ Sub *Wrong }\n\nfunc (*Wrong) Run() {}\n\n\
                var v = &Wrong{}\n";
    let inner = "package inner\n\ntype Hidden struct{ Sub *Hidden }\n\nfunc (*Hidden) Run() {}\n\n\
                 var V = &Hidden{}\n";
    for tail in [
        "",
        "var (unused = 1)\n",
        "type Holder struct {\n    Callback func() /*\n    */ Right\n}\n",
    ] {
        let caller = format!(
            "package main\n\nimport . \"example/inner\"\n\ntype Right struct{{ Sub *Right }}\n\n\
             func (*Right) Run() {{}}\n\nfunc a(v *Right) {{ v.Sub.Run() }}\n\n\
             func b(V *Right) {{ V.Sub.Run() }}\n\n\
             func main() {{\n\ta(nil)\n\tb(nil)\n\t_ = V\n}}\n\n{tail}"
        );
        let files = [
            ("main.go", caller.as_str()),
            ("vars.go", vars),
            ("inner/inner.go", inner),
        ];
        let built = vetted(&files, &[""]);
        for call in ["v.Sub.Run()", "V.Sub.Run()"] {
            let (targets, _) = built.ask("main.go", call);
            let wrong = targets
                .iter()
                .any(|t| !t.contains("Right") && t.ends_with(" exact"));
            assert!(!wrong, "{tail}: {call} {targets:?}");
        }
    }
}
