//! supertest request-builder receivers are a proven non-sink for `send` / `write` (#1014).
//! Positive evidence only: the receiver must be a builder chain rooted at a `supertest` module
//! (or a one-hop single-binding local holding one); every other receiver keeps its old outcome.

use super::tests::{hit, js_hit, tag};
use super::*;

const IMP: &str = "var request = require('supertest');\n";

fn ts_hit(source: &str, name: &str) -> Option<(&'static str, &'static str)> {
    let line = source.lines().position(|l| l.contains("// SINK")).unwrap() + 1;
    tag(hit(Language::TypeScript, source, line, name))
}

const RESP: Option<(&str, &str)> = Some(("js-response", "CWE-79"));
const WRITE: Option<(&str, &str)> = Some(("js-write", "CWE-79"));

#[test]
fn supertest_builders_are_not_sinks() {
    let s1 = format!("{IMP}function t(app) {{\n  var test = request(app).post('/');\n  test.write(buf); // SINK\n}}\n");
    assert_eq!(js_hit(&s1, "write"), None, "S1 one-hop local write");
    let s2 = format!("{IMP}function t(app) {{\n  request(app)\n    .post('/')\n    .set('A','b')\n    .send(str) // SINK\n}}\n");
    assert_eq!(js_hit(&s2, "send"), None, "S2 chain send");
    let esm = "import request from 'supertest';\nfunction t(app) {\n  request(app).post('/').send(x); // SINK\n}\n";
    assert_eq!(js_hit(esm, "send"), None, "esm default import");
    let renamed =
        "import st from 'supertest';\nfunction t(app) {\n  st(app).post('/').send(x); // SINK\n}\n";
    assert_eq!(js_hit(renamed, "send"), None, "renamed import");
    let cst = "const request = require('supertest');\nfunction t(app) {\n  request(app).post('/').send(x); // SINK\n}\n";
    assert_eq!(js_hit(cst, "send"), None, "const require");
    let alias = "const request = require('supertest');\nconst r2 = request;\nfunction t(app) {\n  r2(app).post('/').send(x); // SINK\n}\n";
    assert_eq!(js_hit(alias, "send"), None, "one-hop alias root");
    let inline = "function t(app) {\n  require('supertest')(app).post('/').send(x); // SINK\n}\n";
    assert_eq!(js_hit(inline, "send"), None, "inline require root");
    let bare = format!("{IMP}function t(app) {{\n  request(app).send(x); // SINK\n}}\n");
    assert_eq!(js_hit(&bare, "send"), None, "bare root call");
    let ts = "import request from 'supertest';\nfunction t(app: any) {\n  request(app).post('/').send(x); // SINK\n}\n";
    assert_eq!(ts_hit(ts, "send"), None, "typescript chain");
    let tsw = "import request from 'supertest';\nfunction t(app: any) {\n  const t = request(app).post('/');\n  t.write(x); // SINK\n}\n";
    assert_eq!(ts_hit(tsw, "write"), None, "typescript local write");
}

#[test]
fn express_and_unproven_receivers_keep_firing() {
    let send = "function h(res, x) {\n  res.send(x); // SINK\n}\n";
    assert_eq!(js_hit(send, "send"), RESP, "res.send");
    let write = "function h(res, x) {\n  res.write(x); // SINK\n}\n";
    assert_eq!(js_hit(write, "write"), RESP, "res.write");
    let chain = "function h(res, x) {\n  res.status(200).send(x); // SINK\n}\n";
    assert_eq!(js_hit(chain, "send"), RESP, "res.status.send");
    let sock = "function h(sock, x) {\n  sock.write(x); // SINK\n}\n";
    assert_eq!(
        js_hit(sock, "write"),
        None,
        "socket write is already a channel non-sink"
    );
    let pipe = "function h(req, out, x) {\n  req.pipe(out).write(x); // SINK\n}\n";
    assert_eq!(js_hit(pipe, "write"), WRITE, "pipe chain write");
    let param =
        format!("{IMP}function t(request, x) {{\n  request(app).post('/').send(x); // SINK\n}}\n");
    assert_eq!(js_hit(&param, "send"), RESP, "shadowing parameter");
    let twice = "var request = require('supertest');\nvar request = other;\nfunction t(app, x) {\n  request(app).post('/').send(x); // SINK\n}\n";
    assert_eq!(js_hit(twice, "send"), RESP, "root bound twice");
    let written = "let request = require('supertest');\nrequest = z;\nfunction t(app, x) {\n  request(app).post('/').send(x); // SINK\n}\n";
    assert_eq!(js_hit(written, "send"), RESP, "root written");
    let tyonly = "import type request from 'supertest';\nfunction t(app: any, x: any) {\n  request(app).post('/').send(x); // SINK\n}\n";
    assert_eq!(ts_hit(tyonly, "send"), RESP, "type-only import");
    let other = "var request = require('not-supertest');\nfunction t(app, x) {\n  request(app).post('/').send(x); // SINK\n}\n";
    assert_eq!(js_hit(other, "send"), RESP, "other module");
    let unknown = "function t(app, x) {\n  foo(app).post('/').send(x); // SINK\n}\n";
    assert_eq!(js_hit(unknown, "send"), RESP, "unknown root");
    let wr = format!("{IMP}function t(app, z, x) {{\n  var test = request(app).post('/');\n  test = z;\n  test.write(x); // SINK\n}}\n");
    assert_eq!(js_hit(&wr, "write"), WRITE, "local written");
    let two = format!("{IMP}function t(app, z, x) {{\n  var test = request(app).post('/');\n  var test = z;\n  test.write(x); // SINK\n}}\n");
    assert_eq!(js_hit(&two, "write"), WRITE, "local bound twice");
    let member = format!("{IMP}class A {{\n  m(x) {{\n    this.test.write(x); // SINK\n  }}\n}}\n");
    assert_eq!(js_hit(&member, "write"), WRITE, "member receiver");
    let agent = format!(
        "{IMP}function t(app, x) {{\n  request.agent(app).post('/').send(x); // SINK\n}}\n"
    );
    assert_eq!(js_hit(&agent, "send"), RESP, "agent root is unobserved");
    let foo = format!(
        "{IMP}function t(app, x) {{\n  request(app).post('/').foo().send(x); // SINK\n}}\n"
    );
    assert_eq!(js_hit(&foo, "send"), RESP, "method outside the table");
}

#[test]
fn only_send_and_write_are_covered_by_the_builder_proof() {
    let r = format!("{IMP}function t(app) {{\n  request(app).post('/').respond(x); // SINK\n}}\n");
    assert_eq!(
        js_hit(&r, "respond"),
        RESP,
        "respond is not a builder method"
    );
    let w = format!("{IMP}function t(app) {{\n  request(app).post('/').writeln(x); // SINK\n}}\n");
    assert_eq!(
        js_hit(&w, "writeln"),
        WRITE,
        "writeln is not a builder method"
    );
}
