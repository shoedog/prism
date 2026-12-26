//! A call on the method's own receiver looks its type up by identity (#1257): directory,
//! package clause and name, not the bare name.
//!
//! A test named `control_` answers the same before and after the slice; every other one
//! needs the identity.

use super::test_support::{build_go, load_graph};
use prism::call_graph::{CallGraph, CallSite};
use prism::resolution::{DropReason, ResolutionConfidence, ResolutionKind};

/// Package `a`: `P` and `P.Get` (line 5).
const A: &str = "package a\n\ntype P struct{ n int }\n\nfunc (p *P) Get() {}\n";
/// Package `b`: its own `P`, with `Get` (line 5) and `Solo` (line 7).
const B: &str =
    "package b\n\ntype P struct{ n int }\n\nfunc (p *P) Get() {}\n\nfunc (p *P) Solo() {}\n";
/// Package `a`: `P` embeds `base`, which has `Solo` (line 5).
const PROMOTED: &str = "package a\n\ntype base struct{}\n\nfunc (base) Solo() {}\n\ntype P struct{ base }\n\nfunc (p *P) Own() { p.Solo() }\n";
const NOTHING: [&str; 0] = [];

fn site<'a>(cg: &'a CallGraph, file: &str, callee: &str) -> &'a CallSite {
    let mut sites = cg
        .calls
        .values()
        .flatten()
        .filter(|site| site.caller.file == file && site.callee_name == callee);
    let site = sites
        .next()
        .unwrap_or_else(|| panic!("no call of {callee} in {file}"));
    assert!(sites.next().is_none(), "two calls of {callee} in {file}");
    site
}

/// The public targets of the one call of `callee` in `file`, as sorted `file:line grade`.
fn answer(cg: &CallGraph, file: &str, callee: &str) -> Vec<String> {
    let mut targets: Vec<_> = cg
        .resolve_call_site_full(site(cg, file, callee))
        .resolved
        .iter()
        .map(|r| {
            let grade = match r.confidence {
                ResolutionConfidence::Exact => "exact",
                ResolutionConfidence::NameOnly => "nameonly",
            };
            format!("{}:{} {grade}", r.target.file, r.target.start_line)
        })
        .collect();
    targets.sort();
    targets
}

fn kinds(cg: &CallGraph, file: &str, callee: &str) -> Vec<ResolutionKind> {
    let outcome = cg.resolve_call_site_full(site(cg, file, callee));
    outcome.resolved.iter().map(|r| r.kind).collect()
}

/// Nothing is bound, and the reason is that the name is unknown on this type.
fn assert_unknown_name(cg: &CallGraph, file: &str, callee: &str) {
    assert_eq!(answer(cg, file, callee), NOTHING);
    let outcome = cg.resolve_call_site_full(site(cg, file, callee));
    assert_eq!(outcome.drop, Some(DropReason::UnknownName));
}

/// `A` with `caller` appended, beside `B`.
fn beside_b(caller: &str) -> CallGraph {
    let a = format!("{A}\n{caller}\n");
    build_go(&[("a/a.go", &a), ("b/b.go", B)])
}

fn assert_one_exact_self(cg: &CallGraph) {
    assert_eq!(answer(cg, "a/a.go", "Get"), ["a/a.go:5 exact"]);
    assert_eq!(kinds(cg, "a/a.go", "Get"), [ResolutionKind::SelfReceiver]);
}

#[test]
fn one_of_two_packages() {
    assert_one_exact_self(&beside_b("func (p *P) Own() { p.Get() }"));
}

#[test]
fn one_of_two_packages_in_a_closure() {
    assert_one_exact_self(&beside_b("func (p *P) Own() { func() { p.Get() }() }"));
}

#[test]
fn one_of_two_packages_with_defer() {
    assert_one_exact_self(&beside_b("func (p *P) Own() { defer p.Get() }"));
}

#[test]
fn one_of_two_packages_with_a_value_receiver() {
    assert_one_exact_self(&beside_b("func (p P) Own() { p.Get() }"));
}

#[test]
fn promoted_namesake_is_never_bound() {
    let cg = build_go(&[("a/a.go", PROMOTED), ("b/b.go", B)]);
    // The direct method of b.P takes the bare-name slot that a.base.Solo would need.
    assert_unknown_name(&cg, "a/a.go", "Solo");
}

const EMBEDDED_GENERATOR: &str =
    "package b\n\ntype Generator struct{}\n\nfunc (*Generator) P() {}\n";
const UNRELATED_GENERATOR: &str =
    "package c\n\ntype Generator struct{}\n\nfunc (*Generator) P() {}\n";

fn generator(embeds: &str, extra: &str) -> String {
    format!(
        "package a\n\nimport \"example/b\"\n\ntype Generator struct {{ {embeds} }}\n\n\
         func (g *Generator) Own() {{ g.P() }}\n{extra}"
    )
}

fn assert_one_exact_promotion(cg: &CallGraph) {
    assert_eq!(answer(cg, "a/a.go", "P"), ["b/b.go:5 exact"]);
    assert_eq!(
        kinds(cg, "a/a.go", "P"),
        [ResolutionKind::EmbeddedPromotion]
    );
}

#[test]
fn embedded_type_of_the_same_bare_name() {
    let a = generator("*b.Generator", "");
    assert_one_exact_promotion(&build_go(&[("a/a.go", &a), ("b/b.go", EMBEDDED_GENERATOR)]));
}

#[test]
fn embedded_value_of_the_same_bare_name() {
    let a = generator("b.Generator", "");
    assert_one_exact_promotion(&build_go(&[("a/a.go", &a), ("b/b.go", EMBEDDED_GENERATOR)]));
}

#[test]
fn embedded_type_beside_an_unrelated_namesake() {
    for embed in ["*b.Generator", "b.Generator"] {
        let a = generator(embed, "");
        assert_one_exact_promotion(&build_go(&[
            ("a/a.go", &a),
            ("b/b.go", EMBEDDED_GENERATOR),
            ("c/c.go", UNRELATED_GENERATOR),
        ]));
    }
}

/// `P` is declared by the embedded type; what that type embeds itself is outside the files.
const GENERATOR_WITH_OUTSIDE_EMBED: &str = "package b\n\nimport \"bytes\"\n\ntype Generator struct{ bytes.Buffer }\nfunc (*Generator) P() {}\n";

#[test]
fn embedded_type_that_embeds_an_outside_type() {
    for embed in ["*b.Generator", "b.Generator"] {
        let a = generator(embed, "");
        let cg = build_go(&[("a/a.go", &a), ("b/b.go", GENERATOR_WITH_OUTSIDE_EMBED)]);
        assert_eq!(answer(&cg, "a/a.go", "P"), ["b/b.go:6 exact"]);
    }
}

#[test]
fn control_outside_type_beside_or_above_the_method() {
    // An outside type at the depth of the method may declare it too.
    let beside = generator("*b.Generator; *c.Outside", "").replace(
        "import \"example/b\"",
        "import (\n\"example/b\"\n\"outside/c\"\n)",
    );
    let cg = build_go(&[("a/a.go", &beside), ("b/b.go", EMBEDDED_GENERATOR)]);
    assert_unknown_name(&cg, "a/a.go", "P");
    // Two levels down, the outside type in between may declare it one level higher.
    let a = generator("*b.Generator", "");
    let two = "package b\n\nimport \"outside/c\"\n\ntype Generator struct { Low; c.Outside }\n\ntype Low struct{}\n\nfunc (Low) P() {}\n";
    let cg = build_go(&[("a/a.go", &a), ("b/b.go", two)]);
    assert_unknown_name(&cg, "a/a.go", "P");
}

#[test]
fn control_field_shadows_or_conflicts_with_the_embedded_method() {
    for fields in ["*b.Generator; P func()", "*b.Generator; Other"] {
        let a = generator(fields, "\ntype Other struct { P func() }\n");
        let cg = build_go(&[("a/a.go", &a), ("b/b.go", EMBEDDED_GENERATOR)]);
        assert_unknown_name(&cg, "a/a.go", "P");
    }
}

#[test]
fn control_two_embeds_with_the_method_at_one_depth() {
    let a = generator(
        "*b.Generator; Other",
        "\ntype Other struct{}\n\nfunc (Other) P() {}\n",
    );
    let cg = build_go(&[("a/a.go", &a), ("b/b.go", EMBEDDED_GENERATOR)]);
    assert_unknown_name(&cg, "a/a.go", "P");
}

#[test]
fn control_same_bare_name_when_the_embedded_package_is_not_loaded() {
    let a = generator("*b.Generator", "");
    let cg = build_go(&[("a/a.go", &a), ("c/c.go", UNRELATED_GENERATOR)]);
    assert_unknown_name(&cg, "a/a.go", "P");
}

#[test]
fn function_field_with_a_namesake() {
    let cg = build_go(&[
        (
            "a/a.go",
            "package a\n\ntype P struct{ Get func() }\n\nfunc (p *P) Own() { p.Get() }\n",
        ),
        ("b/b.go", B),
    ]);
    assert_unknown_name(&cg, "a/a.go", "Get");
}

#[test]
fn external_test_package() {
    let a = format!("{A}\nfunc (p *P) Own() {{ p.Get() }}\n");
    let cg = build_go(&[
        ("a/a.go", &a),
        (
            "a/a_test.go",
            "package a_test\n\ntype P struct{ n int }\n\nfunc (p *P) Get() {}\n\nfunc (p *P) Check() { p.Get() }\n",
        ),
    ]);
    assert_eq!(answer(&cg, "a/a.go", "Get"), ["a/a.go:5 exact"]);
    assert_eq!(answer(&cg, "a/a_test.go", "Get"), ["a/a_test.go:5 exact"]);
}

const PLAIN_A: &str = "package a\n\ntype P struct{ n int }\n\nfunc (p *P) Own() { p.Get() }\n";
const GET_X: &str = "//go:build x\n\npackage a\n\nfunc (p *P) Get() {}\n";
const GET_NOT_X: &str = "//go:build !x\n\npackage a\n\nfunc (p *P) Get() {}\n";
const BOTH_BUILDS: [&str; 2] = ["a/x.go:5 nameonly", "a/y.go:5 nameonly"];

#[test]
fn per_build_without_the_namesake() {
    let cg = build_go(&[
        ("a/a.go", PLAIN_A),
        ("a/x.go", GET_X),
        ("a/y.go", GET_NOT_X),
        ("b/b.go", B),
    ]);
    assert_eq!(answer(&cg, "a/a.go", "Get"), BOTH_BUILDS);
}

#[test]
fn control_per_build() {
    let cg = build_go(&[
        ("a/a.go", PLAIN_A),
        ("a/x.go", GET_X),
        ("a/y.go", GET_NOT_X),
    ]);
    assert_eq!(answer(&cg, "a/a.go", "Get"), BOTH_BUILDS);
}

/// The caller has no build constraint, so the tagged declaration is only NameOnly.
#[test]
fn one_build_line_beside_a_namesake_is_nameonly() {
    let cg = build_go(&[("a/a.go", PLAIN_A), ("a/x.go", GET_X), ("b/b.go", B)]);
    assert_eq!(answer(&cg, "a/a.go", "Get"), ["a/x.go:5 nameonly"]);
}

const PROMOTED_M: &str = "package a\n\ntype Base struct{}\n\nfunc (Base) M() {}\n\ntype P struct{ Base }\n\nfunc (p *P) Own() { p.M() }\n";
const DIRECT_M: &str = "package a\n\nfunc (*P) M() {}\n";
const SPECIAL_M: &str = "//go:build special\n\npackage a\n\nfunc (*P) M() {}\n";
const NAMESAKE_M: &str = "package b\n\ntype P struct{}\n\nfunc (*P) M() {}\n";

#[test]
fn tagged_method_over_a_promoted_method() {
    let cg = build_go(&[
        ("a/a.go", PROMOTED_M),
        ("a/special.go", SPECIAL_M),
        ("b/b.go", NAMESAKE_M),
    ]);
    assert_eq!(answer(&cg, "a/a.go", "M"), ["a/special.go:5 nameonly"]);
}

#[test]
fn tagged_method_over_a_function_field() {
    let cg = build_go(&[
        ("a/a.go", "package a\n\nfunc (p *P) Own() { p.M() }\n"),
        (
            "a/default.go",
            "//go:build !special\n\npackage a\n\ntype P struct{ M func() }\n",
        ),
        (
            "a/special.go",
            "//go:build special\n\npackage a\n\ntype P struct{}\n\nfunc (*P) M() {}\n",
        ),
    ]);
    // Known limit: without a namesake the only declaration stays certain, as a method that is
    // written for one platform only needs it.
    assert_eq!(answer(&cg, "a/a.go", "M"), ["a/special.go:7 exact"]);
}

#[test]
fn ignored_method_over_a_promoted_method() {
    let cg = build_go(&[("a/a.go", PROMOTED_M), ("a/_old.go", DIRECT_M)]);
    // Known limit: the ignored method fills the lookup by name, so `Base.M` is not found.
    assert_eq!(answer(&cg, "a/a.go", "M"), [""; 0]);
}

#[test]
fn a_left_over_ignored_file_does_not_count_beside_the_real_method() {
    let real = "package a\n\ntype P struct{}\n\nfunc (*P) M() {}\n\nfunc (p *P) Own() { p.M() }\n";
    let cg = build_go(&[("a/a.go", real), ("a/_old.go", DIRECT_M)]);
    assert_eq!(answer(&cg, "a/a.go", "M"), ["a/a.go:5 exact"]);
}

#[test]
fn ignored_caller_can_resolve_an_ignored_method() {
    let cg = build_go(&[
        ("a/a.go", "package a\n\ntype P struct{}\n"),
        ("a/_caller.go", "package a\n\nfunc (p *P) Own() { p.M() }\n"),
        ("a/_old.go", DIRECT_M),
    ]);
    assert_eq!(answer(&cg, "a/_caller.go", "M"), ["a/_old.go:3 exact"]);
}

#[test]
fn test_method_over_a_promoted_method() {
    let cg = build_go(&[("a/a.go", PROMOTED_M), ("a/override_test.go", DIRECT_M)]);
    // Known limit: the test method fills the lookup by name, so `Base.M` is not found.
    assert_eq!(answer(&cg, "a/a.go", "M"), [""; 0]);
}

#[test]
fn caller_build_implies_the_method_build() {
    for tag in ["special", "special && extra"] {
        let caller = format!("//go:build {tag}\n\npackage a\n\nfunc (p *P) Own() {{ p.M() }}\n");
        let cg = build_go(&[
            ("a/a.go", "package a\n\ntype P struct{}\n"),
            ("a/caller.go", &caller),
            ("a/special.go", SPECIAL_M),
            ("b/b.go", NAMESAKE_M),
        ]);
        assert_eq!(
            answer(&cg, "a/caller.go", "M"),
            ["a/special.go:5 exact"],
            "{tag}"
        );
    }
}

#[test]
fn private_method_beyond_a_foreign_private_method() {
    let a = "package a\n\nimport \"example/b\"\n\ntype D struct{}\nfunc (D) m() {}\ntype W struct{ D }\ntype P struct{ b.P; W }\n\nfunc (p *P) Own() { p.m() }\n";
    let b = "package b\n\ntype P struct{}\nfunc (*P) m() {}\n";
    let c = "package c\n\ntype P struct{}\nfunc (*P) m() {}\n";
    let cg = build_go(&[("a/a.go", a), ("b/b.go", b), ("c/c.go", c)]);
    // Known limit: the foreign method fills the lookup by name, so the local one is not found.
    assert_eq!(answer(&cg, "a/a.go", "m"), [""; 0]);
}

#[test]
fn private_method_beside_a_foreign_private_field() {
    let a = "package a\n\nimport \"example/b\"\n\ntype D struct{}\nfunc (D) m() {}\ntype P struct{ D; b.X }\n\nfunc (p *P) Own() { p.m() }\n";
    let b = "package b\n\ntype P int\ntype X struct{ m func() }\n";
    let cg = build_go(&[("a/a.go", a), ("b/b.go", b)]);
    assert_eq!(answer(&cg, "a/a.go", "m"), ["a/a.go:6 nameonly"]);
    assert_eq!(
        kinds(&cg, "a/a.go", "m"),
        [ResolutionKind::EmbeddedPromotion]
    );
}

/// No build compiles the caller and the only loaded declaration: beside a namesake it is
/// a guess.
#[test]
fn declaration_outside_the_callers_build_stays_possible() {
    let caller = format!("//go:build !x\n\n{PLAIN_A}");
    let cg = build_go(&[("a/a.go", &caller), ("a/x.go", GET_X), ("b/b.go", B)]);
    assert_eq!(answer(&cg, "a/a.go", "Get"), ["a/x.go:5 nameonly"]);
}

#[test]
fn control_one_build_line_without_a_namesake_stays_certain() {
    let cg = build_go(&[("a/a.go", PLAIN_A), ("a/x.go", GET_X)]);
    assert_eq!(answer(&cg, "a/a.go", "Get"), ["a/x.go:5 exact"]);
}

#[test]
fn control_declaration_outside_the_callers_build_without_a_namesake() {
    let caller = format!("//go:build !x\n\n{PLAIN_A}");
    let cg = build_go(&[("a/a.go", &caller), ("a/x.go", GET_X)]);
    assert_eq!(answer(&cg, "a/a.go", "Get"), ["a/x.go:5 exact"]);
}

#[test]
fn sibling_file_not_loaded() {
    let root = tempfile::tempdir().expect("temporary Go module");
    for (path, source) in [
        ("go.mod", "module example\n\ngo 1.22\n"),
        ("a/a.go", PLAIN_A),
        ("a/get.go", "package a\n\nfunc (p *P) Get() {}\n"),
        ("b/b.go", B),
    ] {
        let path = root.path().join(path);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("fixture directory");
        std::fs::write(path, source).expect("fixture");
    }
    let mut repo = prism::repo_loader::load_repo(root.path()).expect("load fixture");
    repo.files.remove("a/get.go").expect("sibling was loaded");
    let cg =
        CallGraph::build_with_scope_graph_inputs(&repo.files, repo.scope_graph_inputs.as_ref());
    assert_unknown_name(&cg, "a/a.go", "Get");
    assert_eq!(
        answer(&load_graph(root.path()), "a/a.go", "Get"),
        ["a/get.go:3 exact"]
    );
}

/// Only the method file of `b` is loaded, so no second `P` is declared: a method that is
/// no promotion is still not this type's.
#[test]
fn namesake_whose_type_file_is_not_loaded() {
    let cg = build_go(&[
        ("a/a.go", PLAIN_A),
        ("b/get.go", "package b\n\nfunc (p *P) Get() {}\n"),
    ]);
    assert_unknown_name(&cg, "a/a.go", "Get");
}

#[test]
fn rust_type_of_the_same_name() {
    let a = format!("{A}\nfunc (p *P) Own() {{ p.Get() }}\n");
    let cg = build_go(&[
        ("a/a.go", &a),
        (
            "rs/src/lib.rs",
            "pub struct P;\nimpl P {\n    pub fn Get(&self) {}\n}\n",
        ),
    ]);
    assert_one_exact_self(&cg);
}

#[test]
fn control_promoted_without_a_namesake() {
    let cg = build_go(&[("a/a.go", PROMOTED)]);
    assert_eq!(answer(&cg, "a/a.go", "Solo"), ["a/a.go:5 exact"]);
    assert_eq!(
        kinds(&cg, "a/a.go", "Solo"),
        [ResolutionKind::EmbeddedPromotion]
    );
}

/// The other `P` is no struct, so the promotion by bare name is still made; the promotion
/// snapshot proves it for `a.P`.
#[test]
fn control_promoted_beside_a_namesake_that_is_no_struct() {
    let cg = build_go(&[
        ("a/a.go", PROMOTED),
        ("b/b.go", "package b\n\ntype P int\n"),
    ]);
    assert_eq!(answer(&cg, "a/a.go", "Solo"), ["a/a.go:5 exact"]);
    assert_eq!(
        kinds(&cg, "a/a.go", "Solo"),
        [ResolutionKind::EmbeddedPromotion]
    );
}

/// An embed that is not read stops the snapshot's proof. Without a namesake the promotion
/// by name needs none; beside one it does, and the target is only possible.
#[test]
fn promotion_without_a_snapshot_proof_needs_no_namesake() {
    let a = "package a\n\nimport \"bytes\"\n\ntype base struct{}\n\nfunc (base) Solo() {}\n\ntype P struct {\n\tbase\n\t*bytes.Buffer\n}\n\nfunc (p *P) Own() { p.Solo() }\n";
    let cg = build_go(&[("a/a.go", a)]);
    assert_eq!(answer(&cg, "a/a.go", "Solo"), ["a/a.go:7 exact"]);
    let cg = build_go(&[("a/a.go", a), ("b/b.go", "package b\n\ntype P int\n")]);
    // Beside a namesake the unread `bytes.Buffer` prevents a proof; the target stays possible.
    assert_eq!(answer(&cg, "a/a.go", "Solo"), ["a/a.go:7 nameonly"]);
}

/// Go calls the method of the shallower embedded type, which lies in another package or is not
/// read. The deeper local method stays a possible target; a lookup by the bare name is certain.
#[test]
fn known_limit_a_hidden_deeper_promotion_stays_possible_beside_a_namesake() {
    let rest = "type Deep struct{}\nfunc (Deep) Len() int { return 0 }\n\n\
                type Layer struct{ Deep }\n\nfunc (p *P) Own() int { return p.Len() }\n";
    let unread = format!(
        "package a\n\nimport \"bytes\"\n\ntype P struct {{\n\t*bytes.Buffer\n\tLayer\n}}\n\n{rest}"
    );
    let qualified = format!(
        "package a\n\nimport \"example/c\"\n\ntype P struct {{\n\tc.Actual\n\tLayer\n}}\n\n{rest}"
    );
    for a in [&unread, &qualified] {
        let cg = build_go(&[
            ("a/a.go", a),
            ("b/b.go", "package b\n\ntype P int\n"),
            (
                "c/c.go",
                "package c\n\ntype Actual struct{}\n\nfunc (Actual) Len() int { return 1 }\n",
            ),
        ]);
        assert_eq!(answer(&cg, "a/a.go", "Len"), ["a/a.go:11 nameonly"], "{a}");
    }
}

/// The declaration of `a.P` is not loaded, so the only promotion by the bare name is the
/// namesake's.
#[test]
fn promotion_of_the_namesake_is_not_bound() {
    let cg = build_go(&[
        ("a/a.go", "package a\n\nfunc (p *P) Own() { p.Solo() }\n"),
        (
            "b/b.go",
            "package b\n\ntype other struct{}\n\nfunc (other) Solo() {}\n\ntype P struct{ other }\n",
        ),
    ]);
    assert_unknown_name(&cg, "a/a.go", "Solo");
}

#[test]
fn control_generic_receiver() {
    let cg = build_go(&[
        (
            "a/a.go",
            "package a\n\ntype P[T any] struct{ n T }\n\nfunc (p *P[T]) Get() {}\n\nfunc (p *P[T]) Own() { p.Get() }\n",
        ),
        ("b/b.go", B),
    ]);
    assert_eq!(answer(&cg, "a/a.go", "Get"), ["a/a.go:5 exact"]);
}

/// Type arguments keep the lookup by spelling, which a second generic `P[T]` shares.
#[test]
fn control_generic_receiver_beside_a_generic_namesake() {
    let generic = |package: &str| {
        format!("package {package}\n\ntype P[T any] struct{{ n T }}\n\nfunc (p *P[T]) Get() {{}}\n")
    };
    let a = format!("{}\nfunc (p *P[T]) Own() {{ p.Get() }}\n", generic("a"));
    let cg = build_go(&[("a/a.go", &a), ("b/b.go", &generic("b"))]);
    assert_eq!(
        answer(&cg, "a/a.go", "Get"),
        ["a/a.go:5 nameonly", "b/b.go:5 nameonly"]
    );
}

#[test]
fn control_local_hides_the_receiver() {
    let cg = beside_b(
        "type Q struct{}\n\nfunc (Q) Get() {}\n\nfunc (p *P) Own(o Q) {\n\t{\n\t\tp := o\n\t\tp.Get()\n\t}\n}",
    );
    // `p := o` gives the local no type: the guess by the receiver's spelling stays.
    assert_eq!(
        answer(&cg, "a/a.go", "Get"),
        ["a/a.go:5 nameonly", "b/b.go:5 nameonly"]
    );
}
