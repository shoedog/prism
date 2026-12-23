//! #622 D1, review round 1 of PR #1119: rows made from diffs that `git diff` really produced.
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

/// Controls: the name occurs on a changed line, but the line hands the function to nobody.
#[test]
fn a_changed_line_that_only_calls_or_imports_the_name_does_not_keep_the_sink() {
    let row = |name: &str, new: &str| {
        let change = edit("app.js", EXPRESS, "const version = 1;", new);
        preexisting(name, &[change], "child.exec");
    };
    row("another route", "app.get('/version', requireAdmin);");
    row("an ordinary call", "const version = () => runTool();");
    row("a method of the same name", "tools.runTool(1);");
    row("an object key", "const labels = { runTool: 1 };");
    row("a string", "const label = 'runTool';");
    row("a comment", "const version = 2; // runTool");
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
    let class = [views(), urls("path('run', views.RunView.as_view()),")];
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

/// Control: a whole function goes, its decorator included. The handler below it is untouched.
#[test]
fn a_whole_decorated_function_deleted_above_the_handler_does_not_keep_the_sink() {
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
    preexisting("deleted", &[("views.py", &*before, after)], "os.system");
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
/// file outside the diff. The finding names the route the diff has a part in.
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
    let text = found[0]["description"].as_str().unwrap();
    assert!(text.contains("from jobs.py:9 "), "{text}");
    assert!(text.contains("through taint context: ctx.py"), "{text}");
    let diagram = found[0]["diagrams"][0].to_string();
    assert!(diagram.contains("jobs.py:9"), "{diagram}");
    // Control: the caller changes outside the route, so both routes were there before.
    let far = JOBS.replace("app = Flask('jobs')", "app = Flask('jobs')\nLIMIT = 1");
    let found = sinks(edit("jobs.py", &far, "LIMIT = 1", "LIMIT = 2"));
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0]["category"], "taint_sink_preexisting", "{found:#?}");
}
