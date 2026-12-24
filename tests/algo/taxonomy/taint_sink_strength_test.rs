//! #636 variant matrix: a weak `taint_sink` finding (sensitive operation reached but
//! defused: bound-parameter SQL, ORM expression clause, auto-escaped template render)
//! drops to `suggestion`; everything else stays `warning`. The set of findings never changes.

use super::taint_sink_rules_support::*;
use crate::common::*;

pub struct Sev {
    pub label: &'static str,
    pub path: &'static str,
    pub lang: Language,
    pub source: &'static str,
    pub severity: &'static str,
}

pub fn sink_severity(path: &str, lang: Language, source: &str) -> Option<String> {
    let sink = marker_line(source, "SINK");
    findings(path, lang, source)
        .findings
        .iter()
        .find(|f| f.category.as_deref() == Some("taint_sink") && f.line == sink)
        .map(|f| f.severity.clone())
}

pub fn assert_severities(rows: &[Sev]) {
    let wrong: Vec<String> = rows
        .iter()
        .filter_map(|r| {
            let got = sink_severity(r.path, r.lang, r.source);
            let want = (r.severity != NONE).then_some(r.severity);
            (got.as_deref() != want)
                .then(|| format!("{}: expected {} got {:?}", r.label, r.severity, got))
        })
        .collect();
    assert!(
        wrong.is_empty(),
        "{} rows differ:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

pub const W: &str = "warning";
pub const S: &str = "suggestion";
/// No finding: the tier is a view, so a shape main never reports stays unreported.
pub const NONE: &str = "none";

pub fn go(label: &'static str, source: &'static str, severity: &'static str) -> Sev {
    Sev {
        label,
        path: "a.go",
        lang: Language::Go,
        source,
        severity,
    }
}
pub fn py(label: &'static str, source: &'static str, severity: &'static str) -> Sev {
    Sev {
        label,
        path: "a.py",
        lang: Language::Python,
        source,
        severity,
    }
}
pub fn js(label: &'static str, source: &'static str, severity: &'static str) -> Sev {
    Sev {
        label,
        path: "a.js",
        lang: Language::JavaScript,
        source,
        severity,
    }
}

#[test]
fn go_strength_matrix() {
    assert_severities(&[
        go("bound-parameter Query", "package p\nfunc h(db *sql.DB, in Input) {\n\tx := in.V // SEED\n\tdb.Query(\"SELECT a FROM t WHERE id = $1\", x) // SINK\n}\n", S),
        go("concatenated Query", "package p\nfunc h(db *sql.DB, in Input) {\n\tx := in.V // SEED\n\tdb.Query(\"SELECT a FROM t WHERE id = \" + x) // SINK\n}\n", W),
        go("Sprintf Query", "package p\nfunc h(db *sql.DB, in Input) {\n\tx := in.V // SEED\n\tdb.Query(fmt.Sprintf(\"SELECT a FROM t WHERE id = %s\", x)) // SINK\n}\n", W),
        go("const query Exec", "package p\nconst q = \"DELETE FROM t WHERE id = $1\"\nfunc h(db *sql.DB, in Input) {\n\tx := in.V // SEED\n\tdb.Exec(q, x) // SINK\n}\n", S),
        go("raw-string query", "package p\nfunc h(db *sql.DB, in Input) {\n\tx := in.V // SEED\n\tdb.Exec(`DELETE FROM t WHERE id = $1`, x) // SINK\n}\n", S),
        go("ExecContext constant query", "package p\nfunc h(ctx context.Context, db *sql.DB, in Input) {\n\tx := in.V // SEED\n\tdb.ExecContext(ctx, \"DELETE FROM t WHERE id = $1\", x) // SINK\n}\n", S),
        go("ExecContext tainted query", "package p\nfunc h(ctx context.Context, db *sql.DB, in Input) {\n\tx := in.V // SEED\n\tdb.ExecContext(ctx, x) // SINK\n}\n", W),
        go("var (not const) query", "package p\nfunc h(db *sql.DB, in Input) {\n\tx := in.V // SEED\n\tq := \"SELECT \" + x\n\tdb.Query(q) // SINK\n}\n", W),
        go("short-var literal query", "package p\nfunc h(db *sql.DB, in Input) {\n\tx := in.V // SEED\n\tquery := `SELECT a FROM t WHERE id = $1`\n\tdb.Query(query, x) // SINK\n}\n", S),
        go("var literal query", "package p\nfunc h(db *sql.DB, in Input) {\n\tx := in.V // SEED\n\tvar query = \"SELECT a FROM t WHERE id = $1\"\n\tdb.Query(query, x) // SINK\n}\n", S),
        go("short-var query reassigned", "package p\nfunc h(db *sql.DB, in Input) {\n\tx := in.V // SEED\n\tquery := \"SELECT a FROM t WHERE id = $1\"\n\tquery += \" AND b = 1\"\n\tdb.Query(query, x) // SINK\n}\n", W),
        go("short-var query from Sprintf", "package p\nfunc h(db *sql.DB, in Input) {\n\tx := in.V // SEED\n\tquery := fmt.Sprintf(\"SELECT a FROM t WHERE id = %s\", x)\n\tdb.Query(query) // SINK\n}\n", W),
        go("short-var query from concat", "package p\nfunc h(db *sql.DB, in Input) {\n\tx := in.V // SEED\n\tquery := \"SELECT a FROM t WHERE id = \" + x\n\tdb.Query(query) // SINK\n}\n", W),
        go("multi-line Exec (x on the call line), short-var query", "package p\nfunc h(db *sql.DB, in Input) {\n\tx := in.V // SEED\n\tquery := \"UPDATE t SET a = $1 WHERE b = $2\"\n\tdb.Exec(query, x, // SINK\n\t\t2,\n\t)\n}\n", S),
        go("template.HTML as a composite-literal value in a multi-line call", "package p\nfunc (tc *T) h(ctx *gin.Context) {\n\tx := ctx.Param(\"u\") // SEED\n\ttc.html(ctx, 200, \"h.html\", gin.H{\n\t\t\"bio\": template.HTML(x), // SINK\n\t\t\"top\": list,\n\t})\n}\n", W),
        go("gin render", "package p\nfunc h(ctx *gin.Context, in Input) {\n\tx := in.V // SEED\n\tctx.HTML(200, \"t.tmpl\", x) // SINK\n}\n", S),
        go("echo raw HTML", "package p\nfunc h(c echo.Context, in Input) {\n\tx := in.V // SEED\n\tc.HTML(200, x) // SINK\n}\n", W),
        go("template.HTML", "package p\nfunc h(in Input) {\n\tx := in.V // SEED\n\ty := template.HTML(x) // SINK\n\t_ = y\n}\n", W),
        go("exec.Command", "package p\nfunc h(in Input) {\n\tx := in.V // SEED\n\texec.Command(x).Run() // SINK\n}\n", W),
        go("weak and strong on one line", "package p\nfunc h(db *sql.DB, in Input) {\n\tx := in.V // SEED\n\tdb.Query(\"SELECT a FROM t WHERE id = $1\", x); exec.Command(x).Run() // SINK\n}\n", W),
    ]);
}

#[test]
fn python_strength_matrix() {
    assert_severities(&[
        py("bound-parameter execute is cleansed (no finding)", "def h(cur, inp):\n    x = inp.v  # SEED\n    cur.execute('SELECT a FROM t WHERE id = %s', (x,))  # SINK\n", NONE),
        py("f-string execute", "def h(cur, inp):\n    x = inp.v  # SEED\n    cur.execute(f'SELECT a FROM t WHERE id = {x}')  # SINK\n", W),
        py("concatenated execute", "def h(cur, inp):\n    x = inp.v  # SEED\n    cur.execute('SELECT a FROM t WHERE id = ' + x)  # SINK\n", W),
        py("percent execute", "def h(cur, inp):\n    x = inp.v  # SEED\n    cur.execute('SELECT a FROM t WHERE id = %s' % x)  # SINK\n", W),
        py("format execute", "def h(cur, inp):\n    x = inp.v  # SEED\n    cur.execute('SELECT {}'.format(x))  # SINK\n", W),
        py("module constant execute", "Q = 'SELECT a FROM t WHERE id = %s'\ndef h(cur, inp):\n    x = inp.v  # SEED\n    cur.execute(Q, (x,))  # SINK\n", S),
        py("rebound constant execute", "Q = 'SELECT a FROM t WHERE id = %s'\nQ = Q + 'x'\ndef h(cur, inp):\n    x = inp.v  # SEED\n    cur.execute(Q, (x,))  # SINK\n", W),
        py("tainted variable execute", "def h(cur, inp):\n    x = inp.v  # SEED\n    cur.execute(x)  # SINK\n", W),
        py("sa.select statement", "import sqlalchemy as sa\nfrom app.models import t\ndef h(session, inp):\n    x = inp.v  # SEED\n    session.execute(sa.select(t.c.id).where(t.c.a == x))  # SINK\n", S),
        py("multi-line execute of a select chain", "import sqlalchemy as sa\nfrom app.models import t\ndef h(session, inp):\n    x = inp.v  # SEED\n    session.execute(\n        sa.select(t.c.id).order_by(t.c.id).limit(x)  # SINK\n    )\n", S),
        py("bare imported select", "from sqlalchemy import select\nfrom app.models import t\ndef h(session, inp):\n    x = inp.v  # SEED\n    session.execute(select(t).where(t.c.a == x))  # SINK\n", S),
        py("annotated Select parameter", "import sqlalchemy as sa\ndef h(session, view: sa.Select, inp):\n    x = inp.v  # SEED\n    session.execute(view, {'a': x})  # SINK\n", S),
        py("statement bound once", "import sqlalchemy as sa\nfrom app.models import t\ndef h(session, inp):\n    x = inp.v  # SEED\n    stmt = sa.select(t)\n    session.execute(stmt, {'a': x})  # SINK\n", S),
        py("text with a literal", "from sqlalchemy import text\ndef h(session, inp):\n    x = inp.v  # SEED\n    session.execute(text('select 1 where a = :a'), {'a': x})  # SINK\n", S),
        py("select from a non-sqlalchemy module", "import other as sa\ndef h(session, t, inp):\n    x = inp.v  # SEED\n    session.execute(sa.select(x))  # SINK\n", W),
        py("text with f-string", "from sqlalchemy import text\ndef h(session, inp):\n    x = inp.v  # SEED\n    session.execute(text(f'select {x}'))  # SINK\n", W),
        py("orm filter expression", "def h(q, inp):\n    x = inp.v  # SEED\n    return q.filter(User.id == x)  # SINK\n", S),
        py("sqlalchemy text non-literal", "from sqlalchemy import text\ndef h(session, inp):\n    x = inp.v  # SEED\n    session.execute(text(x))  # SINK\n", W),
        py("os.system", "import os\ndef h(inp):\n    x = inp.v  # SEED\n    os.system(x)  # SINK\n", W),
        py("weak and strong on one line", "import os\nQ = 'SELECT 1 WHERE a = %s'\ndef h(cur, inp):\n    x = inp.v  # SEED\n    cur.execute(Q, (x,)); os.system(x)  # SINK\n", W),
    ]);
}

#[test]
fn js_strength_matrix() {
    assert_severities(&[
        js("bound-parameter query is cleansed (no finding)", "function h(db, input) {\n  const x = input.v; // SEED\n  db.query('SELECT a FROM t WHERE id = $1', [x]); // SINK\n}\n", NONE),
        js("interpolated template query", "function h(db, input) {\n  const x = input.v; // SEED\n  db.query(`SELECT a FROM t WHERE id = ${x}`); // SINK\n}\n", W),
        js("concatenated query", "function h(db, input) {\n  const x = input.v; // SEED\n  db.query('SELECT a FROM t WHERE id = ' + x); // SINK\n}\n", W),
        js("whereRaw literal with bindings", "function h(knex, input) {\n  const x = input.v; // SEED\n  knex('t').whereRaw('id = ?', [x]); // SINK\n}\n", S),
        js("whereRaw template without substitution", "function h(knex, input) {\n  const x = input.v; // SEED\n  knex('t').whereRaw(`id = ?`, [x]); // SINK\n}\n", S),
        js("whereRaw const query", "const Q = 'id = ?';\nfunction h(knex, input) {\n  const x = input.v; // SEED\n  knex('t').whereRaw(Q, [x]); // SINK\n}\n", S),
        js("whereRaw reassigned query", "let Q = 'id = ?';\nQ += ' or 1';\nfunction h(knex, input) {\n  const x = input.v; // SEED\n  knex('t').whereRaw(Q, [x]); // SINK\n}\n", W),
        js("whereRaw interpolated", "function h(knex, input) {\n  const x = input.v; // SEED\n  knex('t').whereRaw(`id = ${x}`); // SINK\n}\n", W),
        js("whereRaw concatenated", "function h(knex, input) {\n  const x = input.v; // SEED\n  knex('t').whereRaw('id = ' + x); // SINK\n}\n", W),
        js("knex.raw interpolated", "function h(knex, input) {\n  const x = input.v; // SEED\n  knex.raw(`select * from t where id = ${x}`); // SINK\n}\n", W),
        js("res.redirect", "function h(req, res) {\n  const x = req.query.v; // SEED\n  res.redirect(x); // SINK\n}\n", W),
        js("child_process.exec", "const child_process = require('child_process');\nfunction h(input) {\n  const x = input.v; // SEED\n  child_process.exec(x); // SINK\n}\n", W),
        js("weak and strong on one line", "function h(knex, res, input) {\n  const x = input.v; // SEED\n  knex('t').whereRaw('id = ?', [x]); res.redirect(x); // SINK\n}\n", W),
    ]);
}

#[test]
fn other_languages_are_always_strong() {
    assert_severities(&[Sev {
        label: "C system",
        path: "a.c",
        lang: Language::C,
        source: "void h(char *in) {\n  char *x = in; // SEED\n  system(x); // SINK\n}\n",
        severity: W,
    }]);
}

/// #1014: Python `write` and `send` are weak unless something says web response. This is the one
/// weak grade without a proof: of 117 such findings in real code, 109 write no web response.
#[test]
fn python_output_is_strong_only_with_a_reason_to_be_a_web_response() {
    assert_severities(&[
        py("file parameter", "def h(f, d):\n    x = d.v  # SEED\n    f.write(x)  # SINK\n", S),
        py("own write", "class H:\n    def get(self, d):\n        x = d.v  # SEED\n        self.write(x)  # SINK\n", S),
        py("list function", "def h(out, d):\n    x = d.v  # SEED\n    write = out.append\n    write(x)  # SINK\n", S),
        py("client send", "def h(client, d):\n    x = d.v  # SEED\n    client.send(x)  # SINK\n", S),
        // The receiver's own name.
        py("response.write", "def h(response, d):\n    x = d.v  # SEED\n    response.write(x)  # SINK\n", W),
        py("self.wfile.write", "class H:\n    def do_GET(self, d):\n        x = d.v  # SEED\n        self.wfile.write(x)  # SINK\n", W),
        py("api_resp.write", "def h(api_resp, d):\n    x = d.v  # SEED\n    api_resp.write(x)  # SINK\n", W),
        py("a whole word only", "def h(apiResponse, d):\n    x = d.v  # SEED\n    apiResponse.write(x)  # SINK\n", S),
        // The imports of the file.
        py("tornado handler", "import tornado.web\nclass H(tornado.web.RequestHandler):\n    def get(self, d):\n        x = d.v  # SEED\n        self.write(x)  # SINK\n", W),
        py("aiohttp", "from aiohttp import web\nasync def h(out, d):\n    x = d.v  # SEED\n    await out.write(x)  # SINK\n", W),
        py("django page", "from django.http import HttpResponse\ndef page(out, d):\n    x = d.v  # SEED\n    out.write(x)  # SINK\n", W),
        py("http.server", "import http.server as hs\ndef page(out, d):\n    x = d.v  # SEED\n    out.write(x)  # SINK\n", W),
        py("typed ASGI send", "from starlette.types import Send\nasync def app(send: Send, d):\n    x = d.v  # SEED\n    await send(x)  # SINK\n", W),
        py("import in a function", "def page(out, d):\n    from flask import request\n    x = d.v  # SEED\n    out.write(x)  # SINK\n", W),
        py("typed response of aiohttp", "from aiohttp.web_response import StreamResponse\ndef h(out, d):\n    x = d.v  # SEED\n    out.write(x)  # SINK\n", W),
        py("django template response", "from django.template.response import TemplateResponse\ndef h(out, d):\n    x = d.v  # SEED\n    out.write(x)  # SINK\n", W),
        py("flask_socketio", "from flask_socketio import send\ndef h(d):\n    x = d.v  # SEED\n    send(x)  # SINK\n", W),
        // A plain import of the package, and a web module named through it.
        py("tornado hello world", "import asyncio\nimport tornado\nclass H(tornado.web.RequestHandler):\n    def get(self, d):\n        x = d.v  # SEED\n        self.write(x)  # SINK\n", W),
        py("aiohttp through the package", "import aiohttp\nasync def h(d):\n    x = d.v  # SEED\n    out = aiohttp.web.StreamResponse()\n    await out.write(x)  # SINK\n", W),
        py("package under another name", "import tornado as t\nclass H(t.web.RequestHandler):\n    def get(self, d):\n        x = d.v  # SEED\n        self.write(x)  # SINK\n", W),
        py("another module of the package", "import tornado.ioloop\nclass H(tornado.web.RequestHandler):\n    def get(self, d):\n        x = d.v  # SEED\n        self.write(x)  # SINK\n", W),
        // A client of the web, and a name that only begins alike, are no reason.
        py("client through the package", "import aiohttp\nimport tornado\ndef h(out, d):\n    c = aiohttp.ClientSession(), tornado.httpclient.HTTPClient()\n    x = d.v  # SEED\n    out.write(x)  # SINK\n", S),
        py("web of something else", "import tornado\ndef h(self, out, d):\n    self.tornado.web.start()\n    x = d.v  # SEED\n    out.write(x)  # SINK\n", S),
        py("http client", "import aiohttp\nimport http.client\ndef h(out, d):\n    x = d.v  # SEED\n    out.write(x)  # SINK\n", S),
        py("other package", "import flasky\nimport django.dispatch\ndef h(out, d):\n    x = d.v  # SEED\n    out.write(x)  # SINK\n", S),
        // The ASGI message says it itself.
        py("raw ASGI message", "async def app(scope, receive, send, d):\n    x = d.v  # SEED\n    await send({'type': 'http.response.body', 'body': x})  # SINK\n", W),
        py("message in a variable", "async def app(send, d):\n    x = d.v  # SEED\n    m = {'type': 'http.response.body', 'body': x}\n    await send(m)  # SINK\n", S),
        py("other message", "async def h(send, d):\n    x = d.v  # SEED\n    await send({'type': 'tick', 'body': x})  # SINK\n", S),
        // Another strong sink on the line.
        py("strong sink inside", "def h(f, d):\n    x = d.v  # SEED\n    f.write(eval(x))  # SINK\n", W),
        // Silent before, silent still.
        py("stdout", "import sys\ndef h(d):\n    x = d.v  # SEED\n    sys.stdout.write(x)  # SINK\n", NONE),
        py("open file", "def h(d):\n    x = d.v  # SEED\n    with open('o', 'w') as f:\n        f.write(x)  # SINK\n", NONE),
    ]);
}

/// The rule of #1014 is Python's: `send` and `write` elsewhere keep their grade.
#[test]
fn output_in_javascript_keeps_its_grade() {
    assert_severities(&[Sev {
        label: "unknown receiver send",
        path: "a.js",
        lang: Language::JavaScript,
        source: "function h(client, d) {\n  const x = d.v; // SEED\n  client.send(x); // SINK\n}\n",
        severity: W,
    }]);
}
