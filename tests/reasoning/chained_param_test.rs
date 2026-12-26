//! A parameter that the function uses only inside a call chain, `db.QueryRow(id).Scan(&x)`, is
//! read as a whole there and has a definition (#1285).
//!
//! Rows as in `keyed_common.rs`: seed `@S`, sink `@K`, default walk. The verdict of main before
//! #1285 stands in each comment.

use super::keyed_common::{row, Verdict::*};

/// The caller: `d` is the seed, `get(d)` the call.
fn go(callee: &str) -> String {
    format!("package main\n\ntype T struct{{ Name string; In *T }}\n\nfunc c(src T) {{\n\td := src // @S\n\tget(d)\n}}\n\n{callee}\n")
}

fn py(callee: &str) -> String {
    format!("def c(src):\n    d = src  # @S\n    get(d)\n\n\n{callee}\n")
}

fn c(callee: &str) -> String {
    format!("{callee}\n\nvoid c(struct s *src) {{\n  struct s *d = src; // @S\n  get(d);\n}}\n")
}

fn rust(callee: &str) -> String {
    format!("fn c(src: T) {{\n    let d = src; // @S\n    get(d);\n}}\n\n{callee}\n")
}

macro_rules! rows {
    ($($(#[$doc:meta])* $name:ident, $file:literal, $source:expr, $verdict:expr;)*) => {
        $(row!($(#[$doc])* $name, $file, &$source, $verdict);)*
    };
}

rows! {
    /// Main: NotReached.
    go_query_and_scan, "m.go", go("func get(p T) {\n\tdb.QueryRow(p).Scan(&x) // @K\n}"), Reached;
    /// Main: NotReached.
    go_in_an_if_header, "m.go",
        go("func get(p T) {\n\tif err := db.QueryRow(\"q\", p).Scan(&x); err != nil { // @K\n\t\tstop(err)\n\t}\n}"), Reached;
    /// Main: NotReached.
    go_long_chain, "m.go", go("func get(p T) {\n\tdb.Table(\"t\").Where(p).Limit(1).Find(&x) // @K\n}"), Reached;
    /// A field of the result of a call. Main: NotReached.
    go_field_of_a_call, "m.go", go("func get(p T) {\n\tuse(wrap(p).Name) // @K\n}"), Reached;
    /// Main: NotReached.
    go_index_below_a_field, "m.go", go("func get(p T) {\n\tuse(m[p].Name) // @K\n}"), Reached;
    /// Main: NotReached.
    go_literal_below_a_method, "m.go", go("func get(p T) {\n\tBox{p}.Send() // @K\n}"), Reached;
    /// Main: NotReached.
    python_execute_and_fetch, "m.py", py("def get(p):\n    return db.execute(\"q\" + p).fetchone()  # @K"), Reached;
    /// Main: NotReached.
    python_filter_and_first, "m.py", py("def get(p):\n    return q.filter(p).order_by(1).first()  # @K"), Reached;
    /// Main: NotReached.
    python_keyword, "m.py", py("def get(p):\n    return q.filter(owner=p).first()  # @K"), Reached;
    /// Main: NotReached.
    python_awaited, "m.py", py("async def get(p):\n    return (await run(p)).rows  # @K"), Reached;
    /// Main: NotReached.
    python_operand, "m.py", py("def get(p):\n    return (\"q\" + p).strip()  # @K"), Reached;
    /// Main: NotReached.
    c_member_of_a_call, "m.c", c("int get(struct s *p) {\n  return find(p)->n; // @K\n}"), Reached;
    /// Main: NotReached.
    rust_method_on_a_call, "m.rs", rust("fn get(p: T) {\n    db.query(p).first(); // @K\n}"), Reached;

    // ---- Same before and after -----------------------------------------------------------------

    /// Main: Reached.
    go_plain_argument, "m.go", go("func get(p T) {\n\trow := db.QueryRow(p) // @K\n\tuse(row)\n}"), Reached;
    /// Only fields are read: no definition of the whole. Main: NotReached.
    go_fields_only, "m.go", go("func get(p T) {\n\tuse(p.Name) // @K\n}"), NotReached;
    /// Main: NotReached.
    go_fields_in_a_chain, "m.go", go("func get(p T) {\n\tdb.Where(p.Name).First(&x) // @K\n}"), NotReached;
    /// `(p).Name` and `(*p).Name` are field reads. Main: NotReached.
    go_parenthesized_field, "m.go", go("func get(p T) {\n\tuse((p).Name) // @K\n}"), NotReached;
    /// Main: NotReached.
    go_dereferenced_field, "m.go", go("func get(p *T) {\n\tuse((*p).Name) // @K\n}"), NotReached;
    /// The parameter is the start of the chain. Main: NotReached.
    go_own_method_chain, "m.go", go("func get(p T) {\n\tx := p.Open(1).Close() // @K\n\tuse(x)\n}"), NotReached;
    /// Main: NotReached.
    python_fields_only, "m.py", py("def get(p):\n    return q.filter(p.name).first()  # @K"), NotReached;
    /// Main: NotReached.
    python_own_method_chain, "m.py", py("def get(p):\n    return p.strip().lower()  # @K"), NotReached;
    /// Main: NotReached.
    c_cast_field, "m.c", c("int get(void *p) {\n  return ((struct s *)p)->n; // @K\n}"), NotReached;
    /// Main: NotReached.
    rust_fields_only, "m.rs", rust("fn get(p: T) {\n    db.query(p.name).first(); // @K\n}"), NotReached;
    /// The parameter stands in another function's chain. Main: NotReached.
    go_other_argument, "m.go", go("func get(p T) {\n\tdb.QueryRow(p).Scan(&x)\n\tuse(other) // @K\n}"), NotReached;
}
