//! The arguments of a call in a chain, `db.QueryRow(id).Scan(&x)`, count like those of a plain
//! call (#1285): a parameter used only there has a definition, the value is handed back by
//! `return wrap(id).x`, and it reaches `row` in `row = (q.filter(id)<newline>.first())`.
//!
//! Rows as in `keyed_common.rs`: seed `@S`, sink `@K`, default walk. The verdict of main before
//! #1285 stands in each comment.

use super::keyed_common::{row, Verdict::*};

/// The result of `get(d)` is used on the sink row.
fn go_back(body: &str) -> String {
    format!("package main\n\nfunc c(src T) {{\n\td := src // @S\n\tv := get(d)\n\tuse(v) // @K\n}}\n\nfunc get(p T) T {{\n\t{body}\n}}\n")
}

fn py_back(body: &str) -> String {
    format!("def c(src):\n    d = src  # @S\n    v = get(d)\n    use(v)  # @K\n\n\ndef get(p):\n    {body}\n")
}

fn js_back(body: &str) -> String {
    format!("function c(src) {{\n  const d = src; // @S\n  const v = get(d);\n  use(v); // @K\n}}\n\nfunction get(p) {{\n  {body}\n}}\n")
}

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
    /// A query over several lines inside `with`. Main: Reached via the caller's shortcut.
    python_query_condition_in_a_with, "m.py",
        py_back("with s() as c:\n        row = list(\n            c.execute(\n                sel(1).where(T.id == p)\n            ).all()\n        )\n    return row"), Reached;
    /// The same with a plain call. Main: NotReached.
    python_condition_of_a_plain_call, "m.py",
        py_back("row = 0\n    if ok:\n        row = wrap(\n            T.id == p\n        )\n    return row"), Reached;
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
    python_execute_and_fetch, "m.py", py("def get(p):\n    return db.execute(\"q\" + p).fetchone()  # @K"), Reached;
    /// Main: NotReached.
    python_filter_and_first, "m.py", py("def get(p):\n    return q.filter(p).order_by(1).first()  # @K"), Reached;
    /// Main: NotReached.
    python_keyword, "m.py", py("def get(p):\n    return q.filter(owner=p).first()  # @K"), Reached;
    /// Main: NotReached.
    python_awaited, "m.py", py("async def get(p):\n    return (await run(p)).rows  # @K"), Reached;
    /// Main: NotReached.
    c_member_of_a_call, "m.c", c("int get(struct s *p) {\n  return find(p)->n; // @K\n}"), Reached;
    /// Main: NotReached.
    rust_method_on_a_call, "m.rs", rust("fn get(p: T) {\n    db.query(p).first(); // @K\n}"), Reached;

    // ---- A chain over several lines ------------------------------------------------------------

    /// Main: NotReached.
    python_wrapped_chain, "m.py",
        "def c(src, q):\n    d = src  # @S\n    v = (\n        q.filter(d)\n        .order_by(1)\n        .first()\n    )\n    use(v)  # @K\n", Reached;
    /// Main: NotReached.
    go_wrapped_chain, "m.go",
        "package main\n\nfunc c(src T) {\n\td := src // @S\n\tv := q.\n\t\tFind(d).\n\t\tFirst()\n\tuse(v) // @K\n}\n", Reached;

    // ---- The value is handed back --------------------------------------------------------------

    // Main: Reached, by the rule that the argument of a call that it does not follow stays in the
    // result. The call is followed now, so the `return` has to hand the value on.
    go_back_whole, "m.go", go_back("return db.Find(p).First()"), Reached;
    go_back_field, "m.go", go_back("return wrap(p).Name"), Reached;
    go_back_field_of_an_indexed_call, "m.go", go_back("return m[wrap(p)].Name"), Reached;
    go_back_through_a_wrapped_chain, "m.go",
        go_back("row := db.\n\t\tFind(p).\n\t\tFirst()\n\treturn row"), Reached;
    python_back_whole, "m.py", py_back("return q.filter(p).first()"), Reached;
    python_back_field, "m.py", py_back("return wrap(p).x.y"), Reached;
    python_back_awaited_field, "m.py", r#"from types import SimpleNamespace

async def wrap(p):
    return SimpleNamespace(x=p)

async def get(p):
    return (await wrap(p)).x

async def c(src):
    d = src  # @S
    pending = get(d)
    v = await pending
    print(v)  # @K
"#, Reached;
    python_back_through_a_wrapped_chain, "m.py",
        py_back("row = (\n        q.filter(p)\n        .first()\n    )\n    return row"), Reached;
    /// Main: NotReached (JS/TS followed the call before).
    js_back_field, "m.js", js_back("return wrap(p).x;"), Reached;
    /// Main: Reached. `p.Name` is a path, which the `return` reads as before.
    go_back_own_field, "m.go", go_back("return p.Name"), Reached;

    // A formal introduced by the chain rule cannot cut the caller's existing route.
    go_shortcut_json_decoder, "m.go", r#"package main
import ("encoding/json"; "fmt"; "strings")
func get(p string) string {
    var out string
    if err := json.NewDecoder(strings.NewReader(p)).Decode(&out); err != nil {
        panic(err)
    }
    return out
}
func main() {
    src := `"sentinel"` // @S
    v := get(src)
    fmt.Println(v) // @K
}
"#, Reached;
    go_shortcut_multi_assignment, "m.go", r#"package main
import ("bufio"; "fmt"; "strings")
func get(p string) string {
    row, err := bufio.NewReader(
        strings.NewReader(p),
    ).ReadString('\n')
    if err != nil {
        return ""
    }
    return row
}
func c(src string) {
    d := src // @S
    v := get(d)
    fmt.Println(v) // @K
}
"#, Reached;
    python_shortcut_starred, "m.py",
        py_back("row = (\n        '{}'.format(*p)\n        .strip()\n    )\n    return row"), Reached;
    python_shortcut_for_chain, "m.py",
        py_back("for row in (\n        os.path.basename(p)\n        .split(',')\n    ):\n        return row\n    return None"), Reached;
    python_shortcut_keyword_comparison, "m.py",
        py_back("row = q.filter(\n        cond=(Row.id == p)\n    ).first()\n    return row"), Reached;
    python_shortcut_parenthesized_attribute, "m.py",
        py_back("row = q.filter(\n        (Row.id) == p\n    ).first()\n    return row"), Reached;
    c_shortcut_multiline_field, "m.c", r#"struct Row { int n; };
struct Row *find(int);
int get(int p) {
    int n = find(
        p
    )->n;
    return n;
}
void c(int src) {
    int d = src; // @S
    int v = get(d);
    use(v); // @K
}
"#, Reached;
    cpp_shortcut_multiline_field, "m.cpp", r#"struct Row { int n; };
Row find(int);
int get(int p) {
    int n = find(
        p
    ).n;
    return n;
}
void c(int src) {
    int d = src; // @S
    int v = get(d);
    use(v); // @K
}
"#, Reached;
    rust_shortcut_multiline_field, "m.rs", r#"struct Row { x: i32 }
fn boxed(p: i32) -> Row { Row { x: p } }
fn get(p: i32) -> i32 {
    let v = boxed(
        p
    ).x;
    v
}
fn caller(src: i32) {
    let d = src; // @S
    let v = get(d);
    use_val(v); // @K
}
"#, Reached;
    python_ordinary_bare_read_still_suppresses, "m.py",
        py_back("note(p)\n    q.filter(p).first()\n    value = 'constant'\n    return value"), NotReached;

    // ---- Known limits: a read below a field access outside call arguments ----------------------

    // Such a read has no node of its own. A definition would end the walk in the callee, so the
    // parameter keeps none: the sink in the callee is missed, the result of the call is reached.
    known_limit_go_index, "m.go", go("func get(p T) {\n\tuse(m[p].Name) // @K\n}"), NotReached;
    known_limit_go_literal, "m.go", go("func get(p T) {\n\tuse(Box{p}.Name) // @K\n}"), NotReached;
    known_limit_python_format, "m.py", py("def get(p):\n    use(f\"q{p}\".encode())  # @K"), NotReached;
    known_limit_python_operand, "m.py", py("def get(p):\n    return (\"q\" + p).strip()  # @K"), NotReached;
    go_back_index, "m.go", go_back("return use(m[p].Name)"), Reached;
    go_back_literal, "m.go", go_back("return Box{p}.Name"), Reached;
    python_back_format, "m.py", py_back("return f\"q{p}\".encode()"), Reached;
    python_back_operand, "m.py", py_back("return (\"q\" + p).strip()"), Reached;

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
    /// Two comparisons in one: no builder makes an object of that. Main: NotReached.
    python_chained_comparison, "m.py",
        "def c(src, q):\n    d = src  # @S\n    v = (\n        q.check(\n            0 <= q.level <= d\n        )\n        .first()\n    )\n    use(v)  # @K\n", NotReached;
    /// One comparison there. Main: NotReached.
    python_one_comparison, "m.py",
        "def c(src, q):\n    d = src  # @S\n    v = (\n        q.check(\n            q.level <= d\n        )\n        .first()\n    )\n    use(v)  # @K\n", Reached;
    /// Main: NotReached.
    python_own_method_chain, "m.py", py("def get(p):\n    return p.strip().lower()  # @K"), NotReached;
    /// Main: NotReached.
    c_cast_field, "m.c", c("int get(void *p) {\n  return ((struct s *)p)->n; // @K\n}"), NotReached;
    /// Main: NotReached.
    rust_fields_only, "m.rs", rust("fn get(p: T) {\n    db.query(p.name).first(); // @K\n}"), NotReached;
    /// Known limit: a returned field counts as made from the whole call, as `t = row(p).label;
    /// return t` does on main. Main: NotReached.
    limit_python_returned_constant_field, "m.py",
        "class Row:\n    def __init__(self, payload, label):\n        self.payload = payload\n        self.label = label\n\n\ndef row(p):\n    return Row(p, 'constant')\n\n\ndef get(p):\n    note(p)\n    return row(p).label\n\n\ndef c(src):\n    d = src  # @S\n    v = get(d)\n    use(v)  # @K\n", Reached;
    /// Known limit: the parameter of a lambda has the name of the outer one, as without the
    /// `.value` on main. Main: NotReached.
    limit_python_shadowing_lambda, "m.py",
        py("def get(p):\n    out = box(lambda p: p).value\n    print(out)  # @K"), Reached;
    /// The parameter stands in another function's chain. Main: NotReached.
    go_other_argument, "m.go", go("func get(p T) {\n\tdb.QueryRow(p).Scan(&x)\n\tuse(other) // @K\n}"), NotReached;
}
