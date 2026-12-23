//! #622 D1, review rounds 1 and 2 of PR #1119: rows made from diffs that `git diff` really produced.
//!
//! Each row commits the before tree, writes the after tree and reviews what git prints between
//! them. Rows marked "control" hold with the rule as it was before the round.

use serde_json::Value;
use std::fs;
use std::path::Path;
use std::process::{Command, Output};
use tempfile::TempDir;

/// Path, text before the change, text after it.
type Change<'a> = (&'a str, &'a str, String);

fn git(dir: &Path, args: &[&str]) -> Output {
    let mut cmd = Command::new("git");
    cmd.current_dir(dir)
        .args(["-c", "user.email=t@example.com", "-c", "user.name=t"])
        .args(["-c", "commit.gpgsign=false", "-c", "core.autocrlf=false"])
        .args([
            "-c",
            "diff.noprefix=false",
            "-c",
            "diff.mnemonicPrefix=false",
        ]);
    let out = cmd.args(args).output().unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
    out
}

/// The findings, the diff and the stderr of a taint review of `changes`.
fn review(changes: &[Change], git_args: &[&str], extra: &[&str]) -> (Vec<Value>, String, String) {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path().join("repo");
    fs::create_dir(&dir).unwrap();
    git(&dir, &["init", "-q"]);
    let write = |path: &str, text: &str| {
        let path = dir.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    };
    changes.iter().for_each(|(p, before, _)| write(p, before));
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "before"]);
    changes.iter().for_each(|(p, _, after)| write(p, after));
    let mut args = vec!["diff", "--no-color", "--no-ext-diff"];
    args.extend(git_args);
    let diff = String::from_utf8(git(&dir, &args).stdout).unwrap();
    let diff_path = tmp.path().join("change.diff");
    fs::write(&diff_path, &diff).unwrap();
    let mut cmd = crate::prism_bin().unwrap();
    cmd.arg("--repo").arg(&dir).arg("--diff").arg(&diff_path);
    cmd.args(["--algorithm", "taint", "--format", "json"])
        .args(extra);
    let out = cmd.output().unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(out.status.success(), "{stderr}");
    let doc: Value = serde_json::from_slice(&out.stdout).unwrap();
    (doc["findings"].as_array().unwrap().clone(), diff, stderr)
}

/// Category of the one sink finding on the line of `changes` that holds `sink`.
#[track_caller]
fn category(changes: &[Change], git_args: &[&str], sink: &str) -> (String, String) {
    let (findings, diff, _) = review(changes, git_args, &[]);
    let (path, line) = changes
        .iter()
        .find_map(|(path, _, after)| Some((*path, after.lines().position(|l| l.contains(sink))?)))
        .unwrap();
    let found: Vec<&Value> = findings
        .iter()
        .filter(|f| f["file"] == path && f["line"] == line + 1)
        .filter(|f| {
            f["category"]
                .as_str()
                .is_some_and(|c| c.starts_with("taint_sink"))
        })
        .collect();
    assert_eq!(
        found.len(),
        1,
        "{path}:{} in {findings:#?}\n{diff}",
        line + 1
    );
    (found[0]["category"].as_str().unwrap().to_string(), diff)
}

/// Every `git diff` a review tool is likely to pass: with context lines and without.
const SHAPES: [&[&str]; 2] = [&[], &["-U0"]];

#[track_caller]
fn stays(row: &str, changes: &[Change], sink: &str) {
    for shape in SHAPES {
        let (category, diff) = category(changes, shape, sink);
        assert_eq!(category, "taint_sink", "{row} {shape:?}\n{diff}");
    }
}

#[track_caller]
fn preexisting(row: &str, changes: &[Change], sink: &str) {
    for shape in SHAPES {
        let (category, diff) = category(changes, shape, sink);
        assert_eq!(
            category, "taint_sink_preexisting",
            "{row} {shape:?}\n{diff}"
        );
    }
}

/// `before` with one replacement that must apply.
#[track_caller]
fn edit<'a>(path: &'a str, before: &'a str, old: &str, new: &str) -> Change<'a> {
    assert_eq!(before.matches(old).count(), 1, "{old:?}");
    (path, before, before.replace(old, new))
}

const EXPRESS: &str = "const express = require('express');
const child = require('child_process');
const app = express();
const version = 1;

function requireAdmin(req, res, next) {
  next();
}

function runTool(req, res) {
  child.exec(req.query.cmd);
  res.end();
}

app.get('/old', requireAdmin, runTool);

function setup() {
  const started = version;
  return started;
}

module.exports = { setup };
";

#[test]
fn an_express_registration_of_an_existing_handler_keeps_the_sink() {
    let row = |name: &str, old: &str, new: &str| {
        stays(name, &[edit("app.js", EXPRESS, old, new)], "child.exec");
    };
    row(
        "a new route at module level",
        "\nfunction setup() {",
        "app.get('/run', runTool);\n\nfunction setup() {",
    );
    row(
        "a new route in a setup function",
        "  return started;",
        "  app.get('/run', runTool);\n  return started;",
    );
    row(
        "a middleware removed from the registration",
        "'/old', requireAdmin, runTool",
        "'/old', runTool",
    );
    row(
        "a wrapped handler",
        "\nfunction setup() {",
        "app.get('/run', wrap(runTool));\n\nfunction setup() {",
    );
    row(
        "a property of a route table",
        "\nfunction setup() {",
        "const routes = { run: runTool };\n\nfunction setup() {",
    );
    row(
        "an exported name",
        "module.exports = { setup };",
        "module.exports = { setup, runTool };",
    );
}

/// The middleware stands on a line of its own, and the handler is not on the next one.
#[test]
fn a_middleware_line_removed_from_a_registration_keeps_the_sink() {
    let long = EXPRESS.replace(
        "app.get('/old', requireAdmin, runTool);",
        "app.get(\n  '/old',\n  limiter,\n  requireAdmin,\n  logger,\n  runTool,\n);",
    );
    let removed = edit("app.js", &long, "  requireAdmin,\n", "");
    // A deletion alone leaves the file out of the review, so another line of it changes too.
    let other = "const version = 2;";
    let removed = (
        "app.js",
        &*long,
        removed.2.replace("const version = 1;", other),
    );
    stays("removed", &[removed], "child.exec");
    let swapped = edit("app.js", &long, "  requireAdmin,\n", "  allowAll,\n");
    stays("replaced", &[swapped], "child.exec");
}

/// The handler is written in the registration itself, which its middleware stands beside.
#[test]
fn a_middleware_line_beside_an_inline_handler_keeps_the_sink() {
    let before = EXPRESS.replace(
        "app.get('/old', requireAdmin, runTool);",
        "app.post(\n  '/inline',\n  requireAdmin,\n  wrap(async (req, res) => {\n    eval(req.query.code);\n  }),\n);",
    );
    let removed = edit("app.js", &before, "  requireAdmin,\n", "").2;
    let removed = removed.replace("const version = 1;", "const version = 2;");
    stays("removed", &[("app.js", &before, removed)], "eval(");
    let other = edit(
        "app.js",
        &before,
        "const version = 1;",
        "const version = 2;",
    );
    preexisting("control: another line", &[other], "eval(");
}

/// Round 2: a mention is a mention. What the name is used for is not asked.
#[test]
fn a_changed_statement_that_mentions_the_name_keeps_the_sink() {
    let change = |new: &str| edit("app.js", EXPRESS, "const version = 1;", new);
    let other = change("app.get('/version', requireAdmin);");
    preexisting("control: another route", &[other], "child.exec");
    let part = change("const runTools = 1, rerunTool = 2;");
    preexisting("control: a part of a word", &[part], "child.exec");
    let row = |name: &str, new: &str| stays(name, &[change(new)], "child.exec");
    row("an ordinary call", "const version = () => runTool();");
    row("a method of the same name", "tools.runTool(1);");
    row("an object key", "const labels = { runTool: 1 };");
    row("a string", "const label = 'runTool';");
    row("a comment", "const version = 2; // runTool");
    row(
        "a function that forwards",
        "app.get('/run', (req, res) => runTool(req, res));",
    );
    row("a member by key", "app.get('/run', exports['runTool']);");
}

const FASTIFY: &str = "const fastify = require('fastify')();
const child = require('child_process');

async function runTool(request, reply) {
  child.exec(request.query.cmd);
  return 'ok';
}

fastify.get('/old', { preHandler: fastify.auth }, runTool);
";

const KOA: &str = "const Koa = require('koa');
const Router = require('@koa/router');
const child = require('child_process');
const router = new Router();

async function runTool(ctx) {
  child.exec(ctx.query.cmd);
}

router.get('/old', runTool);
";

#[test]
fn a_fastify_or_koa_registration_keeps_the_sink() {
    let route = |path, text, old: &str, new: &str| {
        let change = edit(path, text, old, new);
        stays(path, &[change], "child.exec");
    };
    route(
        "fastify.js",
        FASTIFY,
        "\nfastify.get('/old'",
        "\nfastify.get('/run', runTool);\nfastify.get('/old'",
    );
    route(
        "fastify.js",
        FASTIFY,
        "\nfastify.get('/old'",
        "\nfastify.route({ method: 'GET', url: '/run', handler: runTool });\nfastify.get('/old'",
    );
    route(
        "koa.js",
        KOA,
        "\nrouter.get('/old'",
        "\nrouter.get('/run', runTool);\nrouter.get('/old'",
    );
}

const GIN: &str = "package main

import (
\t\"os/exec\"

\t\"github.com/gin-gonic/gin\"
)

func runTool(c *gin.Context) {
\tcmd := c.Query(\"cmd\")
\texec.Command(\"sh\", \"-c\", cmd).Run()
}

func main() {
\tr := gin.Default()
\tr.Run()
}
";

const NET_HTTP: &str = "package main

import (
\t\"net/http\"
\t\"os/exec\"
)

type tools struct{}

func (t *tools) runTool(w http.ResponseWriter, r *http.Request) {
\tcmd := r.FormValue(\"cmd\")
\texec.Command(\"sh\", \"-c\", cmd).Run()
}

func main() {
\tt := &tools{}
\thttp.ListenAndServe(\":80\", nil)
}
";

#[test]
fn a_go_registration_keeps_the_sink() {
    let gin = edit(
        "main.go",
        GIN,
        "\tr.Run()\n",
        "\tr.GET(\"/run\", runTool)\n\tr.Run()\n",
    );
    stays("gin", &[gin], "exec.Command");
    let http = edit(
        "main.go",
        NET_HTTP,
        "\thttp.Listen",
        "\thttp.HandleFunc(\"/run\", t.runTool)\n\thttp.Listen",
    );
    stays("net/http, a method value", &[http], "exec.Command");
}

const DJANGO_VIEWS: &str = "import os
from django.http import HttpResponse
from django.views import View

VERSION = 1


def run(request):
    cmd = request.GET['cmd']
    os.system(cmd)
    return HttpResponse('ok')


class RunView(View):
    def post(self, request):
        cmd = request.POST['cmd']
        os.popen(cmd)
        return HttpResponse('ok')
";

const DJANGO_URLS: &str = "from django.urls import path
from . import views

urlpatterns = [
    path('version', views.version),
]
";

#[test]
fn a_django_route_in_another_file_keeps_the_sink() {
    let views = || edit("app/views.py", DJANGO_VIEWS, "VERSION = 1", "VERSION = 2");
    let urls = |line: &str| {
        let line = format!("    {line}\n]\n");
        edit("app/urls.py", DJANGO_URLS, "]\n", &line)
    };
    let function = [views(), urls("path('run', views.run),")];
    stays("function view", &function, "os.system");
    preexisting("control: the other view", &function, "os.popen");
    let class = [views(), urls("path('tool', views.RunView.as_view()),")];
    stays("class view", &class, "os.popen");
    preexisting("control: the other view", &class, "os.system");
}

const FLASK: &str = "import os
from flask import Flask, request

app = Flask(__name__)
VERSION = 1


@app.route('/old')
def run():
    cmd = request.args['cmd']
    os.system(cmd)
    return 'ok'


def setup():
    return VERSION
";

const FASTAPI: &str = "import os
from fastapi import FastAPI
from pydantic import BaseModel

app = FastAPI()
VERSION = 1


class Item(BaseModel):
    cmd: str


@app.post('/old')
def run(item: Item):
    os.system(item.cmd)


LAST = 1
";

#[test]
fn a_flask_or_fastapi_registration_call_keeps_the_sink() {
    let flask = "    app.add_url_rule('/run', view_func=run)\n    return VERSION\n";
    let change = edit("app.py", FLASK, "    return VERSION\n", flask);
    stays("flask", &[change], "os.system");
    // No function here has a second statement: with one the source reaches no sink at all.
    let fastapi = "app.add_api_route('/run', run, methods=['POST'])\n";
    let change = edit("app.py", FASTAPI, "LAST = 1\n", fastapi);
    stays("fastapi", &[change], "os.system");
    let change = edit("app.py", FASTAPI, "LAST = 1", "LAST = 2");
    preexisting("control: another line", &[change], "os.system");
}

/// Both versions end without a newline: git prints its marker between the deleted and the added
/// line, and the added line is the last line of the file.
#[test]
fn a_replaced_last_line_without_a_newline_is_a_diff_line() {
    let before = "import os
from flask import Flask, render_template_string, request
app = Flask(__name__)
@app.route('/run')
def run():
    return 'ok'";
    let change = edit(
        "app.py",
        before,
        "return 'ok'",
        "return render_template_string('{{ t|safe }}', t=request.args.get('t'))",
    );
    stays("flask inline sink", &[change], "render_template_string(");
}

const GUARDED: &str = "import os
from django.http import HttpResponse

VERSION = 1


@login_required

def run(request):
    cmd = request.GET['cmd']
    os.system(cmd)
    return HttpResponse('ok')
";

/// `GUARDED` with a harmless change that keeps the file in the review.
fn guarded(old: &str, new: &str) -> Change<'static> {
    let (path, before, after) = edit("views.py", GUARDED, old, new);
    (path, before, after.replace("VERSION = 1", "VERSION = 2"))
}

#[test]
fn a_deleted_decorator_belongs_to_the_definition_below_it() {
    let row = |name: &str, new: &str| {
        stays(name, &[guarded("@login_required\n\n", new)], "os.system");
    };
    row("deleted with its blank line", "");
    row("replaced by a comment", "# open to everybody\n");
    row("replaced by code", "LIMIT = 3\n\n\n");
    let several = GUARDED.replace(
        "@login_required\n",
        "@permission_required(\n    'tools.run',\n    raise_exception=True,\n)\n# checked above\n",
    );
    let from = several.find("@permission").unwrap();
    let to = several.find("def run").unwrap();
    let after = format!("{}{}", &several[..from], &several[to..]);
    let change = (
        "views.py",
        &*several,
        after.replace("VERSION = 1", "VERSION = 2"),
    );
    stays("a decorator of several lines", &[change], "os.system");
}

/// Whether the decorator belonged to the function deleted with it is not asked (round 2).
/// Control: the same function without a decorator.
#[test]
fn a_whole_function_deleted_above_the_handler_keeps_the_sink_only_with_its_decorator() {
    let before = GUARDED.replace("@login_required\n\n", "").replace(
        "def run(",
        "@login_required\ndef old(request):\n    return None\n\n\ndef run(",
    );
    let change = edit(
        "views.py",
        &before,
        "@login_required\ndef old(request):\n    return None\n\n\n",
        "",
    );
    let after = change.2.replace("VERSION = 1", "VERSION = 2");
    stays(
        "decorated",
        &[("views.py", &*before, after.clone())],
        "os.system",
    );
    let before = before.replace("@login_required\n", "");
    preexisting("control", &[("views.py", &*before, after)], "os.system");
}

/// Review round 2: brackets in the strings and comments of a deleted decorator.
#[test]
fn a_deleted_decorator_with_brackets_in_its_text_belongs_to_the_definition_below_it() {
    for argument in ["    \"write)\",\n", "    # the usual ones)\n    'write',\n"] {
        let decorator = format!("@require_permission(\n{argument})\n");
        let before = FLASK.replace("@app.route", &format!("{decorator}@app.route"));
        let change = edit("app.py", &before, &decorator, "# open to everybody\n");
        stays(argument, &[change], "os.system");
    }
}

/// Review round 2: the changed line is one argument of a call inside the registration, or the
/// handler is.
#[test]
fn a_change_anywhere_in_a_registration_keeps_the_sink() {
    let express = |name: &str, route: &str, old: &str, new: &str, sink: &str| {
        let before = EXPRESS.replace("app.get('/old', requireAdmin, runTool);", route);
        stays(name, &[edit("app.js", &before, old, new)], sink);
    };
    let guarded = "app.get(\n  '/old',\n  auth(\n    true,\n  ),\n  runTool,\n);";
    express(
        "a nested argument",
        guarded,
        "    true,",
        "    false,",
        "child.exec",
    );
    let wrapped = "app.get(\n  '/old',\n  wrap(runTool),\n);";
    express(
        "a wrapped handler",
        wrapped,
        "'/old'",
        "'/new'",
        "child.exec",
    );
    let inline = "app.get(\n  '/old',\n  auth(\n    true,\n  ),\n  wrap((req, res) => {\n    eval(req.query.code);\n  }),\n);";
    express(
        "an inline handler",
        inline,
        "    true,",
        "    false,",
        "eval(",
    );
    let flask = FLASK.replace(
        "    return VERSION",
        "    app.add_url_rule(\n        '/two',\n        view_func=wrap(run),\n    )\n    return VERSION",
    );
    let change = edit("app.py", &flask, "'/two'", "'/three'");
    stays("flask", &[change], "os.system");
    let go = NET_HTTP.replace(
        "\thttp.Listen",
        "\thttp.Handle(\n\t\t\"/old\",\n\t\thttp.HandlerFunc(t.runTool),\n\t)\n\thttp.Listen",
    );
    let change = edit("main.go", &go, "\"/old\"", "\"/new\"");
    stays("go", &[change], "exec.Command");
}

/// Review round 2: more ways to publish a handler that is there already.
#[test]
fn an_indirect_publication_keeps_the_sink() {
    for view in ["run.__call__", "lambda: run()", "handlers[\"run\"]"] {
        let rule = format!("    app.add_url_rule('/new', view_func={view})\n    return VERSION\n");
        let change = edit("app.py", FLASK, "    return VERSION\n", &rule);
        stays(view, &[change], "os.system");
    }
    let forward = "\thttp.HandleFunc(\"/new\", func(w http.ResponseWriter, r *http.Request) { t.runTool(w, r) })\n\thttp.Listen";
    let change = edit("main.go", NET_HTTP, "\thttp.Listen", forward);
    stays("a function literal", &[change], "exec.Command");
    let generic = NET_HTTP
        .replace("type tools struct{}", "type RunView[T any] struct{}")
        .replace("(t *tools) runTool(", "(t *RunView[T]) ServeHTTP(")
        .replace("\tt := &tools{}\n", "");
    let handle = "\thttp.Handle(\"/new\", &RunView[Config]{})\n\thttp.Listen";
    let change = edit("main.go", &generic, "\thttp.Listen", handle);
    stays("a generic type", &[change], "exec.Command");
    let views = "package views

import (
\t\"net/http\"
\t\"os/exec\"
)

const version = 1

type RunView struct{}

func (v *RunView) ServeHTTP(w http.ResponseWriter, r *http.Request) {
\tcmd := r.FormValue(\"cmd\")
\texec.Command(\"sh\", \"-c\", cmd).Run()
}
";
    let main = "package main

import \"net/http\"

func main() {
\thttp.ListenAndServe(\":80\", nil)
}
";
    let handle = "\thttp.Handle(\"/new\", &views.RunView{})\n\thttp.Listen";
    let changes = [
        edit("views/run.go", views, "version = 1", "version = 2"),
        edit("main.go", main, "\thttp.Listen", handle),
    ];
    stays("a qualified type", &changes, "exec.Command");
}

/// Review round 2: a new entry calls the handler that is there already.
#[test]
fn a_new_caller_of_the_handler_keeps_the_sink() {
    let dispatch = "\nfunc dispatch(w http.ResponseWriter, r *http.Request) {\n\tswitch r.URL.Path {\n\tcase \"/version\":\n\t\tw.WriteHeader(204)\n\t}\n}\n";
    let before = NET_HTTP
        .replace("(t *tools) ", "")
        .replace("\nfunc main", &format!("{dispatch}\nfunc main"))
        .replace("\tt := &tools{}\n", "");
    let case = "\tcase \"/run\":\n\t\trunTool(w, r)\n\tcase \"/version\":";
    let change = edit("main.go", &before, "\tcase \"/version\":", case);
    stays("a case of a dispatcher", &[change], "exec.Command");
    let view = "VERSION = 1\n\n\ndef dispatch(request):\n    return run(request)\n";
    let change = edit("views.py", DJANGO_VIEWS, "VERSION = 1\n", view);
    stays("a new view", &[change], "os.system");
    let made = NET_HTTP
        .replace(") runTool(", ") ServeHTTP(")
        .replace("\tt := &tools{}\n", "");
    let handle = "\thttp.Handle(\"/run\", new(tools))\n\thttp.Listen";
    let change = edit("main.go", &made, "\thttp.Listen", handle);
    stays("a new value of the type", &[change], "exec.Command");
}

/// Review round 2: the registered handler only calls the helper that reads the request and runs
/// it. Control: a handler that does not call it.
#[test]
fn a_registration_of_a_caller_keeps_the_sink() {
    let before = NET_HTTP.replace(
        "\nfunc main",
        "\nfunc (t *tools) step(w http.ResponseWriter, r *http.Request) {\n\tt.runTool(w, r)\n}\n\nfunc handle(w http.ResponseWriter, r *http.Request) {\n\tt := &tools{}\n\tt.step(w, r)\n}\n\nfunc version(w http.ResponseWriter, r *http.Request) {\n\tw.WriteHeader(204)\n}\n\nfunc main",
    );
    let route = |handler: &str| {
        let route = format!("\thttp.HandleFunc(\"/new\", {handler})\n\thttp.Listen");
        edit("main.go", &before, "\thttp.Listen", &route)
    };
    stays("a method value", &[route("t.step")], "exec.Command");
    stays("through two calls", &[route("handle")], "exec.Command");
    preexisting("control", &[route("version")], "exec.Command");
    let views = DJANGO_VIEWS.replace("def run(", "def _do(").replace(
        "\n\nclass",
        "\n\ndef view(request):\n    return _do(request)\n\n\nclass",
    );
    let changes = [
        edit("app/views.py", &views, "VERSION = 1", "VERSION = 2"),
        edit(
            "app/urls.py",
            DJANGO_URLS,
            "]\n",
            "    path('new', views.view),\n]\n",
        ),
    ];
    stays("django", &changes, "os.system");
}

/// Review round 2: `++ i;` is printed as `+++ i;`, and with `-U0` the next hunk header follows it.
#[test]
fn an_added_line_that_looks_like_a_file_header_is_a_line_of_its_hunk() {
    for (name, old) in [("added", ""), ("replaced", "-- i;\n")] {
        let before = EXPRESS.replace("const version = 1;\n", &format!("let i = 0;\n{old}"));
        let after = before
            .replace(&format!("let i = 0;\n{old}"), "let i = 0;\n++ i;\n")
            .replace("  res.end();", "  res.send('ok');");
        let change = || ("app.js", &*before, after.clone());
        stays(name, &[change()], "child.exec");
        for shape in SHAPES {
            let (_, diff, _) = review(&[change()], shape, &[]);
            let parsed = prism::diff::DiffInput::parse_unified_diff(&diff);
            let files: Vec<_> = parsed.files.iter().map(|f| f.file_path.as_str()).collect();
            assert_eq!(files, ["app.js"], "{diff}");
            let line = |text| after.lines().position(|l| l == text).unwrap() + 1;
            let lines: Vec<_> = parsed.files[0].diff_lines.iter().copied().collect();
            assert_eq!(lines, [line("++ i;"), line("  res.send('ok');")], "{diff}");
        }
    }
}

const NEST: &str = "import { Controller, Post, Body, UseGuards } from '@nestjs/common';
import * as yaml from 'js-yaml';

@Controller('tools')
@UseGuards(SessionGuard)
export class ToolsController {
  private readonly limit = 1;

  @UseGuards(AdminGuard)
  // Runs one tool.
  @Post('run')
  run(@Body() body: string) {
    return yaml.load(body);
  }

  @Post('other')
  other(@Body() body: string) {
    return body;
  }
}
";

#[test]
fn a_decorator_above_a_comment_belongs_to_the_method() {
    let row = |name: &str, old: &str, new: &str| {
        let (path, before, after) = edit("tools.ts", NEST, old, new);
        let after = after.replace("return body;", "return body.trim();");
        stays(name, &[(path, before, after)], "yaml.load");
    };
    row("replaced", "AdminGuard", "AnyGuard");
    row("deleted", "  @UseGuards(AdminGuard)\n", "");
}

/// A guard of the whole class: its decorator, its base classes, its own fields.
#[test]
fn a_change_of_the_class_itself_keeps_the_sinks_of_its_methods() {
    let nest = |name: &str, old: &str, new: &str| {
        let (path, before, after) = edit("tools.ts", NEST, old, new);
        let after = after.replace("return body;", "return body.trim();");
        stays(name, &[(path, before, after)], "yaml.load");
    };
    nest("class decorator deleted", "@UseGuards(SessionGuard)\n", "");
    nest("class decorator replaced", "SessionGuard", "AnyGuard");
    let views = DJANGO_VIEWS.replace(
        "(View):\n",
        "(LoginRequiredMixin, View):\n    permission_classes = [IsAdminUser]\n\n",
    );
    let django = |name: &str, old: &str, new: &str| {
        stays(name, &[edit("views.py", &views, old, new)], "os.popen");
    };
    django("mixin removed", "(LoginRequiredMixin, View)", "(View)");
    django("class field changed", "[IsAdminUser]", "[]");
}

/// Control: a method added to the class, with the blank line that separates it.
#[test]
fn a_method_added_to_the_class_does_not_keep_the_sinks_of_the_others() {
    let new = "  }\n\n  // A new one.\n  version() {\n    return 1;\n  }\n\n  @Post('other')";
    let change = edit("tools.ts", NEST, "  }\n\n  @Post('other')", new);
    preexisting("added method", &[change], "yaml.load");
}

/// Control: the same file, a change in the other method only.
#[test]
fn a_change_in_another_method_does_not_keep_the_sink() {
    let change = edit("tools.ts", NEST, "return body;", "return body.trim();");
    preexisting("other method", &[change], "yaml.load");
}

/// The parse error is in the decorator, the function below it is clean.
#[test]
fn an_error_in_the_decorator_abstains() {
    let broken = GUARDED.replace("@login_required\n\n", "@login_required(x=)\n");
    let change = edit("views.py", &broken, "VERSION = 1", "VERSION = 2");
    stays("broken decorator", &[change], "os.system");
}

/// The line reads the request and calls the sink, but not one with the other: the source is
/// unknown.
#[test]
fn a_go_line_with_an_unrelated_request_read_abstains() {
    let source = "package main

import \"github.com/gin-gonic/gin\"

var version = 1

func show(c *gin.Context) {
\t_ = c.Query(\"q\"); c.File(\"fixed.txt\")
}

func get(c *gin.Context) {
\tc.File(c.Param(\"name\"))
}
";
    let change = || edit("main.go", source, "version = 1", "version = 2");
    stays("unrelated read", &[change()], "fixed.txt");
    preexisting("control: read in the argument", &[change()], "c.Param");
    // Round 2: the finding names the line that reads the request, not the changed one.
    let (findings, ..) = review(&[change()], &[], &[]);
    let inline = findings.iter().find(|f| f["line"] == 12).unwrap();
    let text = inline["description"].as_str().unwrap();
    assert!(
        text.contains("from line 12 reaches sink at line 12"),
        "{text}"
    );
    let diagram = inline["diagrams"][0].to_string();
    assert!(!diagram.contains("version"), "{diagram}");
}

const TWO_ROUTES: &str = "import os
from flask import Flask, request

app = Flask(__name__)
VERSION = 1


@app.route('/old')
def old():
    cmd = request.args['cmd']
    run_cmd(cmd)
    return 'ok'


def run_cmd(value):
    os.system(value)
";

const CONTEXT: &str = "from app import run_cmd


def forward(value):
    run_cmd(value)
";

const JOBS: &str = "from flask import Flask, request
from ctx import forward

app = Flask('jobs')


@app.route('/new')
def new():
    cmd = request.form['cmd']
    forward(cmd)
    return 'ok'
";

/// The sink has an unchanged route in its own file, and the changed caller reaches it through a
/// file outside the diff.
#[test]
fn a_changed_route_through_context_replaces_the_unchanged_one() {
    let sinks = |jobs: Change| {
        let app = edit("app.py", TWO_ROUTES, "VERSION = 1", "VERSION = 2");
        let context = ("ctx.py", CONTEXT, CONTEXT.to_string());
        let extra = ["--taint-context", "imports"];
        let (findings, diff, _) = review(&[app, context, jobs], &[], &extra);
        assert!(!diff.contains("ctx.py"), "{diff}");
        findings
            .into_iter()
            .filter(|f| f["file"] == "app.py" && f["line"] == 16)
            .collect::<Vec<_>>()
    };
    let found = sinks(edit("jobs.py", JOBS, "request.form", "request.args"));
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0]["category"], "taint_sink", "{found:#?}");
    // Control: the caller changes outside the route, so both routes were there before.
    let far = JOBS.replace("app = Flask('jobs')", "app = Flask('jobs')\nLIMIT = 1");
    let found = sinks(edit("jobs.py", &far, "LIMIT = 1", "LIMIT = 2"));
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0]["category"], "taint_sink_preexisting", "{found:#?}");
}

const WRAPPED_ROUTE: &str = "import os
from flask import Flask, request

app = Flask(__name__)
VERSION = 1


@app.route('/view')
def view():
    name = request.args['name']
    run(name)


def job(value):
    command = 'ls {}'.format(
        value,
    )
    run(command)


def load():
    text = read_text(1)
    job(text)


def run(command):
    os.system(command)
";

/// Known limit (#1093): only a wrapped assignment connects the changed line to a sink that has an
/// unchanged route of its own. The finding keeps its category, and stderr names the changed source.
#[test]
fn a_changed_source_that_a_wrapped_assignment_connects_is_noted() {
    let noted = |old, new| {
        let change = edit("app.py", WRAPPED_ROUTE, old, new);
        let (findings, _, stderr) = review(&[change], &[], &[]);
        let found: Vec<_> = findings.iter().filter(|f| f["line"] == 27).collect();
        assert_eq!(found.len(), 1, "{findings:#?}");
        assert_eq!(found[0]["category"], "taint_sink_preexisting");
        stderr.contains("app.py:27 is shown as a suggestion although a wrapped assignment")
    };
    assert!(noted("read_text(1)", "read_text(2)"));
    assert!(!noted("VERSION = 1", "VERSION = 2"), "control");
}
