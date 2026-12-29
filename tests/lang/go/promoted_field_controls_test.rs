//! Calls behind an embed that keep the answer they had without the reader of promoted fields
//! (#1180): each expected answer is the one of the base, whole.

use super::call_answers::{reviewed_answer, vetted, Files, Program};
use super::promoted_field_test::TYPES;

const USE: &str = "p/use.go";
const DROP_EXTERNAL: &str = "drop ExternalReceiver";
const DROP_COLLISION: &str = "drop MultiOwnerCollision";

fn built(source: &str, extra: Files, tags: &[&str]) -> Program {
    let mut files = vec![TYPES, (USE, source)];
    files.extend_from_slice(extra);
    vetted(&files, tags)
}

/// Each call of `file` has exactly this answer: targets, then the drop reason, and no site in
/// the manifest.
#[track_caller]
fn keeps(program: &Program, file: &str, calls: &[(&str, &[&str])]) {
    for (call, expected) in calls {
        let expected: Vec<String> = expected.iter().map(|t| t.to_string()).collect();
        assert_eq!(program.ask(file, call), (expected, Vec::new()), "{call}");
    }
}

// The older faults of the written path. A promoted call does not take them over.

#[test]
fn control_a_type_name_that_changes_with_the_build() {
    let use_go = "package p\n\nimport . \"example/q\"\n\nvar _ = Keep\n\ntype Result = Choice\n\n\
         type Item struct{}\n\nfunc (Item) M() {}\n\ntype Base struct{ F Result }\n\n\
         type S struct{ Base }\n\nfunc (s S) G() {\n\ts.F.M()\n}\n";
    let q = "package q\n\nfunc Keep() {}\n\ntype Other struct{}\n\nfunc (Other) M() {}\n";
    let flip = "//go:build flip\n\npackage q\n\ntype Choice = Other\n";
    let choice = "//go:build !flip\n\npackage p\n\ntype Choice = Item\n";
    let program = built(
        use_go,
        &[("q/q.go", q), ("q/flip.go", flip), ("p/choice.go", choice)],
        &["", "flip"],
    );
    keeps(&program, USE, &[("s.F.M()", &["Item p/use.go nameonly"])]);
}

#[test]
fn control_a_method_that_exists_in_one_build() {
    let use_go = "package p\n\ntype Impl struct{}\n\nfunc (Impl) M() {}\n\n\
         type T struct{ Impl }\n\ntype Base struct{ F T }\n\ntype S struct{ Base }\n\n\
         func (s S) G() {\n\ts.F.M()\n}\n";
    let direct = "//go:build direct\n\npackage p\n\nfunc (T) M() {}\n";
    let program = built(use_go, &[("p/direct.go", direct)], &["", "direct"]);
    keeps(&program, USE, &[("s.F.M()", &["Impl p/use.go nameonly"])]);

    let test = "package p\n\nfunc (T) M() {}\n";
    let program = built(use_go, &[("p/direct_test.go", test)], &[""]);
    keeps(&program, USE, &[("s.F.M()", &["Impl p/use.go nameonly"])]);
}

// Bases that are not admitted.

/// The other type that the spelling of `NewS` names.
const OTHER_S: &str = "type SBase struct{ store *Store }\n\ntype S struct{ SBase }\n\n\
    type ABase struct{ store Shop }\n\ntype Actual struct{ ABase }\n\n\
    func NewS() Actual { return Actual{} }\n\n";

#[test]
fn a_value_that_is_no_literal() {
    let source = format!(
        "package p\n\n{OTHER_S}\
         type Server struct{{ SBase }}\n\n\
         func f1() {{\n\tvar a = NewS()\n\ta.store.Get()\n}}\n\
         func f2() {{\n\tb := NewS()\n\tb.store.Get()\n}}\n\
         func f3(s *Server) {{\n\tc := s\n\tc.store.Get()\n}}\n\
         func f4(v any) {{\n\td := v.(*Server)\n\td.store.Get()\n}}\n\
         func f5(v any) {{\n\tswitch e := v.(type) {{\n\tcase *Server:\n\t\te.store.Get()\n\t}}\n}}\n\
         var pkg = &Server{{}}\n\n\
         func f6() {{\n\tpkg.store.Get()\n}}\n\
         func f7(ss []*Server) {{\n\tfor _, r := range ss {{\n\t\tr.store.Get()\n\t}}\n}}\n\
         func f8(m map[string]*Server) {{\n\tif h, ok := m[\"a\"]; ok {{\n\t\th.store.Get()\n\t}}\n}}\n\
         func mk() *Server {{ return nil }}\n\n\
         func f9() {{\n\ti := mk()\n\ti.store.Get()\n}}\n\
         func f10(c chan *Server) {{\n\tfor j := range c {{\n\t\tj.store.Get()\n\t}}\n}}\n"
    );
    let program = built(&source, &[], &[""]);
    keeps(
        &program,
        USE,
        &[
            // The result of a function has the type that its declaration writes.
            ("a.store.Get()", &["Shop p/types.go exact"]),
            ("b.store.Get()", &["Shop p/types.go exact"]),
            ("c.store.Get()", &[DROP_COLLISION]),
            ("d.store.Get()", &[DROP_COLLISION]),
            ("e.store.Get()", &[DROP_COLLISION]),
            // A package variable has the type of its value.
            ("pkg.store.Get()", &["Store p/types.go exact"]),
            // The value comes out of an element (`element_receiver_test.rs`).
            ("r.store.Get()", &["Store p/types.go exact"]),
            ("h.store.Get()", &["Store p/types.go exact"]),
            ("i.store.Get()", &["Store p/types.go exact"]),
            ("j.store.Get()", &[DROP_COLLISION]),
        ],
    );
}

/// `s := a` in an inner block is another variable, of another type.
#[test]
fn control_a_copy_that_shadows_a_parameter() {
    let source = format!(
        "package p\n\n{OTHER_S}\
         type Server struct{{ SBase }}\n\n\
         func f(s Server, a Actual) {{\n\t{{\n\t\ts := a\n\t\ts.store.Get()\n\t}}\n\t_ = s\n}}\n"
    );
    let program = built(&source, &[], &[""]);
    keeps(&program, USE, &[("s.store.Get()", &[DROP_COLLISION])]);
}

#[test]
fn control_a_parenthesized_literal() {
    let source = "package p\n\ntype Base struct{ log Logger }\ntype Server struct{ Base }\n\n\
         func run() {\n\tif j := (&Server{}); j != nil {\n\t\tj.log.Info()\n\t}\n}\n";
    keeps(
        &built(source, &[], &[""]),
        USE,
        &[("j.log.Info()", &[DROP_COLLISION])],
    );
}

#[test]
fn control_local_and_generic_types_and_a_struct_literal_type() {
    let source = "package p\n\ntype Base struct{ store *Store }\n\ntype Server struct{ Base }\n\n\
         type Gen[T any] struct{ Base }\n\n\
         func f1() {\n\ttype Server struct{ store *Shop }\n\tvar a Server\n\ta.store.Get()\n}\n\
         func f2(b Server) {\n\ttype Store struct{}\n\tvar _ Store\n\tb.store.Get()\n}\n\
         func (g *Gen[T]) m() {\n\tg.store.Get()\n}\n\
         func f3(c Gen[int]) {\n\tc.store.Get()\n}\n\
         func f4() {\n\td := struct{ Base }{}\n\td.store.Get()\n}\n";
    let program = built(source, &[], &[""]);
    keeps(
        &program,
        USE,
        &[
            ("a.store.Get()", &[DROP_EXTERNAL]),
            ("b.store.Get()", &[DROP_EXTERNAL]),
            // The receiver of a generic type, whose embed is a plain one.
            ("g.store.Get()", &["Store p/types.go exact"]),
            ("c.store.Get()", &["Store p/types.go exact"]),
            ("d.store.Get()", &[DROP_EXTERNAL]),
        ],
    );
}

#[test]
fn control_three_names() {
    let source = "package p\n\ntype C struct{ st *Store }\n\ntype B struct{ c C }\n\n\
         type Base struct{ b B }\n\ntype Server struct{ Base }\n\n\
         func f(s Server) {\n\ts.b.c.st.Get()\n}\n";
    let program = built(source, &[], &[""]);
    keeps(&program, USE, &[("s.b.c.st.Get()", &[DROP_COLLISION])]);
}

// Embeds that are not proved.

const CALLS: &str = "func (s *Server) own() {\n\ts.store.Get()\n}\n\n\
    func param(v Server) {\n\tv.store.Get()\n}\n";

/// The base's answers from the own receiver and from the parameter of `CALLS`.
#[track_caller]
fn keeps_both(program: &Program) {
    keeps(
        program,
        USE,
        &[
            ("s.store.Get()", &[DROP_COLLISION]),
            ("v.store.Get()", &[DROP_EXTERNAL]),
        ],
    );
}

#[test]
fn control_an_embed_declared_once_per_build() {
    let linux = "//go:build x\n\npackage p\n\ntype Base struct{ store *Store }\n";
    let other = "//go:build !x\n\npackage p\n\ntype Base struct{ store Shop }\n";
    let source = format!("package p\n\ntype Server struct{{ Base }}\n\n{CALLS}");
    let extra = [("p/base_x.go", linux), ("p/base_other.go", other)];
    let program = built(&source, &extra, &["", "x"]);
    keeps_both(&program);
}

#[test]
fn control_an_embed_that_is_an_alias_with_two_targets() {
    let types = "package p\n\ntype B1 struct{ store *Store }\n\ntype B2 struct{ store Shop }\n";
    let linux = "//go:build x\n\npackage p\n\ntype B = B1\n";
    let other = "//go:build !x\n\npackage p\n\ntype B = B2\n";
    let source = format!("package p\n\ntype Server struct{{ B }}\n\n{CALLS}");
    let extra = [
        ("p/base.go", types),
        ("p/b_x.go", linux),
        ("p/b_other.go", other),
    ];
    let program = built(&source, &extra, &["", "x"]);
    keeps_both(&program);
}

/// With the tag, the embed is the `Base` of the dot import.
#[test]
fn control_an_embed_that_a_dot_import_brings_in_one_build() {
    let base = "//go:build !x\n\npackage p\n\ntype Base struct{ Data *Store }\n";
    let q = "package q\n\ntype Marker struct{}\n";
    let q_x = "//go:build x\n\npackage q\n\ntype Deposit struct{}\n\nfunc (*Deposit) Get() {}\n\n\
         type Base struct{ Data *Deposit }\n";
    let source = "package p\n\nimport . \"example/q\"\n\nvar _ Marker\n\n\
         type Server struct{ Base }\n\n\
         func (s *Server) own() {\n\ts.Data.Get()\n}\n\n\
         func param(v Server) {\n\tv.Data.Get()\n}\n";
    let extra = [("p/base.go", base), ("q/q.go", q), ("q/q_x.go", q_x)];
    let program = built(source, &extra, &["", "x"]);
    keeps(
        &program,
        USE,
        &[
            ("s.Data.Get()", &[DROP_COLLISION]),
            ("v.Data.Get()", &[DROP_EXTERNAL]),
        ],
    );
}

/// With the tag, `N` is a struct with the field, one level nearer than `Mid.Base.log`.
#[test]
fn control_a_field_two_levels_down_beside_an_embed_of_a_predeclared_name() {
    let source = "package p\n\ntype Base struct{ log Logger }\n\ntype Mid struct{ Base }\n\n\
         type Server struct {\n\tMid\n\tN\n}\n\n\
         func (s *Server) own() {\n\ts.log.Info()\n}\n\n\
         func param(v Server) {\n\tv.log.Info()\n}\n";
    let n = "package p\n\ntype N int\n";
    let x = "//go:build x\n\npackage p\n\ntype int = Fields\n\ntype Fields struct{ log Half }\n";
    let program = built(source, &[("p/n.go", n), ("p/x.go", x)], &["", "x"]);
    keeps(
        &program,
        USE,
        &[
            ("s.log.Info()", &[DROP_COLLISION]),
            ("v.log.Info()", &[DROP_EXTERNAL]),
        ],
    );
}

#[test]
fn control_a_private_name_of_another_package_beside_a_deeper_field() {
    let q = "package q\n\ntype Other struct{}\n\nfunc (*Other) Get() {}\n\n\
         type Base struct{ store *Other }\n\nfunc (b Base) Use() { b.store.Get() }\n";
    let source = "package p\n\nimport \"example/q\"\n\ntype Own struct{ store *Store }\n\n\
         type Mid struct{ Own }\n\n\
         type Server struct {\n\tq.Base\n\tMid\n}\n\n\
         func (s *Server) own() {\n\ts.store.Get()\n}\n\n\
         func param(v Server) {\n\tv.store.Get()\n}\n";
    let program = built(source, &[("q/q.go", q)], &[""]);
    keeps_both(&program);
}

#[test]
fn control_an_embed_that_is_an_alias_or_generic() {
    let q = "package q\n\ntype Store struct{}\n\nfunc (*Store) Get() {}\n\n\
         type Base struct{ Data *Store }\n";
    let source = "package p\n\nimport \"example/q\"\n\ntype B = q.Base\n\n\
         type Server struct{ B }\n\n\
         type Gen[T any] struct{ store *Store }\n\ntype Other struct{ Gen[int] }\n\n\
         func (s *Server) own() {\n\ts.Data.Get()\n}\n\n\
         func param(v Server) {\n\tv.Data.Get()\n}\n\n\
         func generic(g Other) {\n\tg.store.Get()\n}\n";
    let program = built(source, &[("q/q.go", q)], &[""]);
    keeps(
        &program,
        USE,
        &[
            ("s.Data.Get()", &[DROP_COLLISION]),
            ("v.Data.Get()", &[DROP_EXTERNAL]),
            ("g.store.Get()", &[DROP_EXTERNAL]),
        ],
    );
}

/// `Base.Gen` would lead to `Wrong.M`. The direct embed hides it, even when the
/// embed's type cannot be settled. Compare the full baseline at both path positions.
#[test]
fn control_an_embed_name_hides_the_promoted_name_even_with_comments() {
    let q = "package q\n\ntype Gen[T any] struct{}\n\nfunc (Gen[T]) M() {}\n";
    let qual = "package qual\n\ntype Gen struct{}\n\nfunc (Gen) M() {}\n";
    let wrong = "package p\n\ntype Wrong struct{}\n\nfunc (Wrong) M() {}\n";
    let local_gen = "type Gen[T any] struct{ Right }";
    let import_q = "import \"example/q\"";
    let import_qual = "import \"example/qual\"";
    let fallback = "Right p/use.go nameonly";
    let mut answers = Vec::new();
    let mut expected = Vec::new();
    for (imports, local, embed, target) in [
        ("", local_gen, "Gen[int]", fallback),
        ("", local_gen, "Gen /* element type */ [int]", fallback),
        ("", local_gen, "*Gen[int]", fallback),
        ("", local_gen, "*Gen /* element type */ [int]", fallback),
        ("", local_gen, "* /* c */ Gen[int]", fallback),
        ("", local_gen, "Gen /* a.b [ */ [int]", fallback),
        // An instance whose generic type declares the method.
        (import_q, "", "q.Gen[int]", "Gen[T] q/q.go exact"),
        (import_q, "", "q./* after dot */Gen[int]", fallback),
        (import_q, "", "q.Gen /* element type */ [int]", fallback),
        (import_q, "", "q /* c */ .Gen[int]", fallback),
        (import_q, "", "* /* c */ q./* c */Gen[int]", fallback),
        (import_qual, "", "qual.Gen", "Gen qual/qual.go exact"),
        (import_qual, "", "qual./* after dot */Gen", fallback),
    ] {
        let source = format!(
            "package p\n\n{imports}\n\ntype Right struct{{}}\n\nfunc (Right) M() {{}}\n\n\
             {local}\n\ntype Base struct{{ Gen Wrong }}\n\n\
             type S struct{{ {embed}; Base }}\ntype Outer struct{{ s S }}\n\n\
             func (v S) first() {{\n\tv.Gen.M()\n}}\n\n\
             func (o Outer) second() {{\n\to.s.Gen.M()\n}}\n"
        );
        let program = built(
            &source,
            &[("q/q.go", q), ("qual/qual.go", qual), ("p/wrong.go", wrong)],
            &[""],
        );
        for call in ["v.Gen.M()", "o.s.Gen.M()"] {
            answers.push((embed, call, program.ask(USE, call)));
            expected.push((embed, call, (vec![target.to_string()], Vec::new())));
        }
    }
    assert_eq!(answers, expected);
}

/// The file of `Base` is not loaded: the call keeps the base's answer. With every file, it is
/// as in a full build.
#[test]
fn control_a_review_without_the_file_of_the_embed() {
    let base = "package p\n\ntype Base struct{ store *Store }\n";
    let source = format!(
        "package p\n\nimport \"strings\"\n\nvar _ = strings.ToUpper\n\n\
         type Server struct{{ Base }}\n\n{CALLS}"
    );
    let files = [TYPES, ("p/base.go", base), (USE, source.as_str())];
    let full = vetted(&files, &[""]);
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("go.mod"), "module example\n\ngo 1.22\n").unwrap();
    for (path, text) in files {
        std::fs::create_dir_all(root.path().join(path).parent().unwrap()).unwrap();
        std::fs::write(root.path().join(path), text).unwrap();
    }
    for call in ["s.store.Get()", "v.store.Get()"] {
        let all = [USE, "p/base.go", "p/types.go"];
        let found = reviewed_answer(root.path(), &all, &["p/base.go"], (USE, &source, call));
        assert_eq!(found, full.ask(USE, call), "{call}: every file");
        let part = [USE, "p/types.go"];
        let found = reviewed_answer(root.path(), &part, &["p/base.go"], (USE, &source, call));
        let reason = if call.starts_with('s') {
            DROP_COLLISION
        } else {
            DROP_EXTERNAL
        };
        let expected = (vec![reason.to_string()], Vec::new());
        assert_eq!(found, expected, "{call}: without the file");
    }
    full.direct(USE, "s.store.Get()", "Store p/types.go");
    full.direct(USE, "v.store.Get()", "Store p/types.go");
}

// The last step: `admit_new_receiver`.

#[test]
fn control_a_field_of_a_type_outside_the_repository_and_a_func_field() {
    let other = "package p\n\ntype Own struct{}\n\nfunc (Own) Len() int { return 0 }\n\
         func (Own) Lock() {}\n";
    let source = "package p\n\nimport (\n\t\"bytes\"\n\t\"sync\"\n)\n\n\
         type F struct{ Do func() }\n\n\
         type Base struct {\n\tbuf *bytes.Buffer\n\tmu  *sync.Mutex\n\tf   F\n}\n\n\
         type Server struct{ Base }\n\n\
         func (s *Server) own() {\n\ts.buf.Len()\n\ts.mu.Lock()\n\ts.f.Do()\n}\n\n\
         func param(v *Server) {\n\tv.buf.Len()\n\tv.mu.Lock()\n\tv.f.Do()\n}\n";
    let program = built(source, &[("p/own.go", other)], &[""]);
    keeps(
        &program,
        USE,
        &[
            ("s.buf.Len()", &["Own p/own.go nameonly"]),
            ("s.mu.Lock()", &["Own p/own.go nameonly"]),
            ("s.f.Do()", &["drop UnknownName"]),
            ("v.buf.Len()", &[DROP_EXTERNAL]),
            ("v.mu.Lock()", &[DROP_EXTERNAL]),
            ("v.f.Do()", &[DROP_EXTERNAL]),
        ],
    );
}

#[test]
fn control_an_interface_that_nobody_implements() {
    let source = "package p\n\ntype Nobody interface {\n\tGone()\n\tLeft()\n}\n\n\
         type Alone struct{}\n\nfunc (Alone) Gone() {}\n\n\
         type Base struct{ n Nobody }\n\ntype Server struct{ Base }\n\n\
         func (s *Server) own() {\n\ts.n.Gone()\n}\n\n\
         func param(v Server) {\n\tv.n.Gone()\n}\n";
    let program = built(source, &[], &[""]);
    keeps(
        &program,
        USE,
        &[
            ("s.n.Gone()", &["Alone p/use.go nameonly"]),
            ("v.n.Gone()", &[DROP_EXTERNAL]),
        ],
    );
}

const LAST: &str = "type Base struct{ t T }\n\ntype Server struct{ Base }\n\n\
    func (s *Server) own() {\n\ts.t.M()\n}\n\n\
    func param(v Server) {\n\tv.t.M()\n}\n";

/// The base's answers from the own receiver, and `ExternalReceiver` from the parameter.
#[track_caller]
fn keeps_last(program: &Program, own: &[&str]) {
    keeps(
        program,
        USE,
        &[("s.t.M()", own), ("v.t.M()", &[DROP_EXTERNAL])],
    );
}

#[test]
fn control_the_last_type_declared_once_per_build() {
    let x = "//go:build x\n\npackage p\n\ntype T struct{}\n\nfunc (T) M() {}\n";
    let other = "//go:build !x\n\npackage p\n\ntype T struct{}\n\nfunc (T) M() {}\n";
    let source = format!("package p\n\n{LAST}");
    let program = built(&source, &[("p/t_x.go", x), ("p/t_o.go", other)], &["", "x"]);
    keeps_last(&program, &["T p/t_o.go nameonly", "T p/t_x.go nameonly"]);
}

#[test]
fn control_the_last_method_declared_once_per_build() {
    let t = "package p\n\ntype T struct{}\n";
    let x = "//go:build x\n\npackage p\n\nfunc (T) M() {}\n";
    let other = "//go:build !x\n\npackage p\n\nfunc (T) M() {}\n";
    let source = format!("package p\n\n{LAST}");
    let extra = [("p/t.go", t), ("p/m_x.go", x), ("p/m_o.go", other)];
    let program = built(&source, &extra, &["", "x"]);
    keeps_last(&program, &["T p/m_o.go nameonly", "T p/m_x.go nameonly"]);
}

#[test]
fn control_the_last_type_that_a_dot_import_brings_in_one_build() {
    let t = "//go:build !x\n\npackage p\n\ntype T struct{}\n\nfunc (T) M() {}\n";
    let q = "package q\n\ntype Marker struct{}\n";
    let q_x = "//go:build x\n\npackage q\n\ntype T struct{}\n\nfunc (T) M() {}\n";
    let source = format!("package p\n\nimport . \"example/q\"\n\nvar _ Marker\n\n{LAST}");
    let extra = [("p/t.go", t), ("q/q.go", q), ("q/q_x.go", q_x)];
    let program = built(&source, &extra, &["", "x"]);
    keeps_last(&program, &["T p/t.go nameonly", "T q/q_x.go nameonly"]);
}

/// `q.A` implements `I`; `S.M` alone does not, so no new receiver may drop it.
#[test]
fn control_a_possible_target_that_the_interface_does_not_have_stays() {
    let q = "package q\n\ntype A struct{}\n\nfunc (A) M() {}\n\nfunc (A) N() {}\n";
    let source = "package p\n\ntype I interface {\n\tM()\n\tN()\n}\n\n\
         type Base struct{ F I }\n\ntype S struct{ Base }\n\n\
         func (s *S) M() {\n\ts.F.M()\n}\n";
    let program = built(source, &[("q/q.go", q)], &[""]);
    keeps(&program, USE, &[("s.F.M()", &["S p/use.go nameonly"])]);
}

/// Declared methods are compared by spelling: an array length in any method refuses.
#[test]
fn control_an_interface_with_an_array_length() {
    let api = "package api\n\nconst Size = 32\n\ntype I interface{ M([Size]byte) }\n\n\
         type Good struct{}\n\nfunc (Good) M([Size]byte) {}\n\nvar _ I = Good{}\n";
    let bad = "package bad\n\nconst Size = 64\n\ntype Bad struct{}\n\n\
         func (Bad) M([Size]byte) {}\n";
    let source = "package p\n\nimport \"example/api\"\n\ntype Base struct{ I api.I }\n\n\
         type S struct{ Base }\n\n\
         func (s S) run() {\n\tvar seed [api.Size]byte\n\ts.I.M(seed)\n}\n";
    let program = built(source, &[("api/api.go", api), ("bad/bad.go", bad)], &[""]);
    keeps(&program, USE, &[("s.I.M(seed)", &[DROP_COLLISION])]);
}

/// `[3]Elem` and `[03]Elem` are one type, `['@']Elem` and `['~']Elem` are two: the comparison by
/// spelling knows neither, so a number is refused as a name is.
#[test]
fn control_an_array_length_written_as_a_number_or_a_rune() {
    for (length, other) in [("3", "03"), ("32", "Size"), ("'@'", "'~'"), ("3.0", "4.0")] {
        let source = format!(
            "package p\n\ntype Elem struct{{}}\n\nconst Size = 32\n\n\
             type I interface{{ M([{length}]Elem) }}\n\n\
             type Match struct{{}}\n\nfunc (Match) M([{length}]Elem) {{}}\n\nvar _ I = Match{{}}\n\n\
             type Other struct{{}}\n\nfunc (Other) M([{other}]Elem) {{}}\n\n\
             type Base struct{{ F I }}\n\ntype S struct{{ Base }}\n\n\
             func (s S) promoted(seed [{length}]Elem) {{\n\ts.F.M(seed)\n}}\n\n\
             func (b Base) local(seed [{length}]Elem) {{\n\tx := b.F\n\tx.M(seed)\n}}\n"
        );
        let program = built(&source, &[], &[""]);
        for call in ["s.F.M(seed)", "x.M(seed)"] {
            keeps(&program, USE, &[(call, &[DROP_COLLISION])]);
        }
    }
}

/// A `_test.go` file declares the method's name on the level of the winner.
#[test]
fn control_a_test_method_on_a_level_above_the_promoted_one() {
    let types = "package p\n\ntype Leaf struct{}\n\nfunc (Leaf) M() {}\n\n\
         type Mid struct{ Leaf }\n\ntype Other struct{}\n\nfunc (Other) M() {}\n";
    let test = "package p\n\nfunc (Mid) M() {}\n";
    let source = "package p\n\ntype Base struct{ t Mid }\n\ntype S struct{ Base }\n\n\
         func (s S) run() {\n\ts.t.M()\n}\n";
    let extra = [("p/leaf.go", types), ("p/leaf_test.go", test)];
    let program = built(source, &extra, &[""]);
    keeps(&program, USE, &[("s.t.M()", &[DROP_COLLISION])]);
}
