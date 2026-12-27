//! A receiver that is the result of an interface method, where an interface on the way has an
//! embed that its own package does not declare (#1180).
//!
//! What a method of an interface returns is read from one declaration of the method: Go demands
//! that every other one in the method set has the identical type, so an embed that is not read
//! can only hide the method. Who implements an interface needs all of its methods.
//!
//! Each call is compared whole: every target with its grade, the drop reason, and the
//! implementers of the manifest. Every program compiles with `go vet ./...` but where a comment
//! says otherwise, and has a type that must not be a target.

use super::call_answers::{program, reviewed_answer, Program, LINUX, OTHER};
use super::test_support::load_graph;

/// `T` has `Run`; `page.T` below has the same name and method and is no target.
const API: (&str, &str) = (
    "api/api.go",
    "package api\n\ntype T struct{}\n\nfunc (T) Run() {}\n\n\
     type Getter interface {\n\tGet() T\n\tPair() (int, T)\n}\n",
);

const PAGE: (&str, &str) = (
    "page/page.go",
    "package page\n\nimport \"example/api\"\n\ntype Page interface {\n\tapi.Getter\n\tKind()\n}\n\n\
     type T struct{}\n\nfunc (T) Run() {}\n",
);

const T: &str = "T api/api.go";

/// `Page` with `import` and `body` in place of its imports and its methods.
fn page(import: &str, body: &str) -> String {
    PAGE.1
        .replace("import \"example/api\"\n\n", import)
        .replace("\tapi.Getter\n\tKind()\n", body)
}

fn caller(body: &str) -> String {
    format!("package page\n\n{body}")
}

#[track_caller]
fn run_is_the_target(program: &Program, calls: &[&str]) {
    for call in calls {
        program.direct("page/use.go", call, T);
    }
}

#[test]
fn result_of_a_method_of_a_foreign_embed() {
    let user = caller(
        "func chained(x Page) {\n\tx.Get().Run()\n}\n\n\
         func local(x Page) {\n\tw := x.Get()\n\tw.Run()\n}\n\n\
         func second(x Page) {\n\t_, v := x.Pair()\n\tv.Run()\n}\n",
    );
    let built = program(&[API, PAGE, ("page/use.go", &user)]);
    run_is_the_target(&built, &["x.Get().Run()", "w.Run()", "v.Run()"]);
}

/// The result is an interface that embeds one of another package, and only the last selector
/// needs all of its methods. `Decoy` lacks `Name`.
#[test]
fn result_that_is_an_interface_with_a_foreign_embed() {
    const NAMER: (&str, &str) = (
        "api/api.go",
        "package api\n\ntype Namer interface{ Name() string }\n",
    );
    const TYPES: (&str, &str) = (
        "page/types.go",
        "package page\n\ntype Good struct{}\n\nfunc (Good) Name() string { return \"\" }\n\
         func (Good) Kind() string { return \"\" }\n\ntype Decoy struct{}\n\n\
         func (Decoy) Kind() string { return \"\" }\n",
    );
    let interface = "package page\n\nimport \"example/api\"\n\ntype Page interface {\n\
                     \tapi.Namer\n\tKind() string\n}\n";
    let user = caller(
        "type Store interface {\n\tOpen() Page\n\tStart() (Page, error)\n}\n\n\
         type Disk struct{}\n\n\
         func (Disk) Open() Page           { return Good{} }\n\
         func (Disk) Start() (Page, error) { return Good{}, nil }\n\n\
         func chained(s Store) {\n\ts.Open().Name()\n}\n\n\
         func local(s Store) {\n\tz := s.Open()\n\tz.Kind()\n}\n\n\
         func started(s Store) {\n\ty, err := s.Start()\n\tif err == nil {\n\t\ty.Kind()\n\t}\n}\n\n\
         func concrete(d Disk) {\n\td.Open().Name()\n}\n",
    );
    let built = program(&[
        NAMER,
        TYPES,
        ("page/page.go", interface),
        ("page/use.go", &user),
    ]);
    for call in ["s.Open().Name()", "z.Kind()", "y.Kind()", "d.Open().Name()"] {
        built.certain("page/use.go", call, &["Good page/types.go"]);
    }
}

/// `Next` is a method of `Page` itself. `Decoy` lacks `Name`.
#[test]
fn chain_of_results_of_the_interface_itself() {
    let api = (
        "api/api.go",
        "package api\n\ntype Namer interface{ Name() string }\n",
    );
    let interface = "package page\n\nimport \"example/api\"\n\ntype Page interface {\n\
                     \tapi.Namer\n\tNext() (Page, error)\n}\n\n\
                     type Good struct{}\n\nfunc (Good) Name() string         { return \"\" }\n\
                     func (Good) Next() (Page, error) { return nil, nil }\n\n\
                     type Decoy struct{}\n\nfunc (Decoy) Next() (Page, error) { return nil, nil }\n";
    let user =
        caller("func walk(x Page) {\n\ty, _ := x.Next()\n\tz, _ := y.Next()\n\tz.Name()\n}\n");
    let built = program(&[api, ("page/page.go", interface), ("page/use.go", &user)]);
    for call in ["y.Next()", "z.Name()"] {
        built.certain("page/use.go", call, &["Good page/page.go"]);
    }
}

#[test]
fn chain_over_two_packages_with_an_import_alias() {
    let middle = (
        "mid/m.go",
        "package mid\n\nimport wire \"example/api\"\n\ntype Mid interface{ wire.Getter }\n",
    );
    let interface = page("import \"example/mid\"\n\n", "\tmid.Mid\n\tKind()\n");
    let user = caller("func chained(x Page) {\n\tx.Get().Run()\n}\n");
    let built = program(&[
        API,
        middle,
        ("page/page.go", &interface),
        ("page/use.go", &user),
    ]);
    run_is_the_target(&built, &["x.Get().Run()"]);
}

#[test]
fn field_of_a_parameter_and_of_the_own_receiver() {
    let user = caller(
        "type Holder struct{ x Page }\n\n\
         func param(h Holder) {\n\th.x.Get().Run()\n}\n\n\
         func (o *Holder) own() {\n\to.x.Get().Run()\n}\n",
    );
    let built = program(&[API, PAGE, ("page/use.go", &user)]);
    run_is_the_target(&built, &["h.x.Get().Run()", "o.x.Get().Run()"]);
}

/// `c.Getter` through `api`, and written again with `c.Runner` in `b`. `page.Runner` lacks
/// `Stop`.
#[test]
fn one_method_over_two_paths() {
    let c = (
        "c/c.go",
        "package c\n\ntype Runner interface {\n\tRun()\n\tStop()\n}\n\ntype T struct{}\n\n\
         func (T) Run()  {}\nfunc (T) Stop() {}\n\ntype Getter interface{ Get() Runner }\n",
    );
    let api = (
        "api/api.go",
        "package api\n\nimport \"example/c\"\n\ntype Wrap interface{ c.Getter }\n",
    );
    let b = (
        "b/b.go",
        "package b\n\nimport \"example/c\"\n\ntype Own interface{ Get() c.Runner }\n",
    );
    let interface = "package page\n\nimport (\n\t\"example/api\"\n\t\"example/b\"\n)\n\n\
                     type Page interface {\n\tapi.Wrap\n\tb.Own\n}\n\n\
                     type Runner struct{}\n\nfunc (Runner) Run() {}\n";
    let user = caller("func use(x Page) {\n\tx.Get().Run()\n}\n");
    let built = program(&[
        c,
        api,
        b,
        ("page/page.go", interface),
        ("page/use.go", &user),
    ]);
    built.certain("page/use.go", "x.Get().Run()", &["T c/c.go"]);
}

#[test]
fn two_plain_embeds_of_one_foreign_interface() {
    let interface = page(
        "import \"example/api\"\n\n",
        "\tA\n\tB\n}\n\ntype A interface{ api.Getter }\n\ntype B interface {\n\tapi.Getter\n",
    );
    let user = caller("func chained(x Page) {\n\tx.Get().Run()\n}\n");
    let built = program(&[API, ("page/page.go", &interface), ("page/use.go", &user)]);
    run_is_the_target(&built, &["x.Get().Run()"]);
}

#[test]
fn embed_declared_once_per_platform_with_one_result() {
    let types = (
        "api/api.go",
        "package api\n\ntype T struct{}\n\nfunc (T) Run() {}\n",
    );
    let getter = "package api\n\ntype Getter interface{ Get() T }\n";
    let linux = format!("{LINUX}{getter}");
    let other = format!("{OTHER}{getter}");
    let user = caller("func chained(x Page) {\n\tx.Get().Run()\n}\n");
    let built = program(&[
        types,
        ("api/a_linux.go", &linux),
        ("api/a_other.go", &other),
        PAGE,
        ("page/use.go", &user),
    ]);
    run_is_the_target(&built, &["x.Get().Run()"]);
}

/// Each path declares `Get` in a file of its own.
#[test]
fn two_paths_whose_declarations_are_in_different_files() {
    let types = (
        "api/api.go",
        "package api\n\ntype T struct{}\n\nfunc (T) Run() {}\n",
    );
    let a = ("api/a.go", "package api\n\ntype A interface{ Get() T }\n");
    let b = ("api/b.go", "package api\n\ntype B interface{ Get() T }\n");
    let interface = page("import \"example/api\"\n\n", "\tapi.A\n\tapi.B\n");
    let user = caller("func chained(x Page) {\n\tx.Get().Run()\n}\n");
    let built = program(&[
        types,
        a,
        b,
        ("page/page.go", &interface),
        ("page/use.go", &user),
    ]);
    run_is_the_target(&built, &["x.Get().Run()"]);
}

/// `Odd` has a signature that prism does not read; `Get` is declared all the same.
#[test]
fn method_beside_one_whose_signature_is_not_read() {
    let api = (
        "api/api.go",
        "package api\n\ntype T struct{}\n\nfunc (T) Run() {}\n\n\
         type Getter interface {\n\tGet() T\n\tOdd(struct{ X int })\n}\n",
    );
    let interface = page("import \"example/api\"\n\n", "\tapi.Getter\n\tKind()\n");
    let user = caller("func chained(x Page) {\n\tx.Get().Run()\n}\n");
    let built = program(&[api, ("page/page.go", &interface), ("page/use.go", &user)]);
    run_is_the_target(&built, &["x.Get().Run()"]);
}

// An embed that is not read stands beside the method and has nothing to do with it.

#[test]
fn standard_library_embed_beside_the_method() {
    let info = "package page\n\nimport \"io/fs\"\n\ntype Meta struct{}\n\n\
                func (*Meta) Open() {}\n\ntype Info interface {\n\tfs.FileInfo\n\tMeta() *Meta\n}\n\n\
                type Door struct{}\n\nfunc (Door) Open() {}\n";
    let user = caller(
        "func direct(x Info) {\n\tx.Meta().Open()\n}\n\n\
         func local(x Info) {\n\tm := x.Meta()\n\tm.Open()\n}\n",
    );
    let built = program(&[("page/page.go", info), ("page/use.go", &user)]);
    for call in ["x.Meta().Open()", "m.Open()"] {
        built.direct("page/use.go", call, "Meta page/page.go");
    }
}

/// The method is two embeds down, and each level embeds the standard library. The `Meta` of
/// `page` is not the one returned.
#[test]
fn method_behind_two_interfaces_with_standard_library_embeds() {
    let api = (
        "api/api.go",
        "package api\n\nimport \"io\"\n\ntype Meta struct{}\n\nfunc (*Meta) Open() {}\n\n\
         type Info interface {\n\tio.Closer\n\tMeta() *Meta\n}\n\ntype Wide interface{ Info }\n",
    );
    let interface = "package page\n\nimport (\n\t\"fmt\"\n\n\t\"example/api\"\n)\n\n\
                     type Meta struct{}\n\nfunc (*Meta) Open() {}\n\n\
                     type Page interface {\n\tapi.Wide\n\tfmt.Stringer\n}\n";
    let user = caller("func use(x Page) {\n\tx.Meta().Open()\n}\n");
    let built = program(&[api, ("page/page.go", interface), ("page/use.go", &user)]);
    built.direct("page/use.go", "x.Meta().Open()", "Meta api/api.go");
}

#[test]
fn method_that_the_interface_writes_beside_an_unread_embed() {
    let interface = "package page\n\nimport \"fmt\"\n\ntype C struct{}\n\nfunc (C) Run() {}\n\n\
                     type Page interface {\n\tfmt.Stringer\n\tString() string\n\tGet() C\n}\n\n\
                     type Decoy struct{}\n\nfunc (Decoy) Get() C { return C{} }\n";
    let user = caller("func use(x Page) {\n\tx.Get().Run()\n}\n");
    let built = program(&[("page/page.go", interface), ("page/use.go", &user)]);
    built.direct("page/use.go", "x.Get().Run()", "C page/page.go");
}

#[test]
fn method_beside_an_embed_of_io() {
    let interface = "package page\n\nimport \"io\"\n\ntype Info struct{}\n\n\
                     func (Info) Close() error { return nil }\n\n\
                     type File interface {\n\tio.ReadCloser\n\tStat() Info\n}\n";
    let user = caller("func use(x File) {\n\tx.Stat().Close()\n}\n");
    let built = program(&[("page/page.go", interface), ("page/use.go", &user)]);
    built.direct("page/use.go", "x.Stat().Close()", "Info page/page.go");
}

/// Go does not compile this one: no file provides the import.
#[test]
fn method_beside_an_embed_of_an_import_that_no_file_provides() {
    let interface = "package page\n\nimport \"example/gone\"\n\ntype T struct{}\n\n\
                     func (T) Run() {}\n\ntype D struct{}\n\nfunc (D) Run() {}\n\n\
                     type Page interface {\n\tgone.Extra\n\tGet() T\n}\n";
    let user = caller("func use(x Page) {\n\tx.Get().Run()\n}\n");
    let built = program(&[("page/page.go", interface), ("page/use.go", &user)]);
    built.direct("page/use.go", "x.Get().Run()", "T page/page.go");
}

/// Both interfaces have a private `m` of `api` and one of `page`: two methods. The caller means
/// its own.
#[test]
fn private_method_beside_one_of_another_package() {
    let api = (
        "api/api.go",
        "package api\n\ntype A struct{}\n\nfunc (A) Run() {}\n\ntype P interface{ m() A }\n",
    );
    let interface = "package page\n\nimport \"example/api\"\n\ntype B struct{}\n\n\
                     func (B) Run() {}\n\ntype Own interface{ m() B }\n\n\
                     type I interface {\n\tapi.P\n\tOwn\n}\n\n\
                     type J interface {\n\tapi.P\n\tm() B\n}\n";
    let user = caller("func one(x I) {\n\tx.m().Run()\n}\n\nfunc two(y J) {\n\ty.m().Run()\n}\n");
    let built = program(&[api, ("page/page.go", interface), ("page/use.go", &user)]);
    for call in ["x.m().Run()", "y.m().Run()"] {
        built.direct("page/use.go", call, "B page/page.go");
    }
}

/// Go does not compile a cycle: it is passed over like any embed that cannot be read.
#[test]
fn method_beside_a_cycle() {
    let interface = page(
        "import \"example/api\"\n\n",
        "\tapi.Getter\n\tBack\n}\n\ntype Back interface {\n\tPage\n",
    );
    let user = caller("func chained(x Page) {\n\tx.Get().Run()\n}\n");
    let built = program(&[API, ("page/page.go", &interface), ("page/use.go", &user)]);
    run_is_the_target(&built, &["x.Get().Run()"]);
}

// The last selector on an interface needs the whole of it, also where today's reading of the
// selector succeeds: `Hidden` is an empty literal in one build and an alias of `More` in the
// other, and today's reading sees the literal only. `Decoy` lacks `Extra`.

const INFO: (&str, &str) = (
    "api/api.go",
    "package api\n\ntype T struct{}\n\ntype Info interface {\n\tHidden\n\tMeta() T\n}\n\n\
     type More interface{ Extra() }\n\ntype Good struct{}\n\n\
     func (Good) Meta() T { return T{} }\nfunc (Good) Extra()  {}\n\n\
     type Box struct{ Info }\n\ntype Getter interface {\n\tGet() Info\n\tBox() Box\n}\n",
);

const INFO_SPECIAL: (&str, &str) = (
    "api/special.go",
    "//go:build special\n\npackage api\n\ntype Hidden interface{}\n",
);

const INFO_OTHER: (&str, &str) = (
    "api/other.go",
    "//go:build !special\n\npackage api\n\ntype Hidden = More\n\ntype Decoy struct{}\n\n\
     func (Decoy) Meta() T { return T{} }\n",
);

const INFO_PAGE: (&str, &str) = (
    "page/page.go",
    "package page\n\nimport \"example/api\"\n\ntype Page interface{ api.Getter }\n",
);

#[test]
fn last_selector_on_an_interface_that_is_not_whole_has_no_new_recovery() {
    let user = "package page\n\nimport \"example/api\"\n\n\
                func chained(x Page) {\n\tx.Get().Meta()\n}\n\n\
                func local(x Page) {\n\ti := x.Get()\n\ti.Meta()\n}\n\n\
                func boxed(x Page) {\n\tx.Box().Meta()\n}\n\n\
                func written(j api.Info) {\n\tj.Meta()\n}\n";
    let built = program(&[
        INFO,
        INFO_SPECIAL,
        INFO_OTHER,
        INFO_PAGE,
        ("page/use.go", user),
    ]);
    built.dropped("page/use.go", "x.Get().Meta()", "MultiOwnerCollision");
    built.dropped("page/use.go", "i.Meta()", "ExternalReceiver");
    built.dropped("page/use.go", "x.Box().Meta()", "MultiOwnerCollision");
    // The written receiver keeps today's two targets (#1299).
    let written = ["Decoy api/other.go", "Good api/api.go"];
    built.certain("page/use.go", "j.Meta()", &written);
}

/// The first run finds `Info` here, so its two certain targets stay, though `Info` is not
/// whole.
#[test]
fn receiver_that_is_found_today_keeps_its_answer() {
    let user = "package page\n\nimport \"example/api\"\n\n\
                type Store interface{ Open() api.Info }\n\n\
                func use(s Store) {\n\ts.Open().Meta()\n}\n";
    let built = program(&[INFO, INFO_SPECIAL, INFO_OTHER, ("page/use.go", user)]);
    let kept = ["Decoy api/other.go", "Good api/api.go"];
    built.certain("page/use.go", "s.Open().Meta()", &kept);
}

// Controls: the same answers before and after.

/// The result is a struct, and its selector reaches an interface through an embed: nothing is
/// recovered anew there, whether the interface is whole or not.
#[test]
fn selector_through_an_embed_of_a_struct_is_not_recovered_anew() {
    let api = (
        "api/api.go",
        "package api\n\ntype Namer interface{ Name() string }\n\ntype Box struct{ Namer }\n\n\
         type Getter interface{ Box() Box }\n",
    );
    let interface =
        "package page\n\nimport \"example/api\"\n\ntype Page interface{ api.Getter }\n\n\
                     type Good struct{}\n\nfunc (Good) Name() string { return \"\" }\n";
    let user = caller("func use(x Page) {\n\tx.Box().Name()\n}\n");
    let built = program(&[api, ("page/page.go", interface), ("page/use.go", &user)]);
    built.possible("page/use.go", "x.Box().Name()", &["Good page/page.go"]);
}

/// `Info` is a method of `fs.DirEntry` alone.
#[test]
fn method_of_the_unread_embed_alone_keeps_its_answer() {
    let interface = "package page\n\nimport \"io/fs\"\n\ntype T struct{}\n\n\
                     func (T) Size() int64 { return 0 }\n\n\
                     type Page interface {\n\tfs.DirEntry\n\tGet() T\n}\n";
    let user = caller("func use(x Page) {\n\ti, _ := x.Info()\n\ti.Size()\n}\n");
    let built = program(&[("page/page.go", interface), ("page/use.go", &user)]);
    built.dropped("page/use.go", "i.Size()", "ExternalReceiver");
}

#[test]
fn last_selector_on_an_interface_with_an_unread_embed_keeps_its_answer() {
    let interface = "package page\n\nimport \"fmt\"\n\ntype Page interface {\n\
                     \tfmt.Stringer\n\tMeta()\n}\n\ntype Good struct{}\n\n\
                     func (Good) String() string { return \"\" }\nfunc (Good) Meta()         {}\n\n\
                     type Decoy struct{}\n\nfunc (Decoy) String() string { return \"\" }\n";
    let user = caller(
        "type Store interface{ Open() Page }\n\n\
         func local(s Store) {\n\tz := s.Open()\n\tz.Meta()\n}\n\n\
         func chained(s Store) {\n\ts.Open().Meta()\n}\n",
    );
    let built = program(&[("page/page.go", interface), ("page/use.go", &user)]);
    built.dropped("page/use.go", "z.Meta()", "ExternalReceiver");
    built.possible("page/use.go", "s.Open().Meta()", &["Good page/page.go"]);
}

/// `x.Get().Run()` with `files` beside a `Page` that embeds an interface, the package of
/// `page` declaring a `T` of its own: no receiver is found, and the two methods `Run` of the
/// two types `T` stay possible by their name.
#[track_caller]
fn keeps_possible(files: &[(&str, &str)], targets: &[&str]) {
    let user = caller("func use(x Page) {\n\tx.Get().Run()\n}\n");
    let mut all = files.to_vec();
    all.push(("page/use.go", &user));
    program(&all).possible("page/use.go", "x.Get().Run()", targets);
}

const BOTH: [&str; 2] = ["T api/api.go", "T page/page.go"];

/// The same where the methods `Run` are of two types of different names.
#[track_caller]
fn keeps_no_target(files: &[(&str, &str)]) {
    let user = caller("func use(x Page) {\n\tx.Get().Run()\n}\n");
    let mut all = files.to_vec();
    all.push(("page/use.go", &user));
    program(&all).dropped("page/use.go", "x.Get().Run()", "MultiOwnerCollision");
}

#[test]
fn generic_embed_keeps_its_answer() {
    let api = (
        "api/api.go",
        "package api\n\ntype T struct{}\n\nfunc (T) Run() {}\n\n\
         type G[X any] interface{ Get() X }\n",
    );
    let interface = page("import \"example/api\"\n\n", "\tapi.G[api.T]\n\tKind()\n");
    keeps_possible(&[api, ("page/page.go", &interface)], &BOTH);
}

/// Go compiles a type set only as a constraint, so `go vet` rejects this program.
#[test]
fn type_set_embed_keeps_its_answer() {
    let api = (
        "api/api.go",
        "package api\n\ntype T struct{}\n\nfunc (T) Run() {}\n\n\
         type Getter interface {\n\t~int\n\tGet() T\n}\n",
    );
    keeps_possible(&[api, PAGE], &BOTH);
}

/// The interface has another method set on each platform: a conflict, which the second run
/// reads no other way.
#[test]
fn interface_with_two_method_sets_per_platform_keeps_its_answer() {
    let types = (
        "api/api.go",
        "package api\n\ntype T struct{}\n\nfunc (T) Run() {}\n",
    );
    let store = |own: &str| {
        format!("package page\n\nimport \"example/api\"\n\ntype Store interface {{\n\tGet() api.T\n\t{own}()\n}}\n")
    };
    let linux = format!("{LINUX}{}", store("A"));
    let other = format!("{OTHER}{}", store("B"));
    let decoy = (
        "page/types.go",
        "package page\n\ntype T struct{}\n\nfunc (T) Run() {}\n",
    );
    let user = caller("func use(s Store) {\n\ts.Get().Run()\n}\n");
    let built = program(&[
        types,
        ("page/a_linux.go", &linux),
        ("page/a_other.go", &other),
        decoy,
        ("page/use.go", &user),
    ]);
    let both = ["T api/api.go", "T page/types.go"];
    built.possible("page/use.go", "s.Get().Run()", &both);
}

#[test]
fn alias_and_defined_embeds_keep_their_answer() {
    let b = (
        "b/b.go",
        "package b\n\ntype T struct{}\n\nfunc (T) Run() {}\n\ntype Getter interface{ Get() T }\n",
    );
    for declaration in ["type Getter = b.Getter", "type Getter b.Getter"] {
        let api = format!("package api\n\nimport \"example/b\"\n\n{declaration}\n");
        let both = ["T b/b.go", "T page/page.go"];
        keeps_possible(&[b, ("api/api.go", &api), PAGE], &both);
    }
}

#[test]
fn embed_with_two_result_types_per_platform_keeps_its_answer() {
    let types = (
        "api/api.go",
        "package api\n\ntype T struct{}\n\nfunc (T) Run() {}\n\n\
         type U struct{}\n\nfunc (U) Run() {}\n",
    );
    let linux = format!("{LINUX}package api\n\ntype Getter interface{{ Get() T }}\n");
    let other = format!("{OTHER}package api\n\ntype Getter interface{{ Get() U }}\n");
    let files = [
        types,
        ("api/a_linux.go", &linux),
        ("api/a_other.go", &other),
        PAGE,
    ];
    keeps_no_target(&files);
}

#[test]
fn embed_that_is_an_alias_on_another_platform_keeps_its_answer() {
    let types = (
        "api/api.go",
        "package api\n\ntype T struct{}\n\nfunc (T) Run() {}\n",
    );
    let linux = format!("{LINUX}package api\n\ntype Getter interface{{ Get() T }}\n");
    let other =
        format!("{OTHER}package api\n\ntype Getter = Real\n\ntype Real interface{{ Get() T }}\n");
    let files = [
        types,
        ("api/a_linux.go", &linux),
        ("api/a_other.go", &other),
        PAGE,
    ];
    keeps_possible(&files, &BOTH);
}

/// `Mid` embeds `Shared` in one build only; in the other it is another interface, whose `Get`
/// returns `B`. The reading of the whole interface is sure of `A` for both. The results embed an
/// interface of another package, so only the second run finds a receiver.
#[test]
fn embed_that_is_another_type_in_one_build_keeps_its_answer() {
    let types = (
        "api/api.go",
        "package api\n\ntype Runner interface{ Run() }\n",
    );
    let user = "package page\n\nimport \"example/api\"\n\ntype Start interface{ Mid }\n\n\
                type Shared interface{ Get() A }\n\n\
                type A interface {\n\tapi.Runner\n\tInA()\n}\n\n\
                type B interface {\n\tapi.Runner\n\tInB()\n}\n\n\
                type OfA struct{}\n\nfunc (OfA) Run() {}\n\nfunc (OfA) InA() {}\n\n\
                type OfB struct{}\n\nfunc (OfB) Run() {}\n\nfunc (OfB) InB() {}\n\n\
                func use(x Start) {\n\tx.Get().Run()\n}\n";
    let special = "//go:build special\n\npackage page\n\ntype Mid interface{ Shared }\n";
    for other in ["type Mid = Actual", "type Mid Actual"] {
        let other = format!(
            "//go:build !special\n\npackage page\n\n{other}\n\ntype Actual interface{{ Get() B }}\n"
        );
        program(&[
            types,
            ("page/page.go", user),
            ("page/mid_special.go", special),
            ("page/mid_other.go", &other),
        ])
        .dropped("page/page.go", "x.Get().Run()", "MultiOwnerCollision");
    }
}

#[test]
fn error_embed_keeps_the_answer_of_the_last_selector() {
    let interface = "package page\n\ntype Page interface {\n\terror\n\tKind()\n}\n\n\
                     type Good struct{}\n\nfunc (Good) Error() string { return \"\" }\n\
                     func (Good) Kind()         {}\n\ntype Decoy struct{}\n\n\
                     func (Decoy) Kind() {}\n";
    let user = caller(
        "type Store interface{ Open() Page }\n\n\
         func local(s Store) {\n\tz := s.Open()\n\tz.Kind()\n}\n",
    );
    let built = program(&[("page/page.go", interface), ("page/use.go", &user)]);
    built.dropped("page/use.go", "z.Kind()", "ExternalReceiver");
}

/// The method is reached through an embed of a struct, not of an interface.
#[test]
fn struct_that_embeds_the_interface_keeps_its_answer() {
    let user = caller("type S struct{ Page }\n\nfunc use(s S) {\n\ts.Get().Run()\n\ts.Kind()\n}\n");
    let built = program(&[API, PAGE, ("page/use.go", &user)]);
    built.possible("page/use.go", "s.Get().Run()", &BOTH);
    built.dropped("page/use.go", "s.Kind()", "ConcreteReceiverNoSelector");
}

#[test]
fn result_that_is_a_struct_that_embeds_the_interface_keeps_its_answer() {
    let user = caller(
        "type Box struct{ Page }\n\ntype Store interface{ Open() Box }\n\n\
         func use(s Store) {\n\ts.Open().Get().Run()\n\ts.Open().Kind()\n}\n",
    );
    let built = program(&[API, PAGE, ("page/use.go", &user)]);
    built.possible("page/use.go", "s.Open().Get().Run()", &BOTH);
    built.dropped("page/use.go", "s.Open().Kind()", "UnknownName");
}

#[test]
fn reassigned_local_keeps_its_answer() {
    let user = caller("func use(x Page, o T) {\n\tw := o\n\tw = x.Get()\n\tw.Run()\n}\n");
    let interface = PAGE.1.replace("type T struct{}\n\nfunc (T) Run() {}\n", "");
    let api = (
        "api/api.go",
        "package api\n\ntype T struct{}\n\nfunc (T) Run() {}\n\n\
         type Getter interface{ Get() T }\n",
    );
    let other = (
        "page/types.go",
        "package page\n\nimport \"example/api\"\n\ntype T = api.T\n",
    );
    let built = program(&[
        api,
        ("page/page.go", &interface),
        other,
        ("page/use.go", &user),
    ]);
    built.possible("page/use.go", "w.Run()", &["T api/api.go"]);
}

// A review that does not load every file.

const REVIEWED_PAGE: &str =
    "package page\n\nimport (\n\t\"example/api\"\n\t\"example/other\"\n)\n\n\
                             type Page interface {\n\tapi.Getter\n\tother.Thing\n}\n\n\
                             type T struct{}\n\nfunc (T) Run() {}\n\n\
                             func use(x Page) {\n\tx.Get().Run()\n}\n";

#[test]
fn review_of_a_part_of_the_packages() {
    let repo = tempfile::tempdir().unwrap();
    let files = [
        ("go.mod", "module example\n\ngo 1.22\n"),
        API,
        ("api/more.go", "package api\n"),
        ("page/page.go", REVIEWED_PAGE),
        ("page/more.go", "package page\n"),
        (
            "other/thing.go",
            "package other\n\ntype Thing interface{ Tag() }\n",
        ),
        ("other/more.go", "package other\n"),
    ];
    for (path, source) in files {
        let path = repo.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, source).unwrap();
    }
    let ask = ("page/page.go", REVIEWED_PAGE, "x.Get().Run()");
    let full = load_graph(repo.path());
    let certain = super::call_answers::answer(&full, ask.1, ask.0, ask.2);
    assert_eq!(certain.0, [format!("{T} exact")]);

    let optional = ["api/more.go", "page/more.go", "other/more.go"];
    let with = |more: &[&'static str]| {
        let mut files = vec!["page/page.go", "api/api.go", "other/thing.go"];
        files.extend_from_slice(more);
        reviewed_answer(repo.path(), &files, &optional, ask)
    };
    let refused = (vec!["T page/page.go nameonly".to_string()], Vec::new());
    // Not loaded: a second file of the package that declares the method, then one of the
    // package of `Page`.
    assert_eq!(with(&["page/more.go", "other/more.go"]), refused, "api");
    assert_eq!(with(&["api/more.go", "other/more.go"]), refused, "page");
    // Not loaded: a file of a package that only the other embed names. The path through
    // `api.Getter` proves the result.
    assert_eq!(with(&["api/more.go", "page/more.go"]), certain, "other");
    assert_eq!(with(&optional), certain, "all");
}

// Known limits.

/// Go builds `dep` from `./actual`; prism reads the unused `stale` module that calls itself
/// `dep`, and names `B` for the plain call as for the one through the embed. The lookup that
/// every Go reader shares is at fault (#1299).
#[test]
fn known_limit_two_modules_with_one_path() {
    let module = |letter: &str| {
        format!(
            "package api\n\ntype {letter} struct{{}}\n\nfunc ({letter}) Run() {{}}\n\n\
             type Getter interface{{ Get() {letter} }}\n"
        )
    };
    let actual = module("A");
    let stale = module("B");
    let user = "package page\n\nimport \"dep/api\"\n\ntype Page interface{ api.Getter }\n\n\
                func direct(g api.Getter) {\n\tg.Get().Run()\n}\n\n\
                func use(x Page) {\n\tx.Get().Run()\n}\n";
    let built = program(&[
        (
            "go.mod",
            "module example\n\ngo 1.22\n\nrequire dep v1.0.0\n\nreplace dep v1.0.0 => ./actual\n",
        ),
        ("actual/go.mod", "module actual\n\ngo 1.22\n"),
        ("actual/api/api.go", &actual),
        ("stale/go.mod", "module dep\n\ngo 1.22\n"),
        ("stale/api/api.go", &stale),
        ("page/page.go", user),
    ]);
    for call in ["g.Get().Run()", "x.Get().Run()"] {
        built.direct("page/page.go", call, "B stale/api/api.go");
    }
}

/// Every build gives `Page` a `Get`: `X` in one, `Y` in the other. Neither declares it in every
/// build, so neither answers.
#[test]
fn known_limit_method_given_by_another_interface_per_build() {
    let types = (
        "api/api.go",
        "package api\n\ntype T struct{}\n\nfunc (T) Run() {}\n",
    );
    let with = |name: &str| format!("package api\n\ntype {name} interface{{ Get() T }}\n");
    let without = |name: &str| format!("package api\n\ntype {name} interface{{}}\n");
    let special = "//go:build special\n\n";
    let no_special = "//go:build !special\n\n";
    let x_special = format!("{special}{}", with("X"));
    let x_other = format!("{no_special}{}", without("X"));
    let y_special = format!("{special}{}", without("Y"));
    let y_other = format!("{no_special}{}", with("Y"));
    let interface = page("import \"example/api\"\n\n", "\tapi.X\n\tapi.Y\n");
    let files = [
        types,
        ("api/x_special.go", &x_special),
        ("api/x_other.go", &x_other),
        ("api/y_special.go", &y_special),
        ("api/y_other.go", &y_other),
        ("page/page.go", &interface),
    ];
    keeps_possible(&files, &BOTH);
}

/// Two private methods `m` of two packages: a type has both only by embedding one of each, and
/// prism does not match by the name alone.
#[test]
fn known_limit_last_receiver_with_two_private_methods_of_one_name() {
    let api = ("api/api.go", "package api\n\ntype P interface{ m() }\n");
    let b = ("b/b.go", "package b\n\ntype Q interface{ m() }\n");
    let interface = "package page\n\nimport (\n\t\"example/api\"\n\t\"example/b\"\n)\n\n\
                     type Page interface {\n\tapi.P\n\tb.Q\n\tKind()\n}\n\n\
                     type Decoy struct{}\n\nfunc (Decoy) Kind() {}\n";
    let user = caller(
        "type Store interface{ Open() Page }\n\n\
         func local(s Store) {\n\ty := s.Open()\n\ty.Kind()\n}\n",
    );
    let built = program(&[api, b, ("page/page.go", interface), ("page/use.go", &user)]);
    built.dropped("page/use.go", "y.Kind()", "ExternalReceiver");
}
