//! Embedded interface declarations used to prove dispatch on a field local.

use super::{program, vetted_program, COLLIDE};

const EMBED_SUPPLIERS: &str = "type Good struct{}\nfunc (Good) Meta(s string) { println(s) }\n\
    func (Good) Extra() {}\nvar _ Info = Good{}\n\
    type Decoy struct{}\nfunc (Decoy) Meta(s string) { println(s) }\n";
const EMBED_USER: &str = "package p\ntype S struct{ i Info }\n\
    func (s S) direct() { x := \"marker\"; t := s.i; t.Meta(x) }\n\
    func (s S) copy() { t := s.i; u := t; u.Meta(\"copy\") }\n\
    func paramfield(s S) { t := s.i; t.Meta(\"field\") }\n";

#[test]
fn equal_tagged_embeds_keep_certain_targets() {
    let api =
        format!("package p\ntype Info interface{{ Hidden; Meta(string) }}\n{EMBED_SUPPLIERS}");
    let built = vetted_program(
        &[
            ("api.go", &api),
            ("use.go", EMBED_USER),
            ("embed_a.go", "//go:build !special\n\npackage p\ntype Hidden interface{ Default }\ntype Default interface{ Extra() }\n"),
            ("embed_b.go", "//go:build special\n\npackage p\ntype Hidden interface{ Special }\ntype Special interface{ Extra() }\n"),
        ],
        &["", "special"],
    );
    for call in ["t.Meta(x)", "u.Meta(\"copy\")", "t.Meta(\"field\")"] {
        built.certain("use.go", call, &["Good api.go"]);
    }
}

fn unrelated_any(file: &str, clause: &str) {
    let api =
        format!("package p\ntype Info interface{{ Hidden; Meta(string) }}\n{EMBED_SUPPLIERS}");
    let other = format!("package {clause}\ntype any = interface{{}}\n");
    let built = vetted_program(
        &[
            ("api.go", &api),
            ("use.go", EMBED_USER),
            ("embed.go", "package p\ntype Hidden interface{ Extra() }\n"),
            (file, &other),
        ],
        &[""],
    );
    built.certain("use.go", "t.Meta(x)", &["Good api.go"]);
}

#[test]
fn unrelated_any_in_the_package_keeps_the_target() {
    unrelated_any("other.go", "p");
}

#[test]
fn unrelated_any_in_a_same_package_test_keeps_the_target() {
    unrelated_any("other_test.go", "p");
}

#[test]
fn unrelated_any_in_an_external_test_keeps_the_target() {
    unrelated_any("other_test.go", "p_test");
}

#[test]
fn a_single_file_embed_alias_is_refused() {
    let api = format!(
        "package p\ntype Info interface{{ Hidden; Meta(string) }}\n\
         type Hidden = More\ntype More interface{{ Extra() }}\n{EMBED_SUPPLIERS}"
    );
    let source = format!("{api}{}", EMBED_USER.strip_prefix("package p\n").unwrap());
    let built = vetted_program(&[("api.go", &source)], &[""]);
    built.dropped("api.go", "t.Meta(x)", COLLIDE);
}

#[test]
fn an_embed_supplied_by_a_dot_import_in_another_build_is_refused() {
    let api = format!(
        "package p\nimport . \"example/extra\"\n\
         type Info interface{{ Hidden; Meta(string) }}\nvar _ Always\n{EMBED_SUPPLIERS}"
    );
    let built = vetted_program(
        &[
            ("api.go", &api),
            ("use.go", EMBED_USER),
            (
                "embed.go",
                "//go:build !special\n\npackage p\ntype Hidden interface{}\n",
            ),
            ("extra/always.go", "package extra\ntype Always struct{}\n"),
            (
                "extra/embed.go",
                "//go:build special\n\npackage extra\ntype Hidden interface{ Extra() }\n",
            ),
        ],
        &["", "special"],
    );
    built.dropped("use.go", "t.Meta(x)", COLLIDE);
}

#[test]
fn predeclared_embeds_keep_the_earlier_answer() {
    for (embed, extra) in [
        ("error", "func (Good) Error() string { return \"\" }"),
        ("any", ""),
    ] {
        let api = format!(
            "package p\ntype Info interface{{ {embed}; Meta(string) }}\n{EMBED_SUPPLIERS}{extra}\n"
        );
        let built = vetted_program(&[("api.go", &api), ("use.go", EMBED_USER)], &[""]);
        built.dropped("use.go", "t.Meta(x)", COLLIDE);
    }
}

#[test]
fn a_cyclic_embed_is_refused() {
    // This invalid program is rejected by Go for its recursive type.
    let api = format!(
        "package p\ntype Info interface{{ Hidden; Meta(string) }}\n\
         type Hidden interface{{ Info }}\n{EMBED_SUPPLIERS}"
    );
    let built = program(&[("api.go", &api), ("use.go", EMBED_USER)]);
    built.dropped("use.go", "t.Meta(x)", COLLIDE);
}

#[test]
fn an_embed_with_a_tagged_defined_type_is_refused_at_each_depth() {
    let special = "//go:build special\n\npackage p\ntype Hidden interface{}\n";
    let defined =
        "//go:build !special\n\npackage p\ntype More interface{ Extra() }\ntype Hidden More\n";
    for requirements in ["Hidden; Meta(string)", "Mid; Meta(string)"] {
        let api = format!(
            "package p\ntype Info interface{{ {requirements} }}\n\
             type Mid interface{{ Hidden }}\n{EMBED_SUPPLIERS}"
        );
        let built = vetted_program(
            &[
                ("api.go", &api),
                ("use.go", EMBED_USER),
                ("embed_a.go", defined),
                ("embed_b.go", special),
            ],
            &["", "special"],
        );
        built.dropped("use.go", "t.Meta(x)", COLLIDE);
    }
    let api = format!(
        "package p\nimport \"example/embed\"\ntype Info interface{{ embed.Hidden; Meta(string) }}\n{EMBED_SUPPLIERS}"
    );
    let defined = defined.replace("package p", "package embed");
    let special = special.replace("package p", "package embed");
    let built = vetted_program(
        &[
            ("api.go", &api),
            ("use.go", EMBED_USER),
            ("embed/a.go", &defined),
            ("embed/b.go", &special),
        ],
        &["", "special"],
    );
    built.dropped("use.go", "t.Meta(x)", COLLIDE);
}
