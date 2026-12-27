//! A field that a Go struct has by an embed: `s.log` is `s.Base.log` (#1180).
//!
//! These calls gain a certain target; `promoted_field_controls_test.rs` holds the ones that
//! keep the answer they had. Each call is compared whole: every target with its grade, the drop
//! reason, and the implementers of the manifest. With `PRISM_GO_VET` set, every program is also
//! checked with `go vet`.

use super::call_answers::{vetted, Files, Program};

/// `Half` has `Info` but no `Sync`, and `Shop` has another `Get`.
pub(crate) const TYPES: (&str, &str) = (
    "p/types.go",
    "package p\n\ntype Logger interface {\n\tInfo()\n\tSync()\n}\n\n\
     type Good struct{}\n\nfunc (Good) Info() {}\nfunc (Good) Sync() {}\n\n\
     type Half struct{}\n\nfunc (Half) Info() {}\n\n\
     type Store struct{}\n\nfunc (*Store) Get() {}\n\n\
     type Shop struct{}\n\nfunc (Shop) Get() {}\n",
);

const INFO: &str = "Good p/types.go";
const GET: &str = "Store p/types.go";

const FIELDS: &str = "type Base struct {\n\tlog   Logger\n\tstore *Store\n}\n\n";

/// Asked from the method's own receiver and from a parameter.
const BOTH: &str = "func (s *Server) own() {\n\ts.log.Info()\n\ts.store.Get()\n}\n\n\
    func param(v *Server) {\n\tv.log.Info()\n\tv.store.Get()\n}\n";

const USE: &str = "p/use.go";

/// `use.go` with `body`, beside `types.go` and `extra`.
#[track_caller]
fn built(body: &str, extra: Files) -> Program {
    let source = format!("package p\n\n{body}");
    let mut files = vec![TYPES, (USE, source.as_str())];
    files.extend_from_slice(extra);
    vetted(&files, &[""])
}

/// The four calls of `BOTH` in `file` go to `info` by the interface and to `get`.
#[track_caller]
fn both(program: &Program, file: &str, info: &str, get: &str) {
    for name in ["s", "v"] {
        program.certain(file, &format!("{name}.log.Info()"), &[info]);
        program.direct(file, &format!("{name}.store.Get()"), get);
    }
}

#[test]
fn an_embed_of_the_package_by_value_or_pointer() {
    for embed in ["Base", "*Base"] {
        let body = format!("{FIELDS}type Server struct{{ {embed} }}\n\n{BOTH}");
        both(&built(&body, &[]), USE, INFO, GET);
    }
}

/// A package with types of the same names as the caller's, and a struct with exported fields.
/// Its `Logger` has one method more, so no type of the caller's implements it.
fn package(name: &str) -> String {
    format!(
        "package {name}\n\ntype Logger interface {{\n\tInfo()\n\tSync()\n\tClose()\n}}\n\n\
         type Good struct{{}}\n\nfunc (Good) Info() {{}}\nfunc (Good) Sync() {{}}\nfunc (Good) Close() {{}}\n\n\
         type Store struct{{}}\n\nfunc (*Store) Get() {{}}\n\n\
         type Base struct {{\n\tLog Logger\n\tSt  *Store\n}}\n"
    )
}

const EXPORTED: &str = "func (s *Server) own() {\n\ts.Log.Info()\n\ts.St.Get()\n}\n\n\
    func param(v *Server) {\n\tv.Log.Info()\n\tv.St.Get()\n}\n";

#[track_caller]
fn exported(program: &Program, info: &str, get: &str) {
    for name in ["s", "v"] {
        program.certain(USE, &format!("{name}.Log.Info()"), &[info]);
        program.direct(USE, &format!("{name}.St.Get()"), get);
    }
}

#[test]
fn an_embed_of_another_package_gives_its_own_types() {
    let body = format!("import \"example/q\"\n\ntype Server struct{{ *q.Base }}\n\n{EXPORTED}");
    let q = package("q");
    exported(
        &built(&body, &[("q/q.go", &q)]),
        "Good q/q.go",
        "Store q/q.go",
    );
}

#[test]
fn an_embed_can_be_an_alias_of_a_struct_literal() {
    let q = "package q\n\ntype F struct{}\n\nfunc (F) M() {}\n";
    let body = "import \"example/q\"\n\ntype Alias = struct{ F q.F }\n\
         type Server struct{ Alias }\n\nfunc (s Server) run() {\n\ts.F.M()\n}\n";
    built(body, &[("q/q.go", q)]).direct(USE, "s.F.M()", "F q/q.go");
}

#[test]
fn a_comment_in_the_supplier_or_in_an_unread_sibling_does_not_prevent_promotion() {
    for (supplier, sibling) in [
        ("Base", "Gen /* element type */ [int]"),
        ("* /* pointer */ Base", ""),
    ] {
        let body = format!(
            "{FIELDS}type Gen[T any] struct{{}}\n\n\
             type Server struct{{ {supplier}; {sibling} }}\n\n{BOTH}"
        );
        both(&built(&body, &[]), USE, INFO, GET);
    }
}

#[test]
fn integer_array_lengths_are_admitted_on_both_paths() {
    let body = "type Elem struct{}\n\n\
         type I interface{ M([3]Elem, [0x4]Elem, [1_0]Elem) }\n\n\
         type Match struct{}\n\nfunc (Match) M([3]Elem, [0x4]Elem, [1_0]Elem) {}\nvar _ I = Match{}\n\n\
         type Base struct{ F I }\ntype S struct{ Base }\n\n\
         func (s S) promoted(a [3]Elem, b [0x4]Elem, c [1_0]Elem) {\n\ts.F.M(a, b, c)\n}\n\n\
         func (b Base) local(a [3]Elem, c [0x4]Elem, d [1_0]Elem) {\n\tx := b.F\n\tx.M(a, c, d)\n}\n";
    let program = built(body, &[]);
    program.certain(USE, "s.F.M(a, b, c)", &["Match p/use.go"]);
    program.certain(USE, "x.M(a, c, d)", &["Match p/use.go"]);
}

#[test]
fn the_field_types_of_the_embed_come_from_a_third_package_under_an_alias() {
    let body = format!("import \"example/r\"\n\ntype Server struct{{ r.Base }}\n\n{EXPORTED}");
    let r = "package r\n\nimport t \"example/third\"\n\n\
         type Base struct {\n\tLog t.Logger\n\tSt  *t.Store\n}\n";
    let third = package("third");
    let program = built(&body, &[("r/r.go", r), ("third/third.go", &third)]);
    exported(&program, "Good third/third.go", "Store third/third.go");
}

#[test]
fn the_field_is_itself_an_embed() {
    let body = "type Base struct {\n\t*Store\n\tLogger\n}\n\ntype Server struct{ Base }\n\n\
         func (s *Server) own() {\n\ts.Logger.Info()\n\ts.Store.Get()\n}\n\n\
         func param(v *Server) {\n\tv.Logger.Info()\n\tv.Store.Get()\n}\n";
    let program = built(body, &[]);
    for name in ["s", "v"] {
        program.certain(USE, &format!("{name}.Logger.Info()"), &[INFO]);
        program.direct(USE, &format!("{name}.Store.Get()"), GET);
    }
}

#[test]
fn the_method_comes_from_an_embed_of_the_field_s_type() {
    let body = "import \"example/q\"\n\ntype St struct{ *q.Store }\n\n\
         type Base struct{ st St }\n\ntype Server struct{ Base }\n\n\
         func (s *Server) own() {\n\ts.st.Get()\n}\n\nfunc param(v Server) {\n\tv.st.Get()\n}\n";
    let q = package("q");
    let program = built(body, &[("q/q.go", &q)]);
    program.direct(USE, "s.st.Get()", "Store q/q.go");
    program.direct(USE, "v.st.Get()", "Store q/q.go");
}

/// An alias of a struct, and an interface defined over another.
#[test]
fn the_type_of_the_field_is_an_alias_or_a_defined_interface() {
    let body = "type T struct{}\n\nfunc (T) Run() {}\n\ntype Other struct{}\n\n\
         func (Other) Run() {}\n\ntype Result = T\n\ntype I interface{ Flush() }\n\n\
         type Impl struct{}\n\nfunc (Impl) Flush() {}\n\ntype J I\n\n\
         type Base struct {\n\tres Result\n\tj   J\n}\n\ntype Server struct{ Base }\n\n\
         func (s *Server) own() {\n\ts.res.Run()\n\ts.j.Flush()\n}\n\n\
         func param(v Server) {\n\tv.res.Run()\n\tv.j.Flush()\n}\n";
    let program = built(body, &[]);
    for name in ["s", "v"] {
        program.direct(USE, &format!("{name}.res.Run()"), "T p/use.go");
        program.certain(USE, &format!("{name}.j.Flush()"), &["Impl p/use.go"]);
    }
}

#[test]
fn an_unread_sibling_embed() {
    let body = format!(
        "import (\n\t\"bytes\"\n\n\t\"example/q\"\n)\n\n\
         type Server struct {{\n\tbytes.Buffer\n\tq.Base\n}}\n\n{EXPORTED}"
    );
    let q = package("q");
    exported(
        &built(&body, &[("q/q.go", &q)]),
        "Good q/q.go",
        "Store q/q.go",
    );
}

/// A field one level deeper loses in Go.
#[test]
fn a_sibling_that_has_the_name_one_level_deeper() {
    let body = format!(
        "{FIELDS}type Deep struct {{\n\tlog   Half\n\tstore Shop\n}}\n\n\
         type Mid struct{{ Deep }}\n\ntype Server struct {{\n\tMid\n\tBase\n}}\n\n{BOTH}"
    );
    both(&built(&body, &[]), USE, INFO, GET);
}

#[test]
fn a_struct_that_embeds_itself_and_the_fields() {
    let body = format!("{FIELDS}type Server struct {{\n\t*Server\n\tBase\n}}\n\n{BOTH}");
    both(&built(&body, &[]), USE, INFO, GET);
}

/// The private `log` of another package is another name.
#[test]
fn a_private_name_of_another_package_is_no_candidate() {
    let q = "package q\n\ntype Other struct{}\n\nfunc (Other) Info() {}\n\n\
         type Base struct{ log Other }\n\nfunc (b Base) Use() { b.log.Info() }\n";
    let body = "import \"example/q\"\n\ntype Own struct{ log Logger }\n\n\
         type Server struct {\n\tq.Base\n\tOwn\n}\n\n\
         func (s *Server) own() {\n\ts.log.Info()\n}\n\n\
         func param(v Server) {\n\tv.log.Info()\n}\n";
    let program = built(body, &[("q/q.go", q)]);
    program.certain(USE, "s.log.Info()", &[INFO]);
    program.certain(USE, "v.log.Info()", &[INFO]);
}

// Two names.

#[test]
fn the_first_of_two_names_is_promoted() {
    let body = "type Conf struct{ st *Store }\n\ntype Base struct{ conf Conf }\n\n\
         type Server struct{ Base }\n\n\
         func (s *Server) own() {\n\ts.conf.st.Get()\n}\n\n\
         func param(v *Server) {\n\tv.conf.st.Get()\n}\n";
    let program = built(body, &[]);
    program.direct(USE, "s.conf.st.Get()", GET);
    program.direct(USE, "v.conf.st.Get()", GET);
}

#[test]
fn the_second_of_two_names_is_promoted() {
    let body = format!(
        "{FIELDS}type Server struct{{ Base }}\n\ntype Holder struct{{ srv *Server }}\n\n\
         func (h *Holder) own() {{\n\th.srv.log.Info()\n}}\n\n\
         func param(v Holder) {{\n\tv.srv.log.Info()\n}}\n"
    );
    let program = built(&body, &[]);
    program.certain(USE, "h.srv.log.Info()", &[INFO]);
    program.certain(USE, "v.srv.log.Info()", &[INFO]);
}

#[test]
fn both_names_are_promoted() {
    let body = format!(
        "{FIELDS}type Inner struct{{ Base }}\n\ntype Wrap struct{{ in Inner }}\n\n\
         type K struct{{ *Wrap }}\n\n\
         func (k *K) own() {{\n\tk.in.store.Get()\n}}\n\n\
         func param(v K) {{\n\tv.in.store.Get()\n}}\n"
    );
    let program = built(&body, &[]);
    program.direct(USE, "k.in.store.Get()", GET);
    program.direct(USE, "v.in.store.Get()", GET);
}

// Bases.

#[test]
fn every_admitted_base() {
    let body = format!(
        "{FIELDS}type Server struct{{ Base }}\n\n\
         func f1() {{\n\ta := Server{{}}\n\ta.store.Get()\n}}\n\
         func f2() {{\n\tb := &Server{{}}\n\tb.store.Get()\n}}\n\
         func f3() {{\n\tvar c = Server{{}}\n\tc.store.Get()\n}}\n\
         func f4() {{\n\tvar d Server\n\td.store.Get()\n}}\n\
         func f5(e Server) {{\n\te.store.Get()\n}}\n\
         func f6() {{\n\tf := func(g Server) {{\n\t\tg.store.Get()\n\t}}\n\tf(Server{{}})\n}}\n\
         func (s *Server) lit() {{\n\tfunc() {{\n\t\ts.store.Get()\n\t}}()\n}}\n\
         func f7() (h Server) {{\n\th.store.Get()\n\treturn\n}}\n\
         func f8() {{\n\tvar i *Server\n\ti.log.Info()\n}}\n"
    );
    let program = built(&body, &[]);
    for call in [
        "a.store.Get()",
        "b.store.Get()",
        "c.store.Get()",
        "d.store.Get()",
        "e.store.Get()",
        "g.store.Get()",
        "s.store.Get()",
        "h.store.Get()",
    ] {
        program.direct(USE, call, GET);
    }
    program.certain(USE, "i.log.Info()", &[INFO]);
}

#[test]
fn literals_of_a_type_of_another_package() {
    let body = "import \"example/q\"\n\n\
         func f1() {\n\ta := q.Server{}\n\ta.St.Get()\n}\n\
         func f2() {\n\tvar b = &q.Server{}\n\tb.St.Get()\n}\n";
    let q = format!("{}\ntype Server struct{{ Base }}\n", package("q"));
    let program = built(body, &[("q/q.go", &q)]);
    program.direct(USE, "a.St.Get()", "Store q/q.go");
    program.direct(USE, "b.St.Get()", "Store q/q.go");
}

/// The structs are in a test file, and a test asks.
#[test]
fn structs_of_a_test_file_asked_by_a_test() {
    let test = format!("package p\n\n{FIELDS}type Server struct{{ Base }}\n\n{BOTH}");
    let program = vetted(&[TYPES, ("p/use_test.go", &test)], &[""]);
    both(&program, "p/use_test.go", INFO, GET);
}
