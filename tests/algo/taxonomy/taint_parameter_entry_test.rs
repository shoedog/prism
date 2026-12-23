//! A parameter starts where control enters its function (#1122).
//!
//! The parameter is defined on the signature, which holds no CFG statement. Rows whose name
//! starts with `red_` fail on main at 8b291dbb6; the others pin what must not move.

use crate::common::*;

const FASTAPI: &str = "import os
from fastapi import FastAPI, Request
from pydantic import BaseModel

app = FastAPI()


class Item(BaseModel):
    name: str


";
const DJANGO: &str = "import os
from django.http import HttpResponse


";

/// A statement pair outside the function under test: with it the graph has a CFG edge, whatever
/// the row itself holds. Without any edge the walk is pure data flow.
const OTHER: &str = "


def other():
    a = 1
    return a
";

/// The lines of the taint sinks of `source` when the lines that hold `diff` are the diff.
fn sinks(path: &str, language: Language, source: &str, diff: &str) -> BTreeSet<usize> {
    let diff_lines: BTreeSet<usize> = lines_with(source, diff);
    assert!(!diff_lines.is_empty(), "no line holds {diff:?}");
    let parsed = ParsedFile::parse(path, source, language).unwrap();
    assert_eq!(parsed.parse_error_count, 0, "fixture must parse:\n{source}");
    let files = BTreeMap::from([(path.to_string(), parsed)]);
    let diff = DiffInput {
        files: vec![DiffInfo {
            file_path: path.to_string(),
            modify_type: ModifyType::Modified,
            diff_lines,
        }],
    };
    let config = SliceConfig::default().with_algorithm(SlicingAlgorithm::Taint);
    let result = algorithms::run_slicing_compat(&files, &diff, &config, None).unwrap();
    result
        .findings
        .iter()
        .filter(|f| f.category.as_deref() == Some("taint_sink"))
        .map(|f| f.line)
        .collect()
}

fn lines_with(source: &str, text: &str) -> BTreeSet<usize> {
    let numbered = source.lines().enumerate();
    numbered
        .filter(|(_, line)| line.contains(text))
        .map(|(row, _)| row + 1)
        .collect()
}

/// The diff is the `os.system` line, so only a framework parameter can be the source.
#[track_caller]
fn handler(head: &str, body: &str, found: bool) {
    let source = format!("{head}{body}{OTHER}");
    let got = sinks("app.py", Language::Python, &source, "os.system");
    let want = if found {
        lines_with(&source, "os.system")
    } else {
        BTreeSet::new()
    };
    assert_eq!(got, want, "{source}");
}

#[test]
fn red_fastapi_handler_with_a_second_statement() {
    handler(
        FASTAPI,
        "@app.post(\"/run\")\ndef run(item: Item):\n    x = 1\n    os.system(item.name)\n",
        true,
    );
}

#[test]
fn red_fastapi_handler_beside_another_function() {
    handler(
        FASTAPI,
        "@app.post(\"/run\")\ndef run(item: Item):\n    os.system(item.name)\n",
        true,
    );
}

#[test]
fn red_fastapi_request_parameter() {
    handler(
        FASTAPI,
        "@app.get(\"/run\")\ndef run(request: Request):\n    x = 1\n    os.system(request.query_params[\"q\"])\n",
        true,
    );
}

#[test]
fn red_fastapi_value_carried_by_a_local() {
    handler(
        FASTAPI,
        "@app.post(\"/run\")\ndef run(item: Item):\n    cmd = str(item)\n    os.system(cmd)\n",
        true,
    );
}

#[test]
fn red_django_view_with_a_second_statement() {
    let body = "def view(request):\n    x = 1\n    os.system(request.META[\"q\"])\n    return HttpResponse(x)\n";
    handler(DJANGO, body, true);
    handler(DJANGO, &format!("@csrf_exempt\n{body}"), true);
}

#[test]
fn red_method_parameter() {
    handler(
        DJANGO,
        "class V:\n    def get(self, request):\n        x = 1\n        os.system(request.META[\"q\"])\n",
        true,
    );
}

#[test]
fn red_async_handler() {
    handler(
        FASTAPI,
        "@app.post(\"/run\")\nasync def run(item: Item):\n    x = 1\n    os.system(item.name)\n",
        true,
    );
}

#[test]
fn red_two_decorators() {
    handler(
        FASTAPI,
        "@app.get(\"/a\")\n@app.post(\"/run\")\ndef run(item: Item):\n    x = 1\n    os.system(item.name)\n",
        true,
    );
}

#[test]
fn red_signature_over_several_lines() {
    handler(
        FASTAPI,
        "@app.post(\"/run\")\ndef run(\n    n: int,\n    item: Item,\n):\n    x = 1\n    os.system(item.name)\n",
        true,
    );
}

#[test]
fn red_parameter_with_a_default() {
    handler(
        FASTAPI,
        "@app.post(\"/run\")\ndef run(item: Item = Body(...), n: int = 3):\n    x = n\n    os.system(item.name)\n",
        true,
    );
}

#[test]
fn red_decorated_function_on_one_line() {
    // The decorator line is the signature line that holds no statement.
    handler(
        FASTAPI,
        "@app.post(\"/run\")\ndef run(item: Item): os.system(item.name)\n",
        true,
    );
}

#[test]
fn red_handler_defined_in_a_function() {
    handler(
        FASTAPI,
        "def make():\n    y = 1\n\n    @app.post(\"/run\")\n    def run(item: Item):\n        x = 1\n        os.system(item.name)\n\n    return run\n",
        true,
    );
}

#[test]
fn red_body_that_starts_with_a_nested_function() {
    // `def` is no CFG statement: control goes on to the first statement after it.
    handler(
        FASTAPI,
        "@app.post(\"/run\")\ndef run(item: Item):\n    def inner():\n        return 1\n\n    os.system(item.name)\n",
        true,
    );
}

#[test]
fn red_sink_in_a_branch() {
    handler(
        FASTAPI,
        "@app.post(\"/run\")\ndef run(item: Item):\n    if item.name:\n        os.system(item.name)\n    return 1\n",
        true,
    );
}

#[test]
fn red_changed_signature_reaches_the_unchanged_body() {
    for (path, language, source, sink) in [
        ("a.py", Language::Python, "import os\n\n\ndef run(cmd):\n    x = \"ls \" + cmd\n    os.system(x)\n", "os.system"),
        ("a.js", Language::JavaScript, "const { exec } = require(\"child_process\");\nfunction run(cmd) {\n  const x = 1;\n  exec(cmd);\n}\n", "exec(cmd)"),
        ("a.go", Language::Go, "package a\n\nimport \"os/exec\"\n\nfunc run(cmd string) {\n\tx := 1\n\texec.Command(cmd)\n\t_ = x\n}\n", "exec.Command"),
        ("a.c", Language::C, "#include <stdlib.h>\nint run(char *cmd) {\n  int x = 1;\n  system(cmd);\n  return x;\n}\n", "system(cmd)"),
    ] {
        let got = sinks(path, language, source, " run(");
        assert_eq!(got, lines_with(source, sink), "{path}");
    }
}

#[test]
fn dead_code_after_a_return_stays_out() {
    handler(
        FASTAPI,
        "@app.post(\"/run\")\ndef run(item: Item):\n    return 1\n    os.system(item.name)\n",
        false,
    );
    handler(
        DJANGO,
        "def view(request):\n    if request.user:\n        return 1\n    else:\n        return 2\n    os.system(request.GET[\"q\"])\n",
        false,
    );
    let source = "import os\n\n\ndef run(cmd):\n    x = 1\n    return x\n    os.system(cmd)\n";
    let got = sinks("a.py", Language::Python, source, "def run");
    assert_eq!(got, BTreeSet::new());
}

#[test]
fn a_sink_without_the_parameter_stays_silent() {
    handler(
        FASTAPI,
        "@app.post(\"/run\")\ndef run(item: Item):\n    x = \"ls\"\n    os.system(x)\n",
        false,
    );
}

#[test]
fn a_closure_that_reads_the_parameter_stays_silent() {
    // The closure's statements are no part of the handler's control flow.
    handler(
        FASTAPI,
        "@app.post(\"/run\")\ndef run(item: Item):\n    x = 1\n\n    def inner():\n        os.system(item.name)\n\n    inner()\n",
        false,
    );
}

#[test]
fn a_changed_continuation_line_of_a_signature_is_no_parameter_seed() {
    let source = "import os\n\n\ndef run(\n    n,\n    cmd,\n):\n    x = 1\n    os.system(cmd)\n";
    let got = sinks("a.py", Language::Python, source, "    cmd,");
    assert_eq!(got, BTreeSet::new());
}

#[test]
fn known_limit_a_rebound_parameter_is_still_reported() {
    // The references of a framework parameter are listed by name, so an overwrite does not end
    // them. Silent before #1122, like every read of the parameter in such a body.
    handler(
        FASTAPI,
        "@app.post(\"/run\")\ndef run(item: Item):\n    item = \"ls\"\n    os.system(item)\n",
        true,
    );
}

#[test]
fn known_limit_an_attribute_carried_by_a_local_stays_silent() {
    // A Python parameter that is read only through attributes has no entry definition, so
    // nothing carries `item.name` into `cmd`.
    handler(
        FASTAPI,
        "@app.post(\"/run\")\ndef run(item: Item):\n    cmd = item.name\n    os.system(cmd)\n",
        false,
    );
}

#[test]
fn request_reads_in_the_body_keep_their_source() {
    for (path, language, source, sink) in [
        ("a.js", Language::JavaScript, "const express = require(\"express\");\nconst { exec } = require(\"child_process\");\nconst app = express();\napp.get(\"/run\", (req, res) => {\n  const x = 1;\n  const q = req.query.q;\n  exec(q);\n  res.send(x);\n});\n", "exec(q)"),
        ("a.go", Language::Go, "package main\n\nimport (\n\t\"net/http\"\n\t\"os/exec\"\n)\n\nfunc run(w http.ResponseWriter, r *http.Request) {\n\tx := 1\n\tq := r.URL.Query().Get(\"q\")\n\texec.Command(\"sh\", \"-c\", q)\n\t_ = x\n}\n", "exec.Command"),
    ] {
        let got = sinks(path, language, source, sink);
        assert_eq!(got, lines_with(source, sink), "{path}");
    }
}

/// A changed signature row (the one that holds `diff`) reaches exactly the rows that hold `SINK`.
#[track_caller]
fn signature(path: &str, language: Language, source: &str, diff: &str) {
    let got = sinks(path, language, source, diff);
    assert_eq!(got, lines_with(source, "SINK"), "{source}");
}

const EXEC: &str = "const { exec } = require(\"child_process\");\n";
const EXEC_TS: &str = "import { exec } from \"child_process\";\n";
const OTHER_JS: &str = "\nfunction other() {\n  const a = 1;\n  return a;\n}\n";
const GO: &str =
    "package a\n\nimport \"os/exec\"\n\nfunc other() int {\n\ta := 1\n\treturn a\n}\n\n";

#[track_caller]
fn js(body: &str, diff: &str) {
    let source = format!("{EXEC}{body}{OTHER_JS}");
    signature("a.js", Language::JavaScript, &source, diff);
}

#[track_caller]
fn tsx(body: &str, diff: &str) {
    let source = format!("{EXEC_TS}{body}{OTHER_JS}");
    signature("a.tsx", Language::Tsx, &source, diff);
}

#[track_caller]
fn python(body: &str, diff: &str) {
    let source = format!("import os\n\n\n{body}{OTHER}");
    signature("a.py", Language::Python, &source, diff);
}

#[track_caller]
fn go(body: &str, diff: &str) {
    signature("a.go", Language::Go, &format!("{GO}{body}"), diff);
}

#[test]
fn red_callable_defined_inside_a_function() {
    // The signature row holds a statement of the outer function, none of the callable's own.
    js("function outer() {\n  const run = (cmd) => {\n    const x = 1;\n    exec(cmd); // SINK\n    return x;\n  };\n  return run;\n}\n", "const run");
    js("function outer() {\n  return function inner(cmd) {\n    const x = 1;\n    exec(cmd); // SINK\n    return x;\n  };\n}\n", "function inner");
    js("function outer() {\n  return {\n    n: 1, run(cmd) {\n      const x = 1;\n      exec(cmd); // SINK\n      return x;\n    },\n  };\n}\n", "run(cmd)");
    js("function setup(app) {\n  app.get(\"/run\", (req, res) => {\n    const c = req.query.c;\n    exec(c); // SINK\n    res.end();\n  });\n}\n", "app.get");
    js("function all(items) {\n  items.forEach((cmd) => {\n    const x = 1;\n    exec(cmd); // SINK\n    return x;\n  });\n}\n", "items.forEach");
}

#[test]
fn red_second_function_on_one_row() {
    js("function a(p) { return p; } function run(cmd) {\n  const x = 1;\n  exec(cmd); // SINK\n  return x;\n}\n", "function a(");
}

#[test]
fn red_go_function_literal() {
    go("func outer() func(string) {\n\trun := func(cmd string) {\n\t\tx := 1\n\t\texec.Command(cmd) // SINK\n\t\t_ = x\n\t}\n\treturn run\n}\n", "run :=");
    go("func outer() func(string) {\n\treturn func(cmd string) {\n\t\tif len(cmd) > 1 {\n\t\t\texec.Command(\n\t\t\t\t\"sh\", \"-c\",\n\t\t\t\tcmd, // SINK\n\t\t\t)\n\t\t}\n\t}\n}\n", "return func");
    go("func outer() {\n\tregister(\"x\", func(cmd string) {\n\t\texec.Command(cmd) // SINK\n\t})\n}\n", "register(");
}

#[test]
fn dead_code_in_a_go_function_literal_stays_out() {
    go("func outer() func(string) {\n\trun := func(cmd string) {\n\t\tx := 1\n\t\t_ = x\n\t\treturn\n\t\texec.Command(cmd)\n\t}\n\treturn run\n}\n", "run :=");
}

#[test]
fn red_destructured_parameter() {
    for formals in [
        "{ cmd }",
        "{ name: cmd }",
        "{ cmd = \"ls\" }",
        "{ cmd } = {}",
        "{ options: { cmd } }",
        "{ id, ...cmd }",
        "id, { cmd }",
        "{ id, cmd }, next",
    ] {
        js(
            &format!("function run({formals}) {{\n  const x = 1;\n  exec(cmd); // SINK\n  return x;\n}}\n"),
            "function run(",
        );
    }
}

#[test]
fn red_destructured_props_of_a_component() {
    tsx("type Props = { cmd: string; title: string };\n\nexport const Run = ({ cmd, title }: Props) => {\n  const label = title.trim();\n  exec(cmd); // SINK\n  return <b>{label}</b>;\n};\n", "export const Run");
    tsx("type Props = { cmd: string; title: string };\n\nexport default function Run({\n  title,\n  cmd,\n}: Props) {\n  const label = title.trim();\n  exec(cmd); // SINK\n  return <b>{label}</b>;\n}\n", "function Run(");
}

#[test]
fn red_destructured_framework_parameter() {
    // The diff is the sink row: only the `@Body()` parameter can be the source.
    let source = "import { Body, Controller, Post } from \"@nestjs/common\";\nimport { exec } from \"child_process\";\n\n@Controller(\"jobs\")\nexport class JobController {\n  @Post()\n  run(@Body() { name, cmd: job }: JobDto) {\n    const label = name.trim();\n    exec(job); // SINK\n    return label;\n  }\n}\n";
    signature("jobs.ts", Language::TypeScript, source, "SINK");
}

#[test]
fn destructured_names_without_a_definition_stay_silent() {
    // The producer gives neither an array pattern nor a computed default a definition.
    js(
        "function run([cmd]) {\n  const x = 1;\n  exec(cmd);\n  return x;\n}\n",
        "function run(",
    );
    js(
        "function run({ cmd = first() }) {\n  const x = 1;\n  exec(cmd);\n  return x;\n}\n",
        "function run(",
    );
}

#[test]
fn red_expression_body_below_the_signature() {
    js("const run = (cmd) =>\n  exec(cmd); // SINK\n", "const run");
    js(
        "const run = (opts, cb) =>\n  exec(\n    opts.cmd, // SINK\n    cb,\n  );\n",
        "const run",
    );
    js(
        "const run = ({ cmd }) => (\n  exec(cmd) // SINK\n);\n",
        "const run",
    );
    js(
        "const run = (cmd, xs) =>\n  xs.map((x) =>\n    exec(cmd), // SINK\n  );\n",
        "const run",
    );
}

#[test]
fn the_callable_an_arrow_returns_is_not_entered() {
    for body in [
        "const run = (cmd) => (x) => {\n  const y = x;\n  exec(cmd);\n  return y;\n};\n",
        "const run = (cmd) =>\n  (x) => {\n    const y = x;\n    exec(cmd);\n    return y;\n  };\n",
        "const run = (cmd) => (\n  (x) =>\n    exec(cmd)\n);\n",
        "const run = (cmd) => {\n  return (x) => {\n    const y = x;\n    exec(cmd);\n    return y;\n  };\n};\n",
    ] {
        js(body, "const run");
    }
}

#[test]
fn red_body_that_starts_with_a_with_statement() {
    python(
        "def run(cmd):\n    with os.popen(cmd) as f:  # SINK\n        return f.read()\n",
        "def run",
    );
    python("async def run(cmd):\n    async with os.popen(cmd) as f:  # SINK\n        return await f.read()\n", "def run");
    python("def run(cmd):\n    with lock:\n        with os.popen(cmd) as f:  # SINK\n            return f.read()\n", "def run");
    python("def run(cmd):\n    with (\n        lock,\n        os.popen(cmd) as f,  # SINK\n    ):\n        return f.read()\n", "def run");
    python(
        "def run(cmd):\n    with os.popen(cmd):  # SINK\n        pass\n",
        "def run",
    );
    js(
        "function run(cmd) {\n  with (exec(cmd)) { // SINK\n    const y = 1;\n  }\n}\n",
        "function run(",
    );
}

#[test]
fn a_closure_in_a_leading_with_statement_stays_silent() {
    python("def run(cmd):\n    with lock:\n        def inner():\n            os.system(cmd)\n\n        x = 1\n    return x\n", "def run");
}

#[test]
fn known_limit_a_formal_without_a_definition_stays_silent() {
    // Java formals have no definition in the graph, nor does a formal that is read only inside
    // a chained call. No seed exists, whatever the entry rule says.
    let java = "class A {\n  void run(String cmd) {\n    int x = 1;\n    Runtime.getRuntime().exec(cmd);\n    x = 2;\n  }\n}\n";
    signature("A.java", Language::Java, java, "void run");
    python(
        "def run(cmd):\n    x = 1\n    return os.popen(cmd).read()\n",
        "def run",
    );
    go(
        "func run(cmd string) {\n\tx := 1\n\t_ = x\n\texec.Command(cmd).Run()\n}\n",
        "func run",
    );
}

#[test]
fn known_limit_a_changed_row_below_the_first_row_of_a_signature() {
    // The definition sits on the first row: the decorator's, or the return type's in C.
    python(
        "@task\ndef run(cmd):\n    x = 1\n    os.system(cmd)\n    return x\n",
        "def run",
    );
    let c = "#include <stdlib.h>\nstatic int\nrun(char *cmd) {\n  int x = 1;\n  system(cmd);\n  return x;\n}\n";
    signature("a.c", Language::C, c, "run(");
}

#[test]
fn known_limit_a_sink_beside_the_read_on_one_row() {
    // Sinks are matched per row, so a sink that takes a constant counts beside a read.
    python(
        "def run(cmd):\n    x = 1\n    record(cmd); os.system(\"ls\")  # SINK\n    return x\n",
        "def run",
    );
}
