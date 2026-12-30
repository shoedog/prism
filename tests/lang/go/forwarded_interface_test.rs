use super::call_answers::{answer, program};

const ROOT: &str = "package p
type I interface { M() string; Put() }
type J interface { M() string }
func Call(x I) string { return x.M() }
";
const OWN: &str = "package p
type Own struct{}
func (Own) M() string { return \"own\" }
func (Own) Put() {}
";
const WRAP: &str = "package p
type Wrap struct{ J }
func (Wrap) Put() {}
";
const LEAF: &str = "package p
type Leaf struct{}
func (Leaf) M() string { return \"leaf\" }
";

#[test]
fn narrow_interface_supplies_the_called_method() {
    program(&[
        ("call.go", ROOT),
        ("own.go", OWN),
        ("wrap.go", WRAP),
        ("leaf.go", LEAF),
    ])
    .certain("call.go", "x.M()", &["Leaf leaf.go", "Own own.go"]);
}

#[test]
fn forwarded_call_through_field_embed_and_assertion() {
    let other = "package p
type Holder struct{ I; field I }
func Field(x Holder) string { return x.field.M() }
func (h Holder) Embedded() string { return h.M() }
func Assert(v any) string { return v.(I).M() }
";
    let p = program(&[
        ("call.go", ROOT),
        ("own.go", OWN),
        ("wrap.go", WRAP),
        ("leaf.go", LEAF),
        ("other.go", other),
    ]);
    let targets = vec![
        "Leaf leaf.go exact".to_string(),
        "Own own.go exact".to_string(),
    ];
    let listed = vec!["Leaf".to_string(), "Own".to_string()];
    let calls = ["x.field.M()", "h.M()", "v.(I).M()"];
    let got = calls.map(|call| p.ask("other.go", call));
    let expected = [
        (targets.clone(), listed.clone()),
        (targets.clone(), Vec::new()),
        (targets, listed),
    ];
    assert_eq!(got, expected, "{calls:?}");
}

#[test]
fn a_chain_of_interfaces_is_followed() {
    let mid = "package p
type K interface { M() string; Extra() }
type Mid struct{ J }
func (Mid) Extra() {}
";
    let top = WRAP.replace("{ J }", "{ K }");
    program(&[
        ("call.go", ROOT),
        ("wrap.go", &top),
        ("mid.go", mid),
        ("leaf.go", LEAF),
    ])
    .certain("call.go", "x.M()", &["Leaf leaf.go"]);
}

#[test]
fn interfaces_that_embed_each_other_end() {
    let bridge = "package p
type Back struct{ I }
type Peer interface { M() string; More() }
type ToPeer struct{ Peer }
func (ToPeer) Put() {}
type ToI struct{ I }
func (ToI) More() {}
func PeerCall(x Peer) string { return x.M() }
";
    for leaf in [false, true] {
        let mut files = vec![("call.go", ROOT), ("wrap.go", WRAP), ("bridge.go", bridge)];
        if leaf {
            files.push(("leaf.go", LEAF));
        }
        let p = program(&files);
        // Both queries can meet at an intermediate raw entry.
        let start = std::sync::Barrier::new(2);
        std::thread::scope(|scope| {
            for (file, call) in [("call.go", "x.M()"), ("bridge.go", "x.M()")] {
                let (p, start) = (&p, &start);
                scope.spawn(move || {
                    start.wait();
                    if leaf {
                        p.certain(file, call, &["Leaf leaf.go"]);
                    } else {
                        p.dropped(file, call, "ExternalReceiver");
                    }
                });
            }
        });
    }
}

#[test]
fn only_forwarded_bodies() {
    program(&[("call.go", ROOT), ("wrap.go", WRAP), ("leaf.go", LEAF)]).certain(
        "call.go",
        "x.M()",
        &["Leaf leaf.go"],
    );
}

#[test]
fn a_struct_that_lacks_a_method_forwards_nothing() {
    program(&[
        ("call.go", ROOT),
        ("own.go", OWN),
        ("wrap.go", "package p\ntype Wrap struct{ J }"),
        ("leaf.go", LEAF),
    ])
    .certain("call.go", "x.M()", &["Own own.go"]);
}

#[test]
fn own_method_hides_the_interface() {
    let wrap = format!("{WRAP}\nfunc (Wrap) M() string {{ return \"wrap\" }}");
    program(&[("call.go", ROOT), ("wrap.go", &wrap), ("leaf.go", LEAF)]).certain(
        "call.go",
        "x.M()",
        &["Wrap wrap.go"],
    );
}

#[test]
fn forwarding_respects_the_build() {
    program(&[
        ("call_windows.go", ROOT),
        ("own.go", OWN),
        ("wrap_linux.go", WRAP),
        ("leaf.go", LEAF),
    ])
    .certain("call_windows.go", "x.M()", &["Own own.go"]);
}

#[test]
fn tags_at_different_hops_must_share_a_build() {
    let wrap = format!("//go:build a\n\n{WRAP}");
    let leaf = format!("//go:build !a\n\n{LEAF}");
    program(&[
        ("call.go", ROOT),
        ("own.go", OWN),
        ("wrap.go", &wrap),
        ("leaf.go", &leaf),
    ])
    .certain("call.go", "x.M()", &["Own own.go"]);
}

#[test]
fn platform_files_at_different_hops_must_share_a_build() {
    program(&[
        ("call.go", ROOT),
        ("own.go", OWN),
        ("wrap_linux.go", WRAP),
        ("leaf_windows.go", LEAF),
    ])
    .certain("call.go", "x.M()", &["Own own.go"]);
}

#[test]
fn the_same_interface_is_followed_in_two_builds() {
    let linux = WRAP.replace("Wrap", "Linux");
    let windows = WRAP.replace("Wrap", "Windows");
    let win_leaf = LEAF.replace("Leaf", "WinLeaf");
    program(&[
        ("call.go", ROOT),
        ("wrap_linux.go", &linux),
        ("wrap_windows.go", &windows),
        ("leaf_linux.go", LEAF),
        ("leaf_windows.go", &win_leaf),
    ])
    .certain(
        "call.go",
        "x.M()",
        &["Leaf leaf_linux.go", "WinLeaf leaf_windows.go"],
    );
}

#[test]
fn forwarding_requires_the_receiver_declaration() {
    let wrap = "package p
type Wrap struct{ J }
func (Wrap) Put() {}
func Direct(j J) string { return j.M() }
";
    program(&[
        ("call.go", ROOT),
        ("own.go", OWN),
        ("wrap_linux.go", wrap),
        ("leaf_windows.go", "package p\ntype Leaf struct{}"),
        (
            "body.go",
            "package p\nfunc (Leaf) M() string { return \"leaf\" }",
        ),
    ])
    .certain("wrap_linux.go", "j.M()", &["Leaf body.go", "Own own.go"]);
    program(&[
        ("call.go", ROOT),
        ("own.go", OWN),
        ("wrap_linux.go", wrap),
        ("leaf_windows.go", "package p\ntype Leaf struct{}"),
        (
            "body.go",
            "package p\nfunc (Leaf) M() string { return \"leaf\" }",
        ),
    ])
    .certain("call.go", "x.M()", &["Own own.go"]);
}

const ASSERTIONS: &str = "package p
type Op interface { Extra() }
type Other interface { Never() }
func Good(v Op) string { return v.(I).M() }
func Bad(bad Other) string { return bad.(I).M() }
func Spaced(bad Other) string { return bad. (I).M() }
type Yes struct{ J }
func (Yes) Put() {}
func (Yes) Extra() {}
";

#[test]
fn assertion_uses_the_carrier_and_agrees_with_the_manifest() {
    program(&[
        ("call.go", ROOT),
        ("leaf.go", LEAF),
        ("assert.go", ASSERTIONS),
    ])
    .certain("assert.go", "v.(I).M()", &["Leaf leaf.go"]);
}

#[test]
fn assertion_rejects_a_carrier_that_lacks_the_operand_method() {
    let p = program(&[
        ("call.go", ROOT),
        ("leaf.go", LEAF),
        ("assert.go", ASSERTIONS),
    ]);
    for call in ["bad.(I).M()", "bad. (I).M()"] {
        p.dropped("assert.go", call, "ExternalReceiver");
    }
}

#[test]
fn scoped_forwarding_requires_both_carrier_and_leaf() {
    use prism::{ast::ParsedFile, cpg::CpgContext, diff::DiffInput, languages::Language};
    use std::collections::BTreeMap;

    let parse = |file: &str, source: &str| ParsedFile::parse(file, source, Language::Go).unwrap();
    let mut full = BTreeMap::from([
        ("call.go".to_string(), parse("call.go", ROOT)),
        ("own.go".to_string(), parse("own.go", OWN)),
        ("wrap.go".to_string(), parse("wrap.go", WRAP)),
        ("leaf.go".to_string(), parse("leaf.go", LEAF)),
    ]);
    for index in 0..8 {
        let file = format!("spare{index}.go");
        full.insert(file.clone(), parse(&file, "package p"));
    }
    let cold = CpgContext::build(&full, None);
    let expected = answer(&cold.cpg.call_graph, ROOT, "call.go", "x.M()");
    for missing in [Some("leaf.go"), Some("wrap.go"), None] {
        let mut files = full.clone();
        if let Some(file) = missing {
            files.remove(file);
        }
        let changed = ["call.go", "own.go", "wrap.go", "leaf.go"].into_iter()
            .filter(|file| files.contains_key(*file))
            .map(|file| serde_json::json!({"file_path":file,"modify_type":"Modified","diff_lines":[1]}))
            .collect::<Vec<_>>();
        let diff = DiffInput::from_json(&serde_json::json!({"files":changed}).to_string()).unwrap();
        let scoped = CpgContext::build_scoped(&files, &diff, None);
        let scope = scoped.scope.as_ref().expect("actual scoped build");
        assert_eq!(
            scope.scoped_files.contains("wrap.go"),
            missing != Some("wrap.go")
        );
        assert_eq!(
            scope.scoped_files.contains("leaf.go"),
            missing != Some("leaf.go")
        );
        let got = answer(&scoped.cpg.call_graph, ROOT, "call.go", "x.M()");
        if missing.is_some() {
            assert_eq!(got, (vec!["Own own.go exact".into()], vec!["Own".into()]));
        } else {
            assert_eq!(got, expected);
        }
    }
    assert_eq!(expected.0, ["Leaf leaf.go exact", "Own own.go exact"]);
}

#[test]
fn an_assertion_and_the_forwarded_body_need_the_same_build() {
    let call = "package p
type Op interface { Extra() }
func Good(v Op) string { return v.(I).M() }
";
    program(&[
        ("call.go", ROOT),
        ("assert.go", call),
        ("wrap.go", WRAP),
        ("extra_linux.go", "package p\nfunc (Wrap) Extra() {}"),
        ("leaf_windows.go", LEAF),
    ])
    .dropped("assert.go", "v.(I).M()", "ExternalReceiver");
}

#[test]
fn forwarding_does_not_join_builds_over_the_tag_budget() {
    let wrap = format!("//go:build a && b && c && d && e\n\n{WRAP}");
    let leaf = format!("//go:build f && g && h && i\n\n{LEAF}");
    let p = program(&[
        ("call.go", ROOT),
        ("own.go", OWN),
        ("wrap.go", &wrap),
        ("leaf.go", &leaf),
    ]);
    p.certain("call.go", "x.M()", &["Own own.go"]);
}

#[test]
fn selector_exclusions_are_kept_for_the_whole_path() {
    let override_m = "package p\nfunc (Wrap) M() string { return \"own\" }";
    program(&[
        ("call.go", ROOT),
        ("own.go", OWN),
        ("wrap.go", WRAP),
        ("wrap_linux.go", override_m),
        ("leaf_linux.go", LEAF),
    ])
    .certain("call.go", "x.M()", &["Own own.go", "Wrap wrap_linux.go"]);
}

// #1378: external interfaces and external concrete embeds remain outside the body search.
#[test]
fn limit_standard_interface_and_library_type() {
    for (import, embedded) in [("io", "io.Reader"), ("bytes", "*bytes.Buffer")] {
        let src = format!(
            "package p
import \"{import}\"
type I interface {{ Read([]byte) (int, error); Put() }}
type Wrap struct{{ {embedded} }}
func (Wrap) Put() {{}}
type Own struct{{}}
func (Own) Read([]byte) (int, error) {{ return 0, nil }}
func (Own) Put() {{}}
type Leaf struct{{}}
func (Leaf) Read([]byte) (int, error) {{ return 0, nil }}
func Call(x I) {{ x.Read(nil) }}
"
        );
        program(&[("call.go", &src)]).certain("call.go", "x.Read(nil)", &["Own call.go"]);
    }
}

// #1378: neither an anonymous nor a local carrier enters the repository type search.
#[test]
fn limit_anonymous_and_local_carrier() {
    for body in [
        "return struct{ J; Side }{Leaf{}, Side{}}",
        "type Local struct{ J; Side }; return Local{Leaf{}, Side{}}",
    ] {
        let src = format!(
            "{ROOT}{}
type Side struct{{}}
func (Side) Put() {{}}
func makeValue() I {{ {body} }}
",
            LEAF.strip_prefix("package p\n").unwrap()
        );
        program(&[("call.go", &src), ("own.go", OWN)]).certain("call.go", "x.M()", &["Own own.go"]);
    }
}

// #1378: a local type does not acquire the package interface's forwarding proof.
#[test]
fn limit_local_type_with_the_same_name() {
    let src = format!(
        "{ROOT}
func Local() string {{
    type I struct{{ M func() string }}
    var local I
    return local.M()
}}"
    );
    let p = program(&[("call.go", &src), ("wrap.go", WRAP), ("leaf.go", LEAF)]);
    assert!(p
        .ask("call.go", "local.M()")
        .0
        .iter()
        .all(|target| !target.ends_with(" exact")));
}

// #1378: the third written receiver field remains outside embedded receiver recovery.
#[test]
fn limit_three_written_receiver_fields() {
    let src = format!(
        "{ROOT}
type A struct{{ B B }}
type B struct{{ C C }}
type C struct{{ D D }}
type D struct{{ I }}
func (a A) Deep() string {{ return a.B.C.D.M() }}
"
    );
    let p = program(&[("call.go", &src), ("wrap.go", WRAP), ("leaf.go", LEAF)]);
    assert!(p
        .ask("call.go", "a.B.C.D.M()")
        .0
        .iter()
        .all(|target| !target.ends_with(" exact")));
}

// #1378: a tag on an unread candidate cannot establish the forwarding path.
#[test]
fn limit_unread_build_tag() {
    let wrap = format!("//go:build (\n\n{WRAP}");
    program(&[
        ("call.go", ROOT),
        ("own.go", OWN),
        ("wrap.go", &wrap),
        ("leaf.go", LEAF),
    ])
    .certain("call.go", "x.M()", &["Own own.go"]);
}

#[test]
fn invalid_carriers_do_not_add_their_own_embedded_interface() {
    let root = "package p
type I interface { M() string; Put(); seal() }
type Good interface { M() string; GoodMark() }
type Bad interface { M() string; BadMark() }
type Gate interface { seal() }
type GoodCarrier struct{ Good; Gate }
func (GoodCarrier) Put() {}
type GoodLeaf struct{}
func (GoodLeaf) M() string { return \"good\" }
func (GoodLeaf) GoodMark() {}
type BadLeaf struct{}
func (BadLeaf) M() string { return \"bad\" }
func (BadLeaf) BadMark() {}
func Call(x I) string { return x.M() }
";
    let std = "package p
import \"sync\"
type Branch struct{ Bad }
type BadCarrier struct{ Branch; *sync.Mutex; Gate }
func (BadCarrier) Put() {}
";
    let foreign = "package foreign
type Gate interface { seal() }
";
    let private = "package p
import \"example/foreign\"
type BadCarrier struct{ Bad; foreign.Gate }
func (BadCarrier) Put() {}
";
    let mut misses = Vec::new();
    for (row, files) in [
        ("missing", vec![("bad.go", "package p\ntype BadCarrier struct{ Bad; Gate }")]),
        ("ambiguous", vec![("bad.go", "package p\ntype Other interface{ M() string }\ntype BadCarrier struct{ Bad; Gate; Other }\nfunc (BadCarrier) Put() {}")]),
        ("hidden", vec![("bad.go", "package p\ntype BadCarrier struct{ Bad; Gate; M int }\nfunc (BadCarrier) Put() {}")]),
        ("signature", vec![("bad.go", "package p\ntype BadCarrier struct{ Bad; Gate }\nfunc (BadCarrier) Put(int) {}")]),
        ("private", vec![("bad.go", private), ("foreign/foreign.go", foreign)]),
        ("test file", vec![("bad_test.go", "package p\ntype BadCarrier struct{ Bad; Gate }\nfunc (BadCarrier) Put() {}")]),
        ("unread embed", vec![("bad.go", std)]),
        ("different builds", vec![
            ("bad_linux.go", "package p\ntype BadCarrier struct{ Bad; Gate }"),
            ("bad_windows.go", "package p\ntype BadCarrier struct{ Gate }\nfunc (BadCarrier) Put() {}"),
        ]),
    ] {
        let mut sources = vec![("call.go", root)];
        sources.extend(files);
        let got = program(&sources).ask("call.go", "x.M()");
        if got != (vec!["GoodLeaf call.go exact".into()], vec!["GoodLeaf".into()]) {
            misses.push(format!("{row}: {got:?}"));
        }
    }
    assert!(misses.is_empty(), "{}", misses.join("\n"));
}

#[test]
fn an_alias_keeps_the_embedded_interface_path() {
    let wrap = "package p
type Alias = J
type Wrap struct{ Alias }
func (Wrap) Put() {}
";
    program(&[("call.go", ROOT), ("wrap.go", wrap), ("leaf.go", LEAF)]).certain(
        "call.go",
        "x.M()",
        &["Leaf leaf.go"],
    );
}

// #1378: the promotion snapshot does not read the fields of this defined type.
#[test]
fn limit_defined_type_with_unread_underlying_fields() {
    let wrap = "package p
type Alias = J
type Original struct{ Alias }
type Wrap Original
func (Wrap) Put() {}
";
    program(&[("call.go", ROOT), ("wrap.go", wrap), ("leaf.go", LEAF)]).dropped(
        "call.go",
        "x.M()",
        "ExternalReceiver",
    );
}

#[test]
fn three_pairwise_compatible_hops_still_need_one_build() {
    let top = format!("//go:build a\n\n{}", WRAP.replace("{ J }", "{ K }"));
    let mid = "//go:build b

package p
type Mid struct{ J }
func (Mid) Extra() {}
";
    let types = "package p\ntype K interface{ M() string; Extra() }";
    let leaf = format!("//go:build !(a && b)\n\n{LEAF}");
    program(&[
        ("call.go", ROOT),
        ("types.go", types),
        ("own.go", OWN),
        ("wrap.go", &top),
        ("mid.go", mid),
        ("leaf.go", &leaf),
    ])
    .certain("call.go", "x.M()", &["Own own.go"]);
}

#[test]
fn forwarding_requires_array_identity_for_every_method() {
    let mut mismatches = Vec::new();
    for (name, outer, inner, leaf_method, carrier_method) in [
        (
            "called",
            "M() [Size]byte; Put()",
            "M() [Size]byte",
            "func (Leaf) M() [Size]byte { return [Size]byte{} }",
            "",
        ),
        (
            "leaf companion",
            "M(); Put()",
            "M(); Key() [Size]byte",
            "func (Leaf) M() {}\nfunc (Leaf) Key() [Size]byte { return [Size]byte{} }",
            "",
        ),
        (
            "carrier companion",
            "M(); Put(); Key() [Size]byte",
            "M()",
            "func (Leaf) M() {}",
            "func (Wrap) Key() [Size]byte { return [Size]byte{} }",
        ),
    ] {
        for same in [false, true] {
            let qualified = |text: &str| text.replace("Size", "size.Size");
            let call = if name == "called" { "return " } else { "" };
            let result = if name == "called" {
                " [size.Size]byte"
            } else {
                ""
            };
            let source = format!(
                "package p\nimport \"example/wide\"\nvar _ = size.Size\n\
                 type I interface {{ {} }}\nfunc Param(x I){result} {{ {call}x.M() }}\n\
                 func Assert(x any){result} {{ {call}x.(I).M() }}\n",
                qualified(outer)
            );
            let imported = if same { "wide" } else { "short" };
            let implementation = format!(
                "package ext\nimport \"example/{imported}\"\nvar _ = size.Size\n\
                 type Wrap struct{{ J }}\nfunc (Wrap) Put() {{}}\n\
                 type Leaf struct{{}}\n{}\n{}\n",
                qualified(leaf_method),
                qualified(carrier_method)
            );
            // Keep J's required length wide in the leaf rows. The outer and
            // embedded method can then agree even when the leaf cannot supply it.
            let inner_file = format!(
                "package ext\nimport \"example/wide\"\nvar _ = size.Size\ntype J interface {{ {} }}\n",
                qualified(inner)
            );
            let p = program(&[
                ("call.go", &source),
                ("ext/body.go", &implementation),
                ("ext/inner.go", &inner_file),
                ("wide/size.go", "package size\nconst Size = 32"),
                ("short/size.go", "package size\nconst Size = 16"),
            ]);
            let expected = if same {
                (vec!["Leaf ext/body.go exact".into()], vec!["Leaf".into()])
            } else {
                (vec!["drop ExternalReceiver".into()], Vec::new())
            };
            for call in ["x.M()", "x.(I).M()"] {
                let got = p.ask("call.go", call);
                if got != expected {
                    mismatches.push(format!("{name}, same={same}, {call}: {got:?}"));
                }
            }
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

#[test]
fn forwarding_packages_must_fit_one_program() {
    let mut mismatches = Vec::new();
    let calls = format!("{ROOT}\nfunc Assert(v any) string {{ return v.(I).M() }}\n");
    let same_directory = "app/leaf.go";
    let other_directory = "tool/leaf.go";
    for (name, caller, file, leaf, expected) in [
        (
            "two commands",
            "main",
            other_directory,
            LEAF.replace("package p", "package main"),
            false,
        ),
        (
            "library and command",
            "p",
            other_directory,
            LEAF.replace("package p", "package main"),
            true,
        ),
        (
            "two clauses",
            "p",
            same_directory,
            format!(
                "//go:build ignore\n\n{}",
                LEAF.replace("package p", "package main")
            ),
            false,
        ),
        ("same clause", "p", same_directory, LEAF.into(), true),
    ] {
        let src = format!("{calls}{}", WRAP.trim_start_matches("package p\n"))
            .replace("package p", &format!("package {caller}"));
        let own = OWN.replace("package p", &format!("package {caller}"));
        let p = program(&[("app/call.go", &src), ("app/own.go", &own), (file, &leaf)]);
        let mut targets = vec!["Own app/own.go exact".into()];
        let mut listed = vec!["Own".into()];
        if expected {
            targets.insert(0, format!("Leaf {file} exact"));
            listed.insert(0, "Leaf".into());
        }
        for call in ["x.M()", "v.(I).M()"] {
            let got = p.ask("app/call.go", call);
            if got != (targets.clone(), listed.clone()) {
                mismatches.push(format!("{name}, {call}: {got:?}"));
            }
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

#[test]
fn an_external_test_can_use_its_package() {
    let source = format!(
        "{ROOT}{}{}",
        WRAP.trim_start_matches("package p\n"),
        LEAF.trim_start_matches("package p\n")
    );
    let test = "package p_test
import \"example/app\"
func Param(x p.I) string { return x.M() }
func Assert(x any) string { return x.(p.I).M() }
";
    let p = program(&[("app/call.go", &source), ("app/call_test.go", test)]);
    for call in ["x.M()", "x.(p.I).M()"] {
        p.certain("app/call_test.go", call, &["Leaf app/call.go"]);
    }
}

#[test]
fn local_assertion_manifest_reports_the_resolvers_bodies() {
    let mut mismatches = Vec::new();
    for forwarded in [false, true] {
        let source = format!(
            "{ROOT}
type Op interface {{ Extra() }}
func (Own) Extra() {{}}
func F(x Op) string {{
    if v, ok := x.(I); ok {{ return v.M() }}
    return \"\"
}}
"
        );
        let mut files = vec![("call.go", source.as_str()), ("own.go", OWN)];
        if forwarded {
            files.extend([("wrap.go", WRAP), ("leaf.go", LEAF)]);
            files.push(("extra.go", "package p\nfunc (Wrap) Extra() {}"));
        }
        let got = program(&files).ask("call.go", "v.M()");
        if got != (vec!["Own own.go exact".into()], vec!["Own".into()]) {
            mismatches.push(format!("forwarded={forwarded}: {got:?}"));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

#[test]
fn forwarding_commands_must_share_one_entry_point() {
    let caller = "package main
type I interface { M() string; Put() }
type J interface { M() string }
type Wrap struct{ J }
func (Wrap) Put() {}
type Own struct{}
func (Own) M() string { return \"own\" }
func (Own) Put() {}
func Call(x I) string { return x.M() }
func Assert(x any) string { return x.(I).M() }
func main() { println(Call(Wrap{Own{}}), Assert(Wrap{Own{}})) }
";
    let helper = "package main
type Leaf struct{}
func (Leaf) M() string { return \"leaf\" }
";
    let tag = "//go:build ignore\n\n";
    let caller = format!("{tag}{caller}");
    let mut mismatches = Vec::new();
    for (name, second_entry, expected) in [
        (
            "two standalone commands",
            "func main() { println(Leaf{}.M()) }\n",
            vec!["Own"],
        ),
        ("one two-file command", "", vec!["Leaf", "Own"]),
    ] {
        let helper = format!("{tag}{helper}{second_entry}");
        let p = program(&[("gen_a.go", &caller), ("gen_b.go", &helper)]);
        let targets: Vec<_> = expected
            .iter()
            .map(|owner| {
                let file = if *owner == "Leaf" {
                    "gen_b.go"
                } else {
                    "gen_a.go"
                };
                format!("{owner} {file} exact")
            })
            .collect();
        let manifest: Vec<_> = expected.iter().map(|owner| owner.to_string()).collect();
        for call in ["x.M()", "x.(I).M()"] {
            let got = p.ask("gen_a.go", call);
            if got != (targets.clone(), manifest.clone()) {
                mismatches.push(format!("{name}, {call}: {got:?}"));
            }
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}
