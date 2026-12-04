//! The shared sole-binding resolver answers "not proven" in three shadowing shapes (#1030):
//! a TS `import x = N.y` alias, a parameter-default callback next to a body `var`, and a `var`
//! inside a class static block. Each shape has a firing row (a proof that must not be made) and
//! a control that keeps the ordinary proof.

use super::tests::{hit, js_hit, tag, FS_CWE};
use super::*;

const RESP: Option<(&str, &str)> = Some(("js-response", "CWE-79"));
const WRITE: Option<(&str, &str)> = Some(("js-storage-write", "CWE-22"));

fn ts_hit(source: &str, name: &str) -> Option<(&'static str, &'static str)> {
    let line = source.lines().position(|l| l.contains("// SINK")).unwrap() + 1;
    tag(hit(Language::TypeScript, source, line, name))
}

#[test]
fn ts_import_alias_is_a_binding() {
    let st = "import request from 'supertest';\nnamespace R {\n  import request = H.toResponse;\n  export function h(res: any, x: any) {\n    request(res).send(x); // SINK\n  }\n}\n";
    assert_eq!(ts_hit(st, "send"), RESP, "alias shadows supertest");
    let fs = "import * as f from 'fs';\nnamespace N {\n  import f = H.x;\n  export function h(x: any) {\n    f.mkdir(x); // SINK\n  }\n}\n";
    assert_eq!(ts_hit(fs, "mkdir"), None, "alias shadows fs");
    let top = "import * as f from 'fs';\nimport f = H.x;\nf.mkdir(x); // SINK\n";
    assert_eq!(
        ts_hit(top, "mkdir"),
        None,
        "program-level alias is a second binding"
    );
    // controls: a namespace without the alias, and an alias of another name
    let st_ok = "import request from 'supertest';\nnamespace R {\n  export function h(app: any, x: any) {\n    request(app).post('/').send(x); // SINK\n  }\n}\n";
    assert_eq!(ts_hit(st_ok, "send"), None, "no alias keeps the proof");
    let fs_ok = "import * as f from 'fs';\nnamespace N {\n  import g = H.x;\n  export function h(x: any) {\n    f.mkdir(x); // SINK\n  }\n}\n";
    assert_eq!(
        ts_hit(fs_ok, "mkdir"),
        FS_CWE,
        "unrelated alias keeps the proof"
    );
}

#[test]
fn parameter_default_does_not_see_body_var() {
    let st = "function request() { return res; }\nfunction h(cb = () => request().send(x)) { // SINK\n  var request = require('supertest');\n  cb();\n}\n";
    assert_eq!(js_hit(st, "send"), RESP, "default sees the outer request");
    let fs = "var f = z;\nfunction h(cb = () => f.mkdir(x)) { // SINK\n  var f = require('fs');\n  cb();\n}\n";
    assert_eq!(
        js_hit(fs, "mkdir"),
        None,
        "default sees the outer f, not fs"
    );
    // controls: the body reads its own var; a default reads the outer proven binding
    let body = "function h(app) {\n  var request = require('supertest');\n  request(app).post('/').send(x); // SINK\n}\n";
    assert_eq!(js_hit(body, "send"), None, "body var read from the body");
    let outer = "var request = require('supertest');\nfunction h(cb = () => request(app).post('/').send(x)) { // SINK\n  cb();\n}\n";
    assert_eq!(js_hit(outer, "send"), None, "default reads the outer proof");
    let fs_body = "function h(c) {\n  var f = require('fs');\n  f.mkdir(x); // SINK\n}\n";
    assert_eq!(
        js_hit(fs_body, "mkdir"),
        FS_CWE,
        "body var read from the body"
    );
}

#[test]
fn static_block_var_stays_in_the_block() {
    let st = "var stream = z;\nfunction h(x) {\n  class F { static { var stream = require('supertest')(app).post('/'); } }\n  stream.write(x); // SINK\n}\n";
    assert_eq!(
        js_hit(st, "write"),
        WRITE,
        "outer stream is not the builder"
    );
    let fs = "var f = z;\nfunction h(x) {\n  class F { static { var f = require('fs'); } }\n  f.mkdir(x); // SINK\n}\n";
    assert_eq!(js_hit(fs, "mkdir"), None, "outer f is not fs");
    // controls: read inside the block, and a var in an ordinary method body
    let inside = "class F { static {\n  var f = require('fs');\n  f.mkdir(x); // SINK\n} }\n";
    assert_eq!(
        js_hit(inside, "mkdir"),
        FS_CWE,
        "block-local var read in the block"
    );
    let method = "class A {\n  m(x) {\n    var stream = require('supertest')(app).post('/');\n    stream.write(x); // SINK\n  }\n}\n";
    assert_eq!(js_hit(method, "write"), None, "var in a method body");
}
