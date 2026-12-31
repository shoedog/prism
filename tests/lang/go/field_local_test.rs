//! A method called on a Go local that is taken from a field, or is a copy of another local
//! (#1257).
//!
//! The type of a Go local never changes, so `t.Stop()` after `t := s.t` calls what `s.t.Stop()`
//! calls. Each call is compared whole: every target with its grade, the drop reason, and the
//! implementers of the manifest. Every program compiles with `go vet ./...` (each tag set its
//! files name).

use super::call_answers::{program, reviewed_answer, Files, Program};
use super::test_support::load_graph;

mod interface_embeds;

const API: (&str, &str) = (
    "api/api.go",
    "package api\n\ntype T struct{ N int }\n\nfunc (*T) Run() {}\n\ntype R interface{ Do() }\n\n\
     type A struct{}\n\nfunc (A) Do() {}\n\ntype B struct{}\n\nfunc (*B) Do() {}\n\n\
     type Inner struct {\n\tT *T\n\tV T\n\tR R\n}\n\ntype Cmdable func()\n\n\
     func (Cmdable) Ping() {}\n\ntype Client struct{ Cmdable }\n",
);

/// The caller's package. Its own `T` and `Other` are never a target unless a test says so.
const TYPES: (&str, &str) = (
    "a/types.go",
    "package a\n\nimport \"example/api\"\n\ntype T struct{}\n\nfunc (*T) Run() {}\n\n\
     type Other struct{}\n\nfunc (Other) Run()  {}\nfunc (Other) Ping() {}\n\n\
     type S struct {\n\tt   *api.T\n\tin  api.Inner\n\tpin *api.Inner\n\tr   api.R\n\tc   *api.Client\n}\n",
);

const API_RUN: &str = "T api/api.go";
const A_DO: &str = "A api/api.go";
const B_DO: &str = "B api/api.go";
const PING: &str = "Cmdable api/api.go";
const COLLIDE: &str = "MultiOwnerCollision";

fn built(body: &str, extra: &[(&str, &str)]) -> Program {
    let source = format!("package a\n\n{body}");
    let mut files: Vec<(&str, &str)> = vec![API, TYPES, ("a/use.go", &source)];
    files.extend_from_slice(extra);
    program(&files)
}

/// Every call of `use.go` has the certain target `target`, and no site in the manifest.
#[track_caller]
fn all_direct(program: &Program, target: &str, calls: &[&str]) {
    for call in calls {
        program.direct("a/use.go", call, target);
    }
}

/// The certain targets among `answer`, without the drop reason.
fn certain_of(answer: (Vec<String>, Vec<String>)) -> Vec<String> {
    let mut targets = answer.0;
    targets.retain(|target| target.ends_with(" exact"));
    targets
}

// The programs of the reviews.

fn vet(root: &std::path::Path, files: Files, tags: &[&str]) {
    if std::env::var_os("PRISM_GO_VET").is_some() {
        for tag in tags {
            let output = std::process::Command::new("go")
                .args(["vet", "-tags", tag, "./..."])
                .current_dir(root)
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
}

fn vetted_program(files: Files, tags: &[&str]) -> Program {
    if std::env::var_os("PRISM_GO_VET").is_some() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("go.mod"), "module example\n\ngo 1.22\n").unwrap();
        for (path, source) in files {
            let path = root.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, source).unwrap();
        }
        vet(root.path(), files, tags);
    }
    program(files)
}

fn array_interface(extra: &str, requirements: &str, called_arg: &str, other_method: &str) {
    let api = format!(
        "package api\n\nconst Size = 32\n{extra}\n\n\
         type I interface{{ {requirements} }}\n\n\
         type Good struct{{}}\n\nfunc (Good) M({called_arg}) {{}}\n{other_method}\n\n\
         var _ I = Good{{}}\n"
    );
    let bad = format!(
        "package bad\n\nconst Size = 64\n{extra}\n\n\
         type Bad struct{{}}\n\nfunc (Bad) M({called_arg}) {{}}\n{}\n",
        other_method.replace("(Good)", "(Bad)")
    );
    let user = format!(
        "package p\n\nimport \"example/api\"\n\n\
         type S struct{{ I api.I }}\n\nfunc (s S) run() {{\n\tvar seed {seed}\n\t\
         x := s.I\n\tx.M(seed)\n\ts.I.M(seed)\n}}\n",
        seed = match called_arg {
            "[Size]byte" => "[api.Size]byte",
            "Block" => "api.Block",
            other => other,
        }
    );
    let built = vetted_program(
        &[
            ("api/api.go", &api),
            ("bad/bad.go", &bad),
            ("p/p.go", &user),
        ],
        &[""],
    );
    // Main's answer compares the two declared signatures by spelling.
    built.certain(
        "p/p.go",
        "s.I.M(seed)",
        &["Bad bad/bad.go", "Good api/api.go"],
    );
    built.dropped("p/p.go", "x.M(seed)", COLLIDE);
}

#[test]
fn a_field_local_interface_with_an_array_parameter_keeps_the_earlier_answer() {
    array_interface("", "M([Size]byte)", "[Size]byte", "");
}

#[test]
fn an_array_parameter_of_another_method_also_refuses_the_interface() {
    array_interface(
        "",
        "M(int); N([Size]byte)",
        "int",
        "func (Good) N([Size]byte) {}",
    );
}

#[test]
fn an_array_parameter_of_an_embedded_interface_also_refuses_the_interface() {
    array_interface(
        "type Parent interface{ N([Size]byte) }",
        "M(int); Parent",
        "int",
        "func (Good) N([Size]byte) {}",
    );
}

#[test]
fn an_array_parameter_behind_an_alias_also_refuses_the_interface() {
    array_interface("type Block = [Size]byte", "M(Block)", "Block", "");
}

#[test]
fn slices_maps_and_type_arguments_keep_their_certain_targets() {
    for argument in ["[]byte", "map[string]int", "Box[int]"] {
        let source = format!(
            "package p\n\ntype Box[T any] struct{{ value T }}\n\n\
             type I interface{{ M({argument}) }}\n\ntype Good struct{{}}\n\n\
             func (Good) M({argument}) {{}}\n\nvar _ I = Good{{}}\n\n\
             type S struct{{ I I }}\n\nfunc (s S) run(seed {argument}) {{\n\t\
             x := s.I\n\tx.M(seed)\n}}\n"
        );
        let built = vetted_program(&[("p/p.go", &source)], &[""]);
        built.certain("p/p.go", "x.M(seed)", &["Good p/p.go"]);
    }
}

const INFO_OTHER: (&str, &str) = (
    "q/other.go",
    "//go:build !special\n\npackage q\n\ntype Hidden = More\n\n\
     type Decoy struct{}\n\nfunc (Decoy) Meta() {}\n",
);

const INFO_SPECIAL: (&str, &str) = (
    "q/special.go",
    "//go:build special\n\npackage q\n\ntype Hidden interface{}\n",
);

fn hidden_embed(info: &str, use_go: &str, special: bool) -> Program {
    let types = format!(
        "package q\n\n{info}\n\ntype More interface{{ Extra() }}\n\n\
         type Good struct{{}}\n\nfunc (Good) Meta() {{}}\nfunc (Good) Extra() {{}}\n\n\
         var _ Info = Good{{}}\n"
    );
    let user =
        format!("package a\n\nimport \"example/q\"\n\ntype S struct{{ i q.Info }}\n\n{use_go}");
    let mut files = vec![("q/q.go", types.as_str()), INFO_OTHER, ("a/a.go", &user)];
    let tags: &[&str] = if special {
        files.push(INFO_SPECIAL);
        &["", "special"]
    } else {
        &[""]
    };
    vetted_program(&files, tags)
}

#[test]
fn unread_interface_embed_refuses_a_field_local() {
    let built = hidden_embed(
        "type Info interface{ Hidden; Meta() }",
        "func (s *S) Local() {\n\tt := s.i\n\tt.Meta()\n\ts.i.Meta()\n}\n\n\
         func Written(j q.Info) { j.Meta() }\n",
        true,
    );
    // Known limits (#1299): written field selectors and interface parameters keep both targets.
    let written = ["Decoy q/other.go", "Good q/q.go"];
    built.certain("a/a.go", "s.i.Meta()", &written);
    built.certain("a/a.go", "j.Meta()", &written);
    built.dropped("a/a.go", "t.Meta()", COLLIDE);
}

#[test]
fn unread_interface_embed_refuses_a_copied_field_local() {
    let built = hidden_embed(
        "type Info interface{ Hidden; Meta() }",
        "func (s *S) Copy() {\n\tt := s.i\n\tu := t\n\tu.Meta()\n}\n",
        true,
    );
    built.dropped("a/a.go", "u.Meta()", COLLIDE);
}

#[test]
fn unread_interface_embed_refuses_a_parameter_field_local() {
    let built = hidden_embed(
        "type Info interface{ Hidden; Meta() }",
        "func Local(s *S) {\n\tt := s.i\n\tt.Meta()\n}\n",
        true,
    );
    built.dropped("a/a.go", "t.Meta()", COLLIDE);
}

#[test]
fn unread_interface_embed_one_level_deeper_refuses_a_field_local() {
    let built = hidden_embed(
        "type Info interface{ Mid }\ntype Mid interface{ Hidden; Meta() }",
        "func (s *S) Local() {\n\tt := s.i\n\tt.Meta()\n}\n",
        true,
    );
    built.dropped("a/a.go", "t.Meta()", COLLIDE);
}

#[test]
fn without_the_alternative_interface_declaration_the_field_local_stays_dropped() {
    let built = hidden_embed(
        "type Info interface{ Hidden; Meta() }",
        "func (s *S) Local() {\n\tt := s.i\n\tt.Meta()\n}\n",
        false,
    );
    built.dropped("a/a.go", "t.Meta()", COLLIDE);
}

#[test]
fn field_local_interfaces_with_readable_embeds_stay_certain() {
    let user = "package a\n\nimport \"example/q\"\n\ntype S struct{ i q.Info }\n\n\
                func (s *S) Local() {\n\tt := s.i\n\tt.Meta()\n}\n";
    let more = "package more\n\ntype More interface{ Extra() }\n";
    for (import, declarations) in [
        ("", "type Info interface{ More; Meta() }"),
        (
            "import \"example/more\"",
            "type Info interface{ more.More; Meta() }",
        ),
        (
            "import \"example/more\"",
            "type Info interface{ Mid }\ntype Mid interface{ more.More; Meta() }",
        ),
    ] {
        let q = format!(
            "package q\n\n{import}\n\n{declarations}\n\ntype More interface{{ Extra() }}\n\n\
             type Good struct{{}}\n\nfunc (Good) Meta() {{}}\nfunc (Good) Extra() {{}}\n\n\
             type Decoy struct{{}}\n\nfunc (Decoy) Meta() {{}}\n\nvar _ Info = Good{{}}\n"
        );
        let built = vetted_program(
            &[("a/a.go", user), ("q/q.go", &q), ("more/more.go", more)],
            &[""],
        );
        built.certain("a/a.go", "t.Meta()", &["Good q/q.go"]);
    }
}

#[test]
fn a_field_local_with_a_standard_library_embed_keeps_the_earlier_answer() {
    let source = "package p\n\nimport \"fmt\"\n\ntype Info interface{ fmt.Stringer; Meta() }\n\n\
                  type Good struct{}\n\nfunc (Good) String() string { return \"\" }\n\
                  func (Good) Meta() {}\n\nvar _ Info = Good{}\n\n\
                  type Decoy struct{}\n\nfunc (Decoy) String() string { return \"\" }\n\n\
                  type S struct{ i Info }\n\nfunc (s *S) Local() {\n\tt := s.i\n\tt.Meta()\n}\n";
    let built = vetted_program(&[("p/p.go", source)], &[""]);
    built.possible("p/p.go", "t.Meta()", &["Good p/p.go"]);
}

const PROMOTED_FIELD_CALLS: &str = "package p\n\ntype S struct{ Mid }\n\n\
     type H struct{ F S }\n\nfunc (h H) run() {\n\tx := h.F\n\tx.M()\n\th.F.M()\n}\n";
const PROMOTED_FIELD_TYPES: &str = "package p\n\ntype Deep struct{}\n\n\
     type Leaf struct{ Deep }\n\nfunc (Leaf) M() {}\n\n\
     type Mid struct{ Leaf }\n\ntype Other struct{}\n";

#[test]
fn a_test_method_on_a_nearer_embed_refuses_the_field_local_promotion() {
    let built = vetted_program(
        &[
            ("p/p.go", PROMOTED_FIELD_CALLS),
            ("p/types.go", PROMOTED_FIELD_TYPES),
            ("p/p_test.go", "package p\n\nfunc (Mid) M() {}\n"),
        ],
        &[""],
    );
    // Main's answer ignores Mid.M in the test build of p.go.
    built.direct("p/p.go", "h.F.M()", "Leaf p/types.go");
    built.dropped("p/p.go", "x.M()", COLLIDE);
}

#[test]
fn a_test_field_on_a_nearer_embed_refuses_the_field_local_promotion() {
    // Mid's test variant hides the method promoted through the separate Branch embed.
    let user = "package p\n\ntype S struct {\n\tMid\n\tBranch\n}\n\n\
         type H struct{ F S }\n\nfunc (h H) run() {\n\tx := h.F\n\tx.M()\n\th.F.M()\n}\n";
    let ordinary = "//go:build !shadow\n\npackage p\n\ntype Mid struct{}\n";
    let test = "//go:build shadow\n\npackage p\n\ntype Mid struct{ M func() }\n";
    let types = "package p\n\ntype Branch struct{ Leaf }\n\n\
         type Leaf struct{}\n\nfunc (Leaf) M() {}\n\n\
         type Other struct{}\n\nfunc (Other) M() {}\n";
    let built = vetted_program(
        &[
            ("p/p.go", user),
            ("p/types.go", types),
            ("p/mid.go", ordinary),
            ("p/mid_test.go", test),
        ],
        &["", "shadow"],
    );
    // Main's answer ignores the test field on Mid.
    built.direct("p/p.go", "h.F.M()", "Leaf p/types.go");
    built.dropped("p/p.go", "x.M()", COLLIDE);
}

#[test]
fn field_local_promotion_survives_test_methods_off_its_path_or_below_the_winner() {
    for test in [
        "",
        "package p\n\nfunc (Deep) M() {}\n",
        "package p\n\nfunc (Other) M() {}\n",
        "package p_test\n\ntype Mid struct{}\n\nfunc (Mid) M() {}\n",
    ] {
        let mut files = vec![
            ("p/p.go", PROMOTED_FIELD_CALLS),
            ("p/types.go", PROMOTED_FIELD_TYPES),
        ];
        if !test.is_empty() {
            files.push(("p/p_test.go", test));
        }
        vetted_program(&files, &[""]).direct("p/p.go", "x.M()", "Leaf p/types.go");
    }
}

#[test]
fn the_selected_promoted_method_can_itself_be_in_a_test_file() {
    let types = "package p\n\ntype Other struct{}\n\nfunc (Other) M() {}\n";
    let test = format!(
        "{PROMOTED_FIELD_CALLS}\n\n\
         type Mid struct{{ Leaf }}\n\ntype Leaf struct{{}}\n\nfunc (Leaf) M() {{}}\n"
    );
    vetted_program(&[("p/types.go", types), ("p/p_test.go", &test)], &[""]).direct(
        "p/p_test.go",
        "x.M()",
        "Leaf p/p_test.go",
    );
}

/// The type of a name is its declared one, not the spelling of the function that made it.
#[test]
fn a_local_from_a_result_is_never_typed_by_the_functions_name() {
    let use_go = "package p\n\ntype Right struct{}\n\nfunc (Right) Run() {}\n\n\
         type Actual struct{ field Right }\n\nfunc NewS() Actual { return Actual{} }\n\n\
         func plain() {\n\tvar s = NewS()\n\tx := s.field\n\tx.Run()\n}\n\
         func short() {\n\ts := NewS()\n\ty := s.field\n\ty.Run()\n}\n\
         func parenthesized() {\n\tvar s = (NewS())\n\tz := s.field\n\tz.Run()\n}\n";
    let other = "package p\n\ntype Wrong struct{}\n\nfunc (Wrong) Run() {}\n\n\
         type S struct{ field Wrong }\n";
    let built = program(&[("p/use.go", use_go), ("p/other.go", other)]);
    for call in ["x.Run()", "y.Run()", "z.Run()"] {
        built.direct("p/use.go", call, "Right p/use.go");
    }
}

/// `(T).M` stands only in a tagged file, so another build calls the promoted `Impl.M`.
#[test]
fn a_method_declared_in_a_tagged_file_is_not_certain_for_other_builds() {
    let types = "package p\n\ntype Impl struct{}\n\nfunc (Impl) M() {}\n\n\
         type T struct{ Impl }\n\ntype U struct{ F T }\n";
    let direct = "//go:build direct\n\npackage p\n\nfunc (T) M() {}\n";
    let user = "package p\n\nfunc G(u U) {\n\tx := u.F\n\tx.M()\n}\n";
    // `Impl.M` in the caller's file, so today's answer is that possible target.
    let both = format!("{types}\nfunc G(u U) {{\n\tx := u.F\n\tx.M()\n}}\n");
    let files: Files = &[("p/direct.go", direct), ("p/use.go", &both)];
    program(files).possible("p/use.go", "x.M()", &["Impl p/use.go"]);
    // With the tag on the caller's file, one build and one target.
    let tagged = format!("//go:build direct\n\n{user}");
    let files: Files = &[
        ("p/types.go", types),
        ("p/direct.go", direct),
        ("p/use.go", &tagged),
    ];
    program(files).direct("p/use.go", "x.M()", "T p/direct.go");
}

/// `type error = Special` under a tag makes the field, or the parameter, another type there.
#[test]
fn a_tagged_alias_of_a_predeclared_name_gives_no_certain_target() {
    let types =
        "package p\n\ntype Special struct{}\n\nfunc (Special) Error() string { return \"\" }\n\n\
         type Other struct{}\n\nfunc (Other) Error() string { return \"\" }\n\n\
         type Holder struct{ field error }\n";
    let tagged = "//go:build special\n\npackage p\n\ntype error = Special\n";
    let user = "package p\n\nfunc G(h Holder) {\n\tx := h.field\n\t_ = x.Error()\n\t_ = h.field.Error()\n}\n\
         func H(e error) {\n\ty := e\n\t_ = y.Error()\n}\n";
    let built = program(&[
        ("p/types.go", types),
        ("p/tagged.go", tagged),
        ("p/use.go", user),
    ]);
    built.dropped("p/use.go", "x.Error()", COLLIDE);
    assert_eq!(certain_of(built.ask("p/use.go", "y.Error()")), [""; 0]);
    // The written call keeps today's answer, though it is one build's method.
    built.direct("p/use.go", "h.field.Error()", "Special p/types.go");
}

/// An alias whose chain has a tagged link names another type under the tag; `q` supplies it
/// there through a dot import. Untagged and without the dot import, the chain is one type.
#[test]
fn a_tagged_link_of_an_alias_chain_gives_no_certain_target() {
    let user = "package p\n\ntype Item struct{}\n\nfunc (Item) M() {}\n\n\
         func G(s S) {\n\tx := s.F\n\tx.M()\n\ts.F.M()\n}\n";
    let q = (
        "q/q.go",
        "package q\n\ntype Used struct{}\n\ntype Other struct{}\n\nfunc (Other) M() {}\n",
    );
    let flip = (
        "q/flip.go",
        "//go:build flip\n\npackage q\n\ntype Choice = Other\n",
    );
    let dotted = "package p\n\nimport . \"example/q\"\n\ntype Result = Choice\n\n\
         type S struct{ F Result }\n\nvar _ Used\n";
    let tagged = "//go:build !flip\n\npackage p\n\ntype Choice = Item\n";
    let built = program(&[
        q,
        flip,
        ("p/result.go", dotted),
        ("p/choice.go", tagged),
        ("p/use.go", user),
    ]);
    built.possible("p/use.go", "x.M()", &["Item p/use.go"]);
    built.direct("p/use.go", "s.F.M()", "Item p/use.go");

    let plain = "package p\n\ntype Result = Choice\n\ntype S struct{ F Result }\n";
    let untagged = "package p\n\ntype Choice = Item\n";
    let built = program(&[
        ("p/result.go", plain),
        ("p/choice.go", untagged),
        ("p/use.go", user),
    ]);
    built.direct("p/use.go", "x.M()", "Item p/use.go");
}

// Red: a local taken from a field, or copied.

#[test]
fn local_from_a_field() {
    let built = built(
        "import \"example/api\"\n\n\
         func (s *S) m1() {\n\tt1 := s.t\n\tt1.Run()\n}\n\
         func (s *S) m2() {\n\tt2 := s.in.T\n\tt2.Run()\n}\n\
         func (s *S) m3() {\n\tt3 := s.pin.V\n\tt3.Run()\n}\n\
         func (s *S) m4() {\n\tvar t4 = s.t\n\tt4.Run()\n}\n\
         func (s *S) m5() {\n\tt5 := (s.t)\n\tt5.Run()\n}\n\
         func (s *S) m6() {\n\tt6 := s.t\n\t(t6).Run()\n}\n\
         func (s *S) m7() {\n\tt7 := s.t\n\tu7 := t7\n\tu7.Run()\n}\n\
         func (s *S) m8() {\n\tp8 := &s.in.V\n\tp8.Run()\n}\n\
         func (s *S) m9() {\n\tv9 := *s.t\n\tv9.Run()\n}\n\
         func (s *S) m10() {\n\tin10 := s.pin\n\tin10.T.Run()\n}\n\
         func (s *S) m11() {\n\tt11 := s.t\n\tdefer t11.Run()\n}\n\
         func (s S) m12() {\n\tt12 := s.t\n\tt12.Run()\n}\n\
         func (s *S) m13() {\n\tp13 := &(s.in.V)\n\tp13.Run()\n}\n\
         func (s *S) m14() {\n\tin14 := s.pin\n\tin14.V.Run()\n}\n\
         var _ api.T\n",
        &[],
    );
    all_direct(
        &built,
        API_RUN,
        &[
            "t1.Run()",
            "t2.Run()",
            "t3.Run()",
            "t4.Run()",
            "t5.Run()",
            "(t6).Run()",
            "u7.Run()",
            "p8.Run()",
            "v9.Run()",
            "in10.T.Run()",
            "t11.Run()",
            "t12.Run()",
            "p13.Run()",
            "in14.V.Run()",
        ],
    );
}

#[test]
fn every_kind_of_base() {
    let built = built(
        "import \"example/api\"\n\n\
         func G(x int, s, u S) {\n\tt1 := u.in.T\n\tt1.Run()\n\t_, _ = x, s\n}\n\
         func F() {\n\tf := func(s *S) {\n\t\tt2 := s.t\n\t\tt2.Run()\n\t}\n\tf(nil)\n}\n\
         func H() (s S) {\n\tt3 := s.t\n\tt3.Run()\n\treturn\n}\n\
         func I() {\n\tvar s S\n\tt4 := s.t\n\tt4.Run()\n}\n\
         func J() {\n\ts := &S{}\n\tt5 := s.t\n\tt5.Run()\n}\n\
         func K(in *api.Inner) {\n\tt6 := in.T\n\tt6.Run()\n}\n\
         func L(t *api.T) {\n\tu7 := t\n\tu7.Run()\n}\n\
         func (s *S) M() {\n\tc := s\n\tu := c.pin\n\tv8 := u.T\n\tv8.Run()\n}\n\
         func N() {\n\tvar s S = S{}\n\tt9 := s.t\n\tt9.Run()\n}\n\
         func O() {\n\th := Holder{}\n\tapi := h.api\n\tapi.Run()\n}\n\
         func P() {\n\tvar s = S{}\n\tt10 := s.t\n\tt10.Run()\n}\n\
         func Q() {\n\tvar s *S\n\tt11 := s.t\n\tt11.Run()\n}\n\
         type Holder struct{ api *api.T }\n",
        &[],
    );
    all_direct(
        &built,
        API_RUN,
        &[
            "t1.Run()",
            "t2.Run()",
            "t3.Run()",
            "t4.Run()",
            "t5.Run()",
            "t6.Run()",
            "u7.Run()",
            "v8.Run()",
            "t9.Run()",
            "api.Run()",
            "t10.Run()",
            "t11.Run()",
        ],
    );
}

/// A literal of a type of this package or another, with or without `&`, in a `:=` or a `var`.
#[test]
fn a_literal_of_a_named_type() {
    let built = built(
        "import \"example/api\"\n\n\
         type Local struct{ T *api.T }\n\n\
         func f1() {\n\ta := api.Inner{}\n\tt1 := a.T\n\tt1.Run()\n}\n\
         func f2() {\n\tb := &api.Inner{}\n\tt2 := b.T\n\tt2.Run()\n}\n\
         func f3() {\n\tvar c = Local{}\n\tt3 := c.T\n\tt3.Run()\n}\n\
         func f4() {\n\td := &Local{}\n\tt4 := d.T\n\tt4.Run()\n}\n",
        &[],
    );
    all_direct(
        &built,
        API_RUN,
        &["t1.Run()", "t2.Run()", "t3.Run()", "t4.Run()"],
    );
}

#[test]
fn scopes() {
    let built = built(
        "func (s *S) b1() {\n\t{\n\t\ts := s.t\n\t\ts.Run()\n\t}\n}\n\
         func (s *S) b2() {\n\tif t1 := s.t; t1 != nil {\n\t\tt1.Run()\n\t}\n}\n\
         func (s *S) b3() {\n\tfor t2 := s.t; t2 != nil; {\n\t\tt2.Run()\n\t}\n}\n\
         func (s *S) b4() {\n\tswitch t3 := s.t; {\n\tdefault:\n\t\tt3.Run()\n\t}\n}\n\
         func (s *S) b5() {\n\tt4, n := s.t, 1\n\tt4.Run()\n\tt4, m := s.in.T, n\n\tt4 . Run()\n\t_ = m\n}\n\
         func (s *S) b6() {\n\tt5 := s.t\n\tfunc() {\n\t\tt5.Run()\n\t}()\n}\n\
         func (s *S) b7() {\n\tfunc() {\n\t\tt6 := s.t\n\t\tt6.Run()\n\t}()\n}\n\
         func (s *S) b8() {\n\tt7 := s.t\n\tfunc() {\n\t\tt7 := Other{}\n\t\tt7  .Run()\n\t}()\n\tt7.Run()\n}\n\
         func (s *S) b9() {\n\tt8 := s.t\n\tfunc(t8 *T) {\n\t\tt8  .Run()\n\t}(nil)\n\tt8.Run()\n}\n\
         func (s *S) b10(a, b S) {\n\tx, y := a.t, b.c\n\tx.Run()\n\ty.Ping()\n}\n",
        &[],
    );
    all_direct(
        &built,
        API_RUN,
        &[
            "s.Run()",
            "t1.Run()",
            "t2.Run()",
            "t3.Run()",
            "t4.Run()",
            "t4 . Run()",
            "t5.Run()",
            "t6.Run()",
            "t7.Run()",
            "t8.Run()",
            "x.Run()",
        ],
    );
    built.direct("a/use.go", "y.Ping()", PING);
    // The literal's own names keep their targets.
    built.direct("a/use.go", "t7  .Run()", "Other a/types.go");
    built.direct("a/use.go", "t8  .Run()", "T a/types.go");
}

#[test]
fn interfaces() {
    let built = built(
        "import \"example/api\"\n\n\
         func (s *S) i1() {\n\tr := s.r\n\tr.Do()\n}\n\
         func (s *S) i2() {\n\tr2 := s.pin.R\n\tr2.Do()\n}\n\
         func H(r api.R) {\n\tq := r\n\tq.Do()\n}\n\
         func (s *S) i3() {\n\tin := s.in\n\tin.R.Do()\n}\n",
        &[],
    );
    for call in ["r.Do()", "r2.Do()", "q.Do()", "in.R.Do()"] {
        built.certain("a/use.go", call, &[A_DO, B_DO]);
    }
}

/// `Other.Do(int)` is today's possible target of `r.Do()`. It does not implement `R`, so the
/// call would lose it: nothing changes.
#[test]
fn control_a_possible_target_that_the_interface_does_not_have_stays() {
    let built = built(
        "func (Other) Do(int) {}\n\n\
         func (s *S) i1() {\n\tr := s.r\n\tr.Do()\n}\n\
         func (s *S) i2() {\n\tr2 := s.pin.R\n\tr2.Do()\n}\n",
        &[],
    );
    for call in ["r.Do()", "r2.Do()"] {
        built.possible("a/use.go", call, &["Other a/use.go"]);
    }
}

// Equal to the written path.

#[test]
fn a_local_has_the_certain_targets_of_the_written_path() {
    let types = "package p\n\nimport \"sync\"\n\n\
         type W struct{}\n\n\
         type Base struct{ F *Leaf }\n\ntype Leaf struct{}\n\nfunc (*Leaf) M() {}\n\n\
         type Emb struct{ *Base }\n\n\
         type Inner struct{ T *Leaf }\n\ntype Holder struct{ Inner }\n\n\
         type I interface{ M() }\n\ntype Wraps struct{ I }\n\n\
         type Part struct{}\n\nfunc (Part) N() {}\n\n\
         type Whole interface {\n\tM()\n\tN()\n}\n\n\
         type L struct{}\n\nfunc (*L) Lock() {}\n\n\
         type Fn func()\n\nfunc (Fn) M() {}\n\n\
         type Real struct{}\n\nfunc (Real) M() {}\n\n\
         type Once = Real\n\ntype Twice = Once\n\n\
         type H struct {\n\tw W\n\te Emb\n\th Holder\n\tww Wraps\n\twh Whole\n\tmu *sync.Mutex\n\tfn Fn\n\tal Twice\n}\n";
    let m_linux = "package p\n\nfunc (W) M() {}\n";
    let m_other = "//go:build !linux\n\npackage p\n\nfunc (W) M() {}\n";
    let user = "package p\n\n\
         func (s *H) m1() {\n\ts.w.M()\n\tx := s.w\n\tx.M()\n}\n\
         func (s *H) m2() {\n\ts.e.F.M()\n\tt := s.e.F\n\tt.M()\n}\n\
         func m3(e Holder) {\n\tin := e.Inner\n\te.Inner.T.M()\n\tin.T.M()\n}\n\
         func (s *H) m4() {\n\ts.ww.M()\n\ty := s.ww\n\ty.M()\n}\n\
         func (s *H) m5() {\n\ts.wh.M()\n\tz := s.wh\n\tz.M()\n}\n\
         func (s *H) m6() {\n\ts.mu.Lock()\n\tmk := s.mu\n\tmk.Lock()\n}\n\
         func (s *H) m7() {\n\ts.fn.M()\n\tf := s.fn\n\tf.M()\n}\n\
         func (s *H) m8() {\n\ts.al.M()\n\ta := s.al\n\ta.M()\n}\n";
    let built = program(&[
        ("p/types.go", types),
        ("p/m_linux_amd64.go", m_linux),
        ("p/m_other.go", m_other),
        ("p/use.go", user),
    ]);
    for (written, local) in [
        ("s.w.M()", "x.M()"),
        ("e.Inner.T.M()", "in.T.M()"),
        ("s.wh.M()", "z.M()"),
        ("s.mu.Lock()", "mk.Lock()"),
        ("s.fn.M()", "f.M()"),
        ("s.al.M()", "a.M()"),
    ] {
        let written_certain = certain_of(built.ask("p/use.go", written));
        let local_certain = certain_of(built.ask("p/use.go", local));
        assert_eq!(local_certain, written_certain, "{local} beside {written}");
    }
    built.direct("p/use.go", "f.M()", "Fn p/types.go");
    built.direct("p/use.go", "a.M()", "Real p/types.go");
    built.direct("p/use.go", "in.T.M()", "Leaf p/types.go");
    assert_eq!(certain_of(built.ask("p/use.go", "x.M()")), [""; 0]);
    // `M` comes from the interface that `Wraps` embeds: read on the written path, not yet for a local.
    assert_eq!(certain_of(built.ask("p/use.go", "s.ww.M()")).len(), 5);
    assert_eq!(certain_of(built.ask("p/use.go", "y.M()")), [""; 0]);
    // `F` comes from the embed of `Emb`: read where it is written out, not yet for a local.
    built.direct("p/use.go", "s.e.F.M()", "Leaf p/types.go");
    assert_eq!(certain_of(built.ask("p/use.go", "t.M()")), [""; 0]);
}

/// A struct declared once per tag, and an alias: the written path and the local give none.
#[test]
fn control_a_type_declared_once_per_build_gives_no_certain_target() {
    let linux = "package p\n\ntype S struct{ t A }\n\ntype T = A\n";
    let other = "//go:build !linux\n\npackage p\n\ntype S struct{ t B }\n\ntype T = B\n";
    let types =
        "package p\n\ntype A struct{}\n\nfunc (A) M() {}\n\ntype B struct{}\n\nfunc (B) M() {}\n";
    let user = "package p\n\nfunc G(s S) {\n\tx := s.t\n\tx.M()\n\ts.t.M()\n}\n\
         func H(v T) {\n\ty := v\n\ty.M()\n}\n";
    let built = program(&[
        ("p/s_linux.go", linux),
        ("p/s_other.go", other),
        ("p/types.go", types),
        ("p/use.go", user),
    ]);
    for call in ["x.M()", "s.t.M()", "y.M()"] {
        assert_eq!(certain_of(built.ask("p/use.go", call)), [""; 0], "{call}");
    }
}

/// A type declared once, under a tag, can be certain when written. The local keeps today's
/// answer, because the name can mean another type in another build.
#[test]
fn control_a_tagged_type_keeps_the_answer_of_the_local() {
    let types = "//go:build linux\n\npackage p\n\ntype A struct{}\n\nfunc (A) M() {}\n\n\
         type Other struct{}\n\nfunc (Other) M() {}\n\ntype S struct{ t Named }\n";
    let tagged = "//go:build linux\n\npackage p\n\ntype Named = A\n";
    let user =
        "//go:build linux\n\npackage p\n\nfunc G(s S) {\n\tx := s.t\n\tx.M()\n\ts.t.M()\n}\n";
    let built = program(&[
        ("p/types.go", types),
        ("p/named.go", tagged),
        ("p/use.go", user),
    ]);
    built.direct("p/use.go", "s.t.M()", "A p/types.go");
    assert_eq!(certain_of(built.ask("p/use.go", "x.M()")), [""; 0]);
}

// Controls: type parameters.

#[test]
fn control_a_type_parameter_is_never_typed() {
    let types = "package p\n\ntype T struct{}\n\nfunc (T) Run() {}\n\ntype X struct{}\n\n\
         func (X) Run() {}\n\ntype RR interface{ Run() }\n\n\
         type G[T any] struct{ v T }\n\ntype HX struct{ g G[X] }\n\n\
         type GX = G[X]\n\ntype GR[T RR] struct{ v T }\n";
    let user = "package p\n\n\
         func F1(g G[X]) {\n\tt1 := g.v\n\tt1.Run()\n}\n\
         func F2(g GX) {\n\tt2 := g.v\n\tt2.Run()\n}\n\
         func F3(h HX) {\n\tt3 := h.g.v\n\tt3.Run()\n}\n\
         func (g *GR[T]) F4() {\n\tt4 := g.v\n\tt4.Run()\n}\n\
         func F5[T RR](x T) {\n\ty := x\n\ty.Run()\n}\n";
    let built = program(&[("p/types.go", types), ("p/use.go", user)]);
    for call in ["t1.Run()", "t2.Run()", "t3.Run()", "t4.Run()", "y.Run()"] {
        built.dropped("p/use.go", call, COLLIDE);
    }
}

// Controls: refused.

const REFUSE_TYPES: &str = "package p\n\ntype Hold struct{ t Leaf }\n\ntype Leaf struct{}\n\n\
     func (Leaf) M() {}\n\ntype Other struct{}\n\nfunc (Other) M() {}\n\n\
     type Holder struct{ F Leaf }\n\ntype Right struct{}\n\nfunc (Right) M() {}\n\n\
     type P *Right\n\ntype S struct {\n\tt Leaf\n\tp P\n\ts Hold\n}\n\n\
     type E struct{ S }\n";

fn refused(body: &str) -> Program {
    let source = format!("package p\n\n{body}");
    program(&[("p/types.go", REFUSE_TYPES), ("p/use.go", &source)])
}

/// The call keeps today's answer: no certain target.
#[track_caller]
fn none_certain(program: &Program, calls: &[&str]) {
    for call in calls {
        let found = certain_of(program.ask("p/use.go", call));
        assert_eq!(found, [""; 0], "{call}");
    }
}

#[test]
fn values_that_are_not_a_path_or_literal() {
    let built = refused(
        "func f1(v any) {\n\tx := v.(*Hold)\n\tt1 := x.t\n\tt1.M()\n}\n\
         func f2() {\n\tx := struct{ t Other }{}\n\tt2 := x.t\n\tt2.M()\n}\n\
         func f3() {\n\t_, h := 0, Holder{}\n\tx := h.F\n\tx.M()\n}\n\
         func f4() {\n\tvar _, h = 0, Holder{}\n\ty := h.F\n\ty.M()\n}\n\
         func f5(s S) {\n\tz := *s.p\n\tz.M()\n}\n\
         func f6() {\n\tx := []*S{{}}[0]\n\tt6 := x.t\n\tt6.M()\n}\n\
         func f7(m map[string]*S) {\n\tx, ok := m[\"a\"]\n\tif ok {\n\t\tt7 := x.t\n\t\tt7.M()\n\t}\n}\n\
         func f8(ss []*S) {\n\tfor _, x := range ss {\n\t\tt8 := x.t\n\t\tt8.M()\n\t}\n}\n\
         func mk() *S { return nil }\n\
         func f9() {\n\tx := mk()\n\tt9 := x.t\n\tt9.M()\n}\n\
         var global = &S{}\n\
         func f11() {\n\tg := global\n\tt11 := g.t\n\tt11.M()\n}\n\
         func f12() {\n\tt12 := global.t\n\tt12.M()\n}\n\
         func f13() {\n\tx := (Hold{})\n\tt13 := x.t\n\tt13.M()\n}\n\
         type G[T any] struct{ t Leaf }\n\
         func f14() {\n\tx := G[int]{}\n\tt14 := x.t\n\tt14.M()\n}\n\
         func f15(hs ...*S) {\n\tx := hs[0]\n\tt15 := x.t\n\tt15.M()\n}\n\
         func f16(c chan *S) {\n\tfor x := range c {\n\t\tt16 := x.t\n\t\tt16.M()\n\t}\n}\n\
         type Ss []*S\n\
         func f17(ss Ss) {\n\tx := ss[0]\n\tt17 := x.t\n\tt17.M()\n}\n",
    );
    none_certain(&built, &["t1.M()", "t2.M()", "z.M()", "t6.M()", "t16.M()"]);
    // The value comes out of an element or a result (`element_receiver_test.rs`,
    // `element_result_test.rs`), of an instance of a generic type (`generic_value_test.rs`), or of a
    // literal in parentheses or beside another value (`given_type_test.rs`).
    for call in [
        "x.M()", "y.M()", "t13.M()", "t7.M()", "t8.M()", "t9.M()", "t11.M()", "t12.M()", "t14.M()",
        "t15.M()", "t17.M()",
    ] {
        built.direct("p/use.go", call, "Leaf p/types.go");
    }
}

#[test]
fn control_a_function_value_and_a_promoted_field() {
    let built = refused(
        "func f1(s S) {\n\tf := s.t.M\n\tf()\n}\n\
         func f2(e E) {\n\tt2 := e.t\n\tt2.M()\n}\n",
    );
    none_certain(&built, &["f()", "t2.M()"]);
}

/// A local type of the owner's name, declared before the call, stands for another type.
#[test]
fn control_a_local_type_of_the_owners_name_refuses() {
    let built = refused("func f(s S) {\n\tt := s.t\n\ttype Leaf struct{}\n\tt.M()\n}\n");
    built.dropped("p/use.go", "t.M()", COLLIDE);
}

#[test]
fn control_a_local_with_a_written_type_keeps_its_answer() {
    let built = built(
        "import \"example/api\"\n\n\
         func (s *S) v() {\n\tvar t *api.T\n\tt = s.t\n\tt.Run()\n}\n",
        &[],
    );
    built.direct("a/use.go", "t.Run()", API_RUN);
}

/// Four declarations in all: the local of the call and every one behind it, the base's included.
#[test]
fn a_chain_of_at_most_four_declarations() {
    let built = built(
        "func (s *S) three() {\n\ta := s.t\n\tb := a\n\tc := b\n\tc.Run()\n}\n\
         func (s *S) four() {\n\td := s.t\n\te := d\n\tf := e\n\tg := f\n\tg.Run()\n}\n",
        &[],
    );
    built.direct("a/use.go", "c.Run()", API_RUN);
    built.dropped("a/use.go", "g.Run()", COLLIDE);
}

/// A method in a test file is not part of the build of a caller that is no test.
#[test]
fn control_a_method_in_a_test_file_is_not_certain_outside_tests() {
    let types = "package p\n\ntype Leaf struct{}\n\ntype Other struct{}\n\nfunc (Other) M() {}\n\n\
         type S struct{ t Leaf }\n";
    let method = "package p\n\nfunc (Leaf) M() {}\n";
    let user = "package p\n\nfunc G(s S) {\n\tx := s.t\n\tx.M()\n}\n";
    let built = program(&[
        ("p/types.go", types),
        ("p/leaf_test.go", method),
        ("p/use.go", user),
    ]);
    assert_eq!(certain_of(built.ask("p/use.go", "x.M()")), [""; 0]);
}

/// Declarations in a test file count for a caller in a test file of the same package.
#[test]
fn a_type_of_a_test_file_is_certain_for_a_test_caller() {
    let types = "package p\n\ntype Leaf struct{}\n\nfunc (Leaf) M() {}\n\ntype Other struct{}\n\n\
         func (Other) M() {}\n\ntype S struct{ t Leaf }\n";
    let user = "package p\n\nfunc G(s S) {\n\tx := s.t\n\tx.M()\n}\n";
    let built = program(&[("p/types_test.go", types), ("p/use_test.go", user)]);
    built.direct("p/use_test.go", "x.M()", "Leaf p/types_test.go");
}

/// A review that loads a part of the files never names another certain target than a full one.
#[test]
fn partial_review_never_names_another_certain_target() {
    let root = tempfile::tempdir().unwrap();
    let user = "package a\n\nfunc G(s S) {\n\tx := s.t\n\tx.Run()\n}\n";
    let files = [
        ("go.mod", "module example\n\ngo 1.22\n"),
        API,
        TYPES,
        ("a/use.go", user),
    ];
    for (path, source) in files {
        let path = root.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, source).unwrap();
    }
    let ask = ("a/use.go", user, "x.Run()");
    let full = certain_of(super::call_answers::answer(
        &load_graph(root.path()),
        user,
        "a/use.go",
        "x.Run()",
    ));
    assert_eq!(full, [format!("{API_RUN} exact")]);
    let all = ["a/use.go", "a/types.go", "api/api.go"];
    for reviewed in [
        &["a/use.go"][..],
        &["a/use.go", "a/types.go"],
        &["a/use.go", "api/api.go"],
        &all,
    ] {
        let found = certain_of(reviewed_answer(root.path(), reviewed, &[], ask));
        assert!(found.is_empty() || found == full, "{reviewed:?}: {found:?}");
    }
}

#[test]
fn diff_scoped_review_requires_a_loaded_package_only_for_an_embed() {
    use prism::api::{build_context, load_review_inputs, ReviewOptions};

    let root = tempfile::tempdir().unwrap();
    let body = "package p\ntype Good struct{}\nfunc (Good) Meta(s string) {\n\tprintln(s)\n}\n\
                type Decoy struct{}\nfunc (Decoy) Meta(int) {}\nvar _ Info = Good{}\n";
    let sibling = "package p\nconst defaultSize = 42\n";
    let mut options = ReviewOptions::new(root.path());
    options.no_cache = true;
    let mut observed = Vec::new();
    for embed in ["", "Hidden;"] {
        let user = format!(
            "package p\ntype Info interface{{ {embed} Meta(string) }}\ntype Hidden interface{{}}\n\
             type S struct{{ i Info }}\nfunc Run(s S) {{\n\tx := \"marker\"\n\tt := s.i\n\tt.Meta(x)\n}}\n"
        );
        let files = [
            ("go.mod", "module example\n\ngo 1.22\n"),
            ("use.go", user.as_str()),
            ("body.go", body),
            ("untouched.go", sibling),
        ];
        for (path, source) in files {
            std::fs::write(root.path().join(path), source).unwrap();
        }
        vet(root.path(), &files, &[""]);
        for full in [true, false] {
            let mut changed = vec![
                serde_json::json!({"file_path": "use.go", "modify_type": "Modified", "diff_lines": [6]}),
                serde_json::json!({"file_path": "body.go", "modify_type": "Modified", "diff_lines": [4]}),
            ];
            if full {
                changed.push(serde_json::json!({"file_path": "untouched.go", "modify_type": "Modified", "diff_lines": []}));
            }
            let diff = serde_json::json!({"files": changed}).to_string();
            let inputs = load_review_inputs(&options, &diff).unwrap();
            assert_eq!(inputs.sources.contains_key("untouched.go"), full);
            let built = build_context(&inputs, &options).unwrap();
            let cpg = &built.ctx.cpg;
            let targets = certain_of(super::call_answers::answer(
                &cpg.call_graph,
                &user,
                "use.go",
                "t.Meta(x)",
            ));
            let flow = cpg
                .taint_forward(&[("use.go".to_string(), 6)])
                .iter()
                .flat_map(|path| &path.edges)
                .any(|edge| edge.to.file == "body.go" && edge.to.line == 4);
            observed.push((embed, full, targets, flow));
        }
    }
    let good = vec!["Good body.go exact".to_string()];
    assert_eq!(
        observed,
        [
            ("", true, good.clone(), true),
            ("", false, good.clone(), true),
            ("Hidden;", true, good, true),
            ("Hidden;", false, vec![], false),
        ]
    );
}
