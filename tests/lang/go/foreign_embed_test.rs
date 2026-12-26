//! A call on an interface that embeds an interface of another package of the repository (#1180).
//!
//! Each call is compared whole: every target with its grade, the drop reason, and the
//! implementers of the manifest. Every program compiles with `go vet ./...` but where a comment
//! says otherwise, and has a type that lacks one method of the interface.

use super::test_support::{build_go_with_module, load_graph};
use prism::api::{build_context, load_review_inputs, ReviewOptions};
use prism::call_graph::CallGraph;
use prism::navigation::queries;
use prism::resolution::ResolutionConfidence;
use std::collections::BTreeMap;
use std::path::Path;

/// `(path, source)` of each file of one program.
type Files<'a> = &'a [(&'a str, &'a str)];

/// The targets of one call, each as `Type file grade`, then the drop reason.
type Targets = Vec<String>;

struct Program {
    sources: BTreeMap<String, String>,
    graph: CallGraph,
}

fn program(files: Files) -> Program {
    Program {
        sources: files
            .iter()
            .map(|(path, source)| (path.to_string(), source.to_string()))
            .collect(),
        graph: build_go_with_module(files, "example"),
    }
}

/// What prism says of the one call spelled `call` in `file`.
fn answer(graph: &CallGraph, source: &str, file: &str, call: &str) -> (Targets, Vec<String>) {
    let mut spelled = source.match_indices(call);
    let (start, _) = spelled.next().unwrap_or_else(|| panic!("no {call}"));
    assert!(spelled.next().is_none(), "two calls {call} in {file}");
    let end = start + call.len();
    let mut sites = graph.calls.values().flatten().filter(|site| {
        site.caller.file == file && (site.start_byte, site.end_byte) == (start, end)
    });
    let site = sites.next().unwrap_or_else(|| panic!("no site {call}"));
    assert!(sites.next().is_none(), "two sites {call}");
    let outcome = graph.resolve_call_site_full(site);
    let mut targets: Vec<_> = outcome
        .resolved
        .iter()
        .map(|hit| {
            let grade = match hit.confidence {
                ResolutionConfidence::Exact => "exact",
                ResolutionConfidence::NameOnly => "nameonly",
            };
            let owner = graph.method_owners.get(hit.target);
            let owner = owner.map_or("?", String::as_str);
            format!("{owner} {} {grade}", hit.target.file)
        })
        .collect();
    targets.sort();
    targets.extend(outcome.drop.map(|drop| format!("drop {drop:?}")));
    let manifest = queries::interface_dispatch_manifest(graph);
    let listed = manifest["sites"]
        .as_array()
        .expect("manifest sites")
        .iter()
        .filter(|row| row["file"] == file && row["start_byte"] == start && row["end_byte"] == end)
        .flat_map(|row| row["implementers"].as_array().expect("implementers"))
        .map(|name| name.as_str().expect("implementer name").to_string())
        .collect();
    (targets, listed)
}

impl Program {
    fn ask(&self, file: &str, call: &str) -> (Targets, Vec<String>) {
        answer(&self.graph, &self.sources[file], file, call)
    }

    /// The call has exactly the certain targets `expected`, each as `Type file`, and the
    /// manifest names their types.
    #[track_caller]
    fn certain(&self, file: &str, call: &str, expected: &[&str]) {
        let targets: Vec<_> = expected.iter().map(|t| format!("{t} exact")).collect();
        let types: Vec<_> = expected
            .iter()
            .map(|t| t.split_once(' ').expect("type and file").0.to_string())
            .collect();
        assert_eq!(self.ask(file, call), (targets, types), "{call} in {file}");
    }

    /// The call has no target, and the manifest no implementer.
    #[track_caller]
    fn dropped(&self, file: &str, call: &str, reason: &str) {
        let expected = (vec![format!("drop {reason}")], Vec::new());
        assert_eq!(self.ask(file, call), expected, "{call} in {file}");
    }
}

const API: (&str, &str) = (
    "api/api.go",
    "package api\n\ntype Namer interface{ Name() string }\n",
);

/// `Good` has both methods of `Page`; `Decoy` lacks `Name`.
const TYPES: (&str, &str) = (
    "page/types.go",
    "package page\n\ntype Good struct{}\n\nfunc (Good) Name() string { return \"good\" }\n\
     func (Good) Kind() string { return \"good\" }\n\ntype Decoy struct{}\n\n\
     func (Decoy) Kind() string { return \"decoy\" }\n",
);

const PAGE: (&str, &str) = (
    "page/page.go",
    "package page\n\nimport \"example/api\"\n\ntype Page interface {\n\tapi.Namer\n\tKind() string\n}\n\n\
     func Use(x Page) {\n\tx.Name()\n\tx.Kind()\n}\n",
);

const GOOD: &str = "Good page/types.go";

#[track_caller]
fn good_is_the_target(program: &Program, file: &str) {
    for call in ["x.Name()", "x.Kind()"] {
        program.certain(file, call, &[GOOD]);
    }
}

#[test]
fn embed_of_another_package() {
    good_is_the_target(&program(&[API, TYPES, PAGE]), "page/page.go");
}

#[test]
fn embed_through_an_import_alias() {
    let page = PAGE
        .1
        .replace("import \"example/api\"", "import named \"example/api\"")
        .replace("\tapi.Namer", "\tnamed.Namer");
    good_is_the_target(&program(&[API, TYPES, (PAGE.0, &page)]), PAGE.0);
}

#[test]
fn embed_of_a_package_whose_clause_differs_from_its_directory() {
    let page = PAGE.1.replace("\"example/api\"", "\"example/wire/v2\"");
    let api = ("wire/v2/api.go", API.1);
    good_is_the_target(&program(&[api, TYPES, (PAGE.0, &page)]), PAGE.0);
}

#[test]
fn plain_embed_of_an_interface_with_a_foreign_embed() {
    let page = PAGE.1.replace(
        "\tapi.Namer\n\tKind() string\n}\n",
        "\tBase\n\tKind() string\n}\n\ntype Base interface{ api.Namer }\n",
    );
    good_is_the_target(&program(&[API, TYPES, (PAGE.0, &page)]), PAGE.0);
}

#[test]
fn chain_over_two_packages() {
    let middle = (
        "middle/m.go",
        "package middle\n\nimport \"example/api\"\n\ntype Mid interface{ api.Namer }\n",
    );
    let page = PAGE
        .1
        .replace("\"example/api\"", "\"example/middle\"")
        .replace("\tapi.Namer", "\tmiddle.Mid");
    good_is_the_target(&program(&[API, middle, TYPES, (PAGE.0, &page)]), PAGE.0);
}

#[test]
fn receiver_type_of_another_package() {
    let page = PAGE.1.split("func Use").next().unwrap();
    let caller = (
        "use/use.go",
        "package use\n\nimport \"example/page\"\n\nfunc Use(x page.Page) {\n\tx.Name()\n\tx.Kind()\n}\n",
    );
    good_is_the_target(
        &program(&[API, TYPES, (PAGE.0, page), caller]),
        "use/use.go",
    );
}

#[test]
fn implementer_in_the_package_of_the_embed() {
    let api = (
        API.0,
        "package api\n\ntype Namer interface{ Name() string }\n\ntype Far struct{}\n\n\
         func (Far) Name() string { return \"far\" }\nfunc (Far) Kind() string { return \"far\" }\n",
    );
    let types = (
        TYPES.0,
        "package page\n\ntype Decoy struct{}\n\nfunc (Decoy) Kind() string { return \"decoy\" }\n",
    );
    let built = program(&[api, types, PAGE]);
    for call in ["x.Name()", "x.Kind()"] {
        built.certain(PAGE.0, call, &["Far api/api.go"]);
    }
}

/// `Wrap` has `Name` by the embed, so no method of its own runs for that call.
#[test]
fn implementer_that_embeds_the_interface() {
    let wrap = (
        "page/wrap.go",
        "package page\n\nimport \"example/api\"\n\ntype Wrap struct{ api.Namer }\n\n\
         func (Wrap) Kind() string { return \"wrap\" }\n",
    );
    let built = program(&[API, TYPES, PAGE, wrap]);
    built.certain(PAGE.0, "x.Name()", &[GOOD]);
    built.certain(PAGE.0, "x.Kind()", &[GOOD, "Wrap page/wrap.go"]);
}

/// `V` of `api` is another type than `V` of `page`.
#[test]
fn signature_is_read_in_its_own_package() {
    let api = (
        "api/api.go",
        "package api\n\ntype V struct{}\n\ntype Maker interface{ Make(V) *V }\n",
    );
    let page = (
        "page/page.go",
        "package page\n\nimport \"example/api\"\n\ntype V struct{}\n\ntype Page interface {\n\
         \tapi.Maker\n\tKind() string\n}\n\nfunc Use(x Page) {\n\tx.Make(api.V{})\n}\n",
    );
    let types = (
        "page/types.go",
        "package page\n\nimport \"example/api\"\n\ntype Good struct{}\n\n\
         func (Good) Make(api.V) *api.V { return nil }\nfunc (Good) Kind() string  { return \"\" }\n\n\
         type Local struct{}\n\nfunc (Local) Make(V) *V     { return nil }\n\
         func (Local) Kind() string { return \"\" }\n",
    );
    program(&[api, page, types]).certain(page.0, "x.Make(api.V{})", &[GOOD]);
}

#[test]
fn one_method_over_two_paths() {
    let api = (
        "api/api.go",
        "package api\n\ntype V struct{}\n\ntype J interface{ Make(V) }\n",
    );
    let other = (
        "b/b.go",
        "package b\n\nimport \"example/api\"\n\ntype K interface {\n\tMake(api.V)\n\tKind() string\n}\n",
    );
    let page = (
        "page/page.go",
        "package page\n\nimport (\n\t\"example/api\"\n\t\"example/b\"\n)\n\ntype Page interface {\n\
         \tapi.J\n\tb.K\n}\n\nfunc Use(x Page) {\n\tx.Make(api.V{})\n}\n",
    );
    let types = (
        "page/types.go",
        "package page\n\nimport \"example/api\"\n\ntype Good struct{}\n\n\
         func (Good) Make(api.V)     {}\nfunc (Good) Kind() string { return \"\" }\n\n\
         type Decoy struct{}\n\nfunc (Decoy) Make(api.V) {}\n",
    );
    program(&[api, other, page, types]).certain(page.0, "x.Make(api.V{})", &[GOOD]);
}

const LINUX: &str = "//go:build linux\n\n";
const OTHER: &str = "//go:build !linux\n\n";

#[test]
fn embed_declared_once_per_platform() {
    let linux = format!("{LINUX}{}", API.1);
    let other = format!("{OTHER}{}", API.1);
    let built = program(&[
        ("api/a_linux.go", &linux),
        ("api/a_other.go", &other),
        TYPES,
        PAGE,
    ]);
    good_is_the_target(&built, PAGE.0);
}

#[test]
fn plain_name_of_the_embedded_package_declared_once_per_platform() {
    let leaf = "package api\n\ntype Leaf interface{ Name() string }\n";
    let linux = format!("{LINUX}{leaf}");
    let other = format!("{OTHER}{leaf}");
    let built = program(&[
        (
            "api/api.go",
            "package api\n\ntype Namer interface{ Leaf }\n",
        ),
        ("api/leaf_linux.go", &linux),
        ("api/leaf_other.go", &other),
        TYPES,
        PAGE,
    ]);
    good_is_the_target(&built, PAGE.0);
}

const REPLACED: &str =
    "module example\n\ngo 1.22\n\nrequire other v0.0.0\n\nreplace other => ./other\n";

#[test]
fn embed_of_a_module_replaced_with_its_own_path() {
    let page = PAGE.1.replace("\"example/api\"", "\"other/api\"");
    let built = program(&[
        ("go.mod", REPLACED),
        ("other/go.mod", "module other\n\ngo 1.22\n"),
        ("other/api/api.go", API.1),
        TYPES,
        (PAGE.0, &page),
    ]);
    good_is_the_target(&built, PAGE.0);
}

#[test]
fn field_of_a_parameter_and_of_the_own_receiver() {
    let holder = (
        "page/holder.go",
        "package page\n\ntype Holder struct{ x Page }\n\nfunc Param(h Holder) {\n\th.x.Kind()\n}\n\n\
         func (o *Holder) Own() {\n\to.x.Kind()\n}\n",
    );
    let built = program(&[API, TYPES, PAGE, holder]);
    for call in ["h.x.Kind()", "o.x.Kind()"] {
        built.certain(holder.0, call, &[GOOD]);
    }
}

#[test]
fn call_on_an_asserted_value() {
    let caller = (
        "page/assert.go",
        "package page\n\nfunc Direct(v any) {\n\tv.(Page).Name()\n}\n\n\
         func Local(v any) {\n\ty, ok := v.(Page)\n\tif ok {\n\t\ty.Kind()\n\t}\n}\n",
    );
    let built = program(&[API, TYPES, PAGE, caller]);
    for call in ["v.(Page).Name()", "y.Kind()"] {
        built.certain(caller.0, call, &[GOOD]);
    }
}

/// As in vitess' `vtadmin`: a private method of the embedded interface is that of its own
/// package, and a type of another package has it only by an embed.
#[test]
fn private_method_of_the_embedded_package() {
    let api = (
        "api/api.go",
        "package api\n\ntype Server interface {\n\tGet() string\n\tmust()\n}\n\n\
         type Unimplemented struct{}\n\nfunc (Unimplemented) Get() string { return \"\" }\n\
         func (Unimplemented) must()       {}\n",
    );
    let page = (
        "page/page.go",
        "package page\n\nimport \"example/api\"\n\ntype API interface {\n\tapi.Server\n\tDyn()\n}\n\n\
         func Use(x API) {\n\tx.Get()\n\tx.Dyn()\n}\n",
    );
    let types = (
        "page/types.go",
        "package page\n\nimport \"example/api\"\n\ntype Good struct{ api.Unimplemented }\n\n\
         func (*Good) Get() string { return \"\" }\nfunc (*Good) Dyn()        {}\n\n\
         type Local struct{}\n\nfunc (Local) Get() string { return \"\" }\n\
         func (Local) Dyn()        {}\nfunc (Local) must()       {}\n",
    );
    let built = program(&[api, page, types]);
    for call in ["x.Get()", "x.Dyn()"] {
        built.certain(page.0, call, &[GOOD]);
    }
}

// Controls: the same answers before and after.

/// `Page` with `embed` in place of `api.Namer` and `import` in place of the import of `api`.
fn page_embedding(import: &str, embed: &str) -> String {
    PAGE.1
        .replace("import \"example/api\"\n\n", import)
        .replace("\tapi.Namer\n", &format!("\t{embed}\n"))
}

#[track_caller]
fn stays_unread(program: &Program) {
    for call in ["x.Name()", "x.Kind()"] {
        program.dropped(PAGE.0, call, "ExternalReceiver");
    }
}

#[test]
fn standard_library_embed_stays_unread() {
    let page = page_embedding("import \"net/http\"\n\n", "http.Flusher");
    let page = page.replace("x.Name()", "x.Flush()");
    let built = program(&[TYPES, (PAGE.0, &page)]);
    for call in ["x.Flush()", "x.Kind()"] {
        built.dropped(PAGE.0, call, "ExternalReceiver");
    }
}

/// Go does not compile this one: no file provides the import.
#[test]
fn import_that_no_file_provides_stays_unread() {
    let page = page_embedding("import \"example/gone\"\n\n", "gone.Namer");
    stays_unread(&program(&[API, TYPES, (PAGE.0, &page)]));
}

#[test]
fn generic_embed_stays_unread() {
    let api = (
        API.0,
        "package api\n\ntype Namer[T any] interface{ Name() T }\n",
    );
    let page = page_embedding("import \"example/api\"\n\n", "api.Namer[string]");
    stays_unread(&program(&[api, TYPES, (PAGE.0, &page)]));
}

/// Go compiles a type set only as a constraint, so `go vet` rejects this program.
#[test]
fn type_set_below_the_embed_stays_unread() {
    let api = (
        API.0,
        "package api\n\ntype A struct{}\ntype B struct{}\n\ntype Set interface{ A | B }\n\n\
         type Namer interface {\n\tSet\n\tName() string\n}\n",
    );
    stays_unread(&program(&[api, TYPES, PAGE]));
}

#[test]
fn embed_that_differs_per_platform_stays_unread() {
    let linux = format!("{LINUX}{}", API.1);
    let other =
        format!("{OTHER}package api\n\ntype Namer interface {{\n\tName() string\n\tExtra()\n}}\n");
    stays_unread(&program(&[
        ("api/a_linux.go", &linux),
        ("api/a_other.go", &other),
        TYPES,
        PAGE,
    ]));
}

#[test]
fn embed_that_is_an_alias_on_another_platform_stays_unread() {
    let linux = format!("{LINUX}{}", API.1);
    let other = format!(
        "{OTHER}package api\n\ntype Namer = Real\n\ntype Real interface{{ Name() string }}\n"
    );
    stays_unread(&program(&[
        ("api/a_linux.go", &linux),
        ("api/a_other.go", &other),
        TYPES,
        PAGE,
    ]));
}

#[test]
fn alias_and_defined_embeds_stay_unread() {
    let real = (
        "b/b.go",
        "package b\n\ntype Namer interface{ Name() string }\n",
    );
    for declaration in ["type Namer = b.Namer", "type Namer b.Namer"] {
        let api = format!("package api\n\nimport \"example/b\"\n\n{declaration}\n");
        stays_unread(&program(&[real, (API.0, &api), TYPES, PAGE]));
    }
}

/// An alias of an interface literal names the literal's own methods, and prism lists it with
/// the declarations.
#[test]
fn alias_of_an_interface_literal_is_read() {
    let api = (
        API.0,
        "package api\n\ntype Namer = interface{ Name() string }\n",
    );
    good_is_the_target(&program(&[api, TYPES, PAGE]), PAGE.0);
}

/// Go does not read `_draft.go`: `Local` is an alias, and `Page` asks for `Seal` too.
#[test]
fn declaration_in_a_file_that_go_ignores_does_not_count() {
    let page = page_embedding("import \"example/api\"\n\n", "api.Namer\n\tLocal")
        + "\ntype Local = Sealed\n\ntype Sealed interface{ Seal() }\n";
    let draft = ("page/_draft.go", "package page\n\ntype Local interface{}\n");
    stays_unread(&program(&[API, TYPES, (PAGE.0, &page), draft]));
}

#[test]
fn error_embed_stays_unread() {
    let page = PAGE.1.replace("\tapi.Namer\n", "\terror\n\tapi.Namer\n");
    stays_unread(&program(&[API, TYPES, (PAGE.0, &page)]));
}

/// No type of one package has both, and prism does not match by the name alone.
#[test]
fn two_private_methods_of_one_name_stay_unread() {
    let api = (
        API.0,
        "package api\n\ntype Namer interface {\n\tName() string\n\tm()\n}\n",
    );
    let other = ("b/b.go", "package b\n\ntype Other interface{ m() }\n");
    let page = page_embedding(
        "import (\n\t\"example/api\"\n\t\"example/b\"\n)\n\n",
        "api.Namer\n\tb.Other",
    );
    stays_unread(&program(&[api, other, TYPES, (PAGE.0, &page)]));
}

/// Go does not compile a cycle.
#[test]
fn cycle_stays_unread() {
    let page = PAGE.1.replace(
        "\tapi.Namer\n\tKind() string\n}\n",
        "\tapi.Namer\n\tBack\n\tKind() string\n}\n\ntype Back interface{ Page }\n",
    );
    stays_unread(&program(&[API, TYPES, (PAGE.0, &page)]));
}

#[test]
fn module_replaced_with_another_path_stays_unread() {
    let page = PAGE.1.replace("\"example/api\"", "\"other/api\"");
    stays_unread(&program(&[
        ("go.mod", REPLACED),
        ("other/go.mod", "module moved/elsewhere\n\ngo 1.22\n"),
        ("other/api/api.go", API.1),
        TYPES,
        (PAGE.0, &page),
    ]));
}

#[test]
fn implementer_only_in_a_test_file_of_another_package() {
    let types = (
        "impl/impl_test.go",
        "package impl\n\ntype Good struct{}\n\nfunc (Good) Name() string { return \"\" }\n\
         func (Good) Kind() string { return \"\" }\n",
    );
    let doc = ("impl/impl.go", "package impl\n");
    let decoy = (
        TYPES.0,
        "package page\n\ntype Decoy struct{}\n\nfunc (Decoy) Kind() string { return \"decoy\" }\n",
    );
    stays_unread(&program(&[API, types, doc, decoy, PAGE]));
}

#[test]
fn struct_that_embeds_the_interface_keeps_its_answer() {
    let holder = (
        "page/holder.go",
        "package page\n\ntype S struct{ Page }\n\nfunc Call(s S) {\n\ts.Name()\n}\n",
    );
    program(&[API, TYPES, PAGE, holder]).dropped(
        holder.0,
        "s.Name()",
        "ConcreteReceiverNoSelector",
    );
}

/// The result of a method of such an interface is not typed yet.
#[test]
fn result_of_a_method_of_the_embed_keeps_its_answer() {
    let api = (
        "api/api.go",
        "package api\n\ntype Runner interface{ Run() }\n\ntype Getter interface{ Get() Runner }\n",
    );
    let page = (
        "page/page.go",
        "package page\n\nimport \"example/api\"\n\ntype Page interface{ api.Getter }\n\n\
         func Use(x Page) {\n\tx.Get().Run()\n}\n",
    );
    let types = (
        "page/types.go",
        "package page\n\nimport \"example/api\"\n\ntype Good struct{}\n\n\
         func (Good) Get() api.Runner { return T{} }\n\ntype T struct{}\n\nfunc (T) Run() {}\n\n\
         type Decoy struct{}\n\nfunc (Decoy) Run() {}\n",
    );
    program(&[api, page, types]).dropped(page.0, "x.Get().Run()", "MultiOwnerCollision");
}

/// A receiver from the result of a plain function has targets. One from the result of a method is
/// read by another reader (`go_method_result_signatures`), which gives such an interface up.
#[test]
fn result_of_a_function_has_targets_and_of_a_method_not_yet() {
    let user = (
        "page/use.go",
        "package page\n\ntype Store interface{ Open() Page }\n\nfunc Make() Page { return Good{} }\n\n\
         func function() {\n\ty := Make()\n\ty.Name()\n}\n\n\
         func method(s Store) {\n\tz := s.Open()\n\tz.Name()\n}\n",
    );
    let program = program(&[API, TYPES, PAGE, user]);
    program.certain(user.0, "y.Name()", &[GOOD]);
    program.dropped(user.0, "z.Name()", "ExternalReceiver");
}

// A package of the walk that declares a type with a predeclared name.

const CHECKS: (&str, &str) = (
    "api/api.go",
    "package api\n\ntype J interface {\n\tCheck(string)\n\tRun() int\n}\n",
);

const CHECKED: (&str, &str) = (
    "page/types.go",
    "package page\n\ntype Good struct{}\n\nfunc (Good) Check(string) {}\n\
     func (Good) Run() int      { return 1 }\n\ntype Decoy struct{}\n\n\
     func (Decoy) Run() int { return 2 }\n",
);

const EMBEDS_J: (&str, &str) = (
    "page/page.go",
    "package page\n\nimport \"example/api\"\n\ntype Page interface{ api.J }\n\n\
     func Use(x Page) {\n\tx.Run()\n}\n",
);

/// In the build with the tag `special`, `Check(string)` of `api` is `Check(int)`.
const SPECIAL: &str = "//go:build special\n\n";

#[test]
fn shadowed_builtin_in_a_tagged_file_of_the_embedded_package() {
    let shadow = format!("{SPECIAL}package api\n\ntype string = int\n");
    let built = program(&[CHECKS, ("api/shadow.go", &shadow), CHECKED, EMBEDS_J]);
    built.dropped(EMBEDS_J.0, "x.Run()", "ExternalReceiver");
}

#[test]
fn shadowed_builtin_in_a_test_file_of_the_embedded_package() {
    let shadow = ("api/export_test.go", "package api\n\ntype string = int\n");
    let caller = (
        "api/use_test.go",
        "package api_test\n\nimport \"example/api\"\n\ntype Page interface{ api.J }\n\n\
         type Good struct{}\n\nfunc (Good) Check(int) {}\nfunc (Good) Run() int { return 1 }\n\n\
         type Decoy struct{}\n\nfunc (Decoy) Run() int { return 2 }\n\n\
         func Use(x Page) {\n\tx.Run()\n}\n",
    );
    let built = program(&[CHECKS, shadow, caller]);
    built.dropped(caller.0, "x.Run()", "ExternalReceiver");
}

#[test]
fn shadowed_builtin_in_the_package_of_the_outer_interface() {
    let shadow = format!("{SPECIAL}package page\n\ntype string = int\n");
    let built = program(&[CHECKS, ("page/shadow.go", &shadow), CHECKED, EMBEDS_J]);
    built.dropped(EMBEDS_J.0, "x.Run()", "ExternalReceiver");
}

// Known limits.

/// Go builds with the `vendor` copy of `api`, which prism does not read: prism names `OfB`,
/// Go runs `OfA`, for `api.J` itself and for an interface that embeds it.
#[test]
fn known_limit_vendor_beside_replace() {
    let types = (
        "page/types.go",
        "package page\n\ntype OfA struct{}\n\nfunc (OfA) Run() {}\nfunc (OfA) A()   {}\n\n\
         type OfB struct{}\n\nfunc (OfB) Run() {}\nfunc (OfB) B()   {}\n",
    );
    let page = (
        "page/page.go",
        "package page\n\nimport \"other/api\"\n\ntype Page interface{ api.J }\n\n\
         func Direct(j api.J) {\n\tj.Run()\n}\n\nfunc Use(x Page) {\n\tx.Run()\n}\n",
    );
    let built = program(&[
        ("go.mod", REPLACED),
        ("other/go.mod", "module other\n\ngo 1.22\n"),
        (
            "other/api/api.go",
            "package api\n\ntype J interface {\n\tRun()\n\tB()\n}\n",
        ),
        (
            "vendor/modules.txt",
            "# other v0.0.0 => ./other\n## explicit; go 1.22\nother/api\n# other => ./other\n",
        ),
        (
            "vendor/other/api/api.go",
            "package api\n\ntype J interface {\n\tRun()\n\tA()\n}\n",
        ),
        types,
        page,
    ]);
    built.certain(page.0, "j.Run()", &["OfB page/types.go"]);
    built.certain(page.0, "x.Run()", &["OfB page/types.go"]);
}

/// Every build gives `J` the methods `A` and `B`, by declarations that pair up per platform.
#[test]
fn known_limit_correlated_builds() {
    let j =
        |method: &str| format!("package api\n\ntype J interface {{\n\tLeaf\n\t{method}()\n}}\n");
    let leaf = |method: &str| format!("package api\n\ntype Leaf interface{{ {method}() }}\n");
    let page = (
        "page/page.go",
        "package page\n\nimport \"example/api\"\n\ntype Page interface{ api.J }\n\n\
         func Use(x Page) {\n\tx.A()\n}\n",
    );
    let types = (
        "page/types.go",
        "package page\n\ntype Good struct{}\n\nfunc (Good) A() {}\nfunc (Good) B() {}\n\n\
         type Decoy struct{}\n\nfunc (Decoy) A() {}\n",
    );
    let files = [
        ("api/j_linux.go", format!("{LINUX}{}", j("B"))),
        ("api/j_other.go", format!("{OTHER}{}", j("A"))),
        ("api/leaf_linux.go", format!("{LINUX}{}", leaf("A"))),
        ("api/leaf_other.go", format!("{OTHER}{}", leaf("B"))),
    ];
    let mut all: Vec<_> = files.iter().map(|(p, s)| (*p, s.as_str())).collect();
    all.extend([page, types]);
    program(&all).dropped(page.0, "x.A()", "ExternalReceiver");
}

/// The external test of a package sees its `export_test.go`; prism does not.
#[test]
fn known_limit_interface_of_an_export_test_file() {
    let built = program(&[
        ("api/api.go", "package api\n"),
        (
            "api/export_test.go",
            "package api\n\ntype Namer interface{ Name() string }\n",
        ),
        (
            "api/use_test.go",
            "package api_test\n\nimport \"example/api\"\n\ntype Page interface {\n\
             \tapi.Namer\n\tKind() string\n}\n\ntype Good struct{}\n\n\
             func (Good) Name() string { return \"\" }\nfunc (Good) Kind() string { return \"\" }\n\n\
             type Decoy struct{}\n\nfunc (Decoy) Kind() string { return \"\" }\n\n\
             func Use(x Page) {\n\tx.Kind()\n}\n",
        ),
    ]);
    built.dropped("api/use_test.go", "x.Kind()", "ExternalReceiver");
}

// A review that does not load every file.

/// The answers of `x.Name()` in a review that loads `reviewed` of the files.
fn reviewed_answer(root: &Path, reviewed: &[&str]) -> (Targets, Vec<String>) {
    let changed: Vec<_> = reviewed
        .iter()
        .map(|file| {
            serde_json::json!({"file_path": file, "modify_type": "Modified", "diff_lines": [1]})
        })
        .collect();
    let diff = serde_json::json!({ "files": changed }).to_string();
    let mut options = ReviewOptions::new(root);
    options.no_cache = true;
    let inputs = load_review_inputs(&options, &diff).unwrap();
    for file in ["api/more.go", "page/more.go", "other/more.go"] {
        let loaded = inputs.sources.contains_key(file);
        assert_eq!(loaded, reviewed.contains(&file), "{file} loaded");
    }
    let built = build_context(&inputs, &options).unwrap();
    answer(&built.ctx.cpg.call_graph, PAGE.1, PAGE.0, "x.Name()")
}

#[test]
fn review_of_a_part_of_the_packages_of_the_walk_refuses() {
    let repo = tempfile::tempdir().unwrap();
    let files = [
        ("go.mod", "module example\n\ngo 1.22\n"),
        API,
        TYPES,
        PAGE,
        ("api/more.go", "package api\n"),
        ("page/more.go", "package page\n"),
        ("other/more.go", "package other\n"),
    ];
    for (path, source) in files {
        let path = repo.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, source).unwrap();
    }
    let full = load_graph(repo.path());
    let certain = answer(&full, PAGE.1, PAGE.0, "x.Name()");
    assert_eq!(certain.0, [format!("{GOOD} exact")]);

    let loaded = [PAGE.0, TYPES.0, API.0];
    let with = |more: &[&'static str]| {
        let mut files = loaded.to_vec();
        files.extend_from_slice(more);
        reviewed_answer(repo.path(), &files)
    };
    let refused = (vec!["drop ExternalReceiver".to_string()], Vec::new());
    // Not loaded: a second file of `api`; a second file of the package of `Page`.
    assert_eq!(with(&["page/more.go", "other/more.go"]), refused, "api");
    assert_eq!(with(&["api/more.go", "other/more.go"]), refused, "page");
    // Not loaded: a file of an unrelated package.
    assert_eq!(with(&["api/more.go", "page/more.go"]), certain, "unrelated");
    assert_eq!(
        with(&["api/more.go", "page/more.go", "other/more.go"]),
        certain,
        "all"
    );
}
