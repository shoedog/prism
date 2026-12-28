use crate::common::*;

fn run_taint_python_single(
    source: &str,
    path: &str,
    diff_lines: BTreeSet<usize>,
) -> prism::slice::SliceResult {
    let parsed = ParsedFile::parse(path, source, Language::Python).unwrap();
    let mut files = BTreeMap::new();
    files.insert(path.to_string(), parsed);
    let diff = DiffInput {
        files: vec![DiffInfo {
            file_path: path.to_string(),
            modify_type: ModifyType::Modified,
            diff_lines,
        }],
    };
    algorithms::run_slicing_compat(
        &files,
        &diff,
        &SliceConfig::default().with_algorithm(SlicingAlgorithm::Taint),
        None,
    )
    .unwrap()
}

fn has_taint_sink_on(result: &prism::slice::SliceResult, line: usize) -> bool {
    result
        .findings
        .iter()
        .any(|f| is_taint_sink(f) && f.line == line)
}

fn has_taint_sink(result: &prism::slice::SliceResult) -> bool {
    result.findings.iter().any(|f| is_taint_sink(f))
}

#[test]
fn test_python_target_scoped_pydantic_field_only_source_reaches_sql() {
    let source = r#"from fastapi import FastAPI
from pydantic import BaseModel

app = FastAPI()

class Item(BaseModel):
    filter_field: str

@app.post("/items")
def create_item(item: Item):
    cursor.execute(f"SELECT * FROM x WHERE f = {item.filter_field}")
"#;
    let result = run_taint_python_single(source, "app.py", BTreeSet::from([1]));
    assert!(
        has_taint_sink_on(&result, 11),
        "FastAPI Pydantic model used only through item.field should reach SQL sink"
    );
}

#[test]
fn test_python_fastapi_type_annotated_receiver_taints_pydantic_source() {
    let source = r#"from fastapi import FastAPI
from pydantic import BaseModel

app: FastAPI = FastAPI()

class Item(BaseModel):
    filter_field: str

@app.post("/items")
def create_item(item: Item):
    cursor.execute(f"SELECT * FROM x WHERE f = {item.filter_field}")
"#;
    let result = run_taint_python_single(source, "app.py", BTreeSet::from([1]));
    assert!(
        has_taint_sink_on(&result, 11),
        "type-annotated FastAPI receiver should still mark route params as tainted"
    );
}

#[test]
fn test_python_target_scoped_source_does_not_taint_same_line_db_param() {
    let source = r#"from fastapi import FastAPI
from pydantic import BaseModel

app = FastAPI()

class Item(BaseModel):
    filter_field: str

@app.post("/items")
def create_item(item: Item, db: Session):
    cursor.execute(db)
"#;
    let result = run_taint_python_single(source, "app.py", BTreeSet::from([1]));
    assert!(
        !has_taint_sink_on(&result, 11),
        "line-scoped handler source must not taint unrelated db parameter"
    );
}

#[test]
fn test_python_fastapi_request_body_reaches_pickle_loads() {
    let source = r#"from fastapi import FastAPI, Request
import pickle

app = FastAPI()

@app.post("/upload")
async def upload(request: Request):
    return pickle.loads(await request.body())
"#;
    let result = run_taint_python_single(source, "app.py", BTreeSet::from([1]));
    assert!(
        has_taint_sink_on(&result, 8),
        "request: Request seed should taint request.body() at pickle.loads sink"
    );
}

#[test]
fn test_python_django_function_view_request_get_reaches_sql() {
    let source = r#"def lookup_view(request):
    q = request.GET.get("q")
    cursor.execute(f"SELECT * FROM users WHERE name = '{q}'")
"#;
    let result = run_taint_python_single(source, "views.py", BTreeSet::from([1]));
    assert!(
        has_taint_sink_on(&result, 3),
        "standalone Django-style function view request.GET data should reach SQL sink"
    );
}

#[test]
fn test_python_django_function_view_request_get_subscript_reaches_sql() {
    let source = r#"def lookup_view(request):
    q = request.GET["q"]
    cursor.execute(f"SELECT * FROM users WHERE name = '{q}'")
"#;
    let result = run_taint_python_single(source, "views.py", BTreeSet::from([1]));
    assert!(
        has_taint_sink_on(&result, 3),
        "standalone Django-style function view request.GET subscript data should reach SQL sink"
    );
}

#[test]
fn test_python_django_request_data_does_not_taint_same_line_literal_assignment() {
    let source = r#"def lookup_view(request):
    q = request.GET["q"]; other = "literal"
    cursor.execute(other)
"#;
    let result = run_taint_python_single(source, "views.py", BTreeSet::from([1]));
    assert!(
        !has_taint_sink_on(&result, 3),
        "Django request data should taint the assigned target, not unrelated same-line defs"
    );
}

#[test]
fn test_python_generic_request_get_outside_django_view_shape_does_not_taint_sql() {
    let source = r#"def helper(request):
    q = request.GET.get("q")
    cursor.execute(f"SELECT * FROM users WHERE name = '{q}'")
"#;
    let result = run_taint_python_single(source, "worker.py", BTreeSet::from([1]));
    assert!(
        !has_taint_sink_on(&result, 3),
        "request.GET without Django imports, views.py, or view-like function name should not taint"
    );
}

#[test]
fn test_python_django_function_view_request_method_reaches_sql() {
    let source = r#"def lookup_view(request):
    method = request.method
    cursor.execute(f"SELECT * FROM logs WHERE method = '{method}'")
"#;
    let result = run_taint_python_single(source, "views.py", BTreeSet::from([1]));
    assert!(
        has_taint_sink_on(&result, 3),
        "Django request.method should be modeled as client-controlled request data"
    );
}

#[test]
fn test_python_request_param_without_django_data_accessor_does_not_taint_sql() {
    let source = r#"def helper(request):
    q = request.user["name"]
    cursor.execute(f"SELECT * FROM users WHERE name = '{q}'")
"#;
    let result = run_taint_python_single(source, "views.py", BTreeSet::from([1]));
    assert!(
        !has_taint_sink_on(&result, 3),
        "bare request parameter should not be tainted without a Django request data accessor"
    );
}

#[test]
fn test_python_django_imported_function_view_request_get_reaches_sql() {
    let source = r#"from django.db import connection

def lookup_view(request):
    q = request.GET.get("q")
    with connection.cursor() as cursor:
        cursor.execute(f"SELECT * FROM users WHERE name = '{q}'")
"#;
    let result = run_taint_python_single(source, "views.py", BTreeSet::from([1]));
    assert!(
        has_taint_sink_on(&result, 6),
        "standalone Django function view request.GET data should reach SQL sink"
    );
}

#[test]
fn test_python_flask_route_request_args_reaches_sql() {
    let source = r#"from flask import Flask, request

app = Flask(__name__)

@app.route("/lookup")
def lookup():
    q = request.args.get("q")
    cursor.execute(f"SELECT * FROM users WHERE name = '{q}'")
"#;
    let result = run_taint_python_single(source, "app.py", BTreeSet::from([1]));
    assert!(
        has_taint_sink_on(&result, 8),
        "Flask route request.args assignment should reach SQL sink"
    );
}

#[test]
fn test_python_flask_request_source_is_route_scoped() {
    let source = r#"from flask import Flask, request

app = Flask(__name__)

@app.route("/")
def index():
    return "ok"

def helper():
    q = request.args.get("q")
    cursor.execute(f"SELECT * FROM users WHERE name = '{q}'")
"#;
    let result = run_taint_python_single(source, "app.py", BTreeSet::from([1]));
    assert!(
        !has_taint_sink_on(&result, 11),
        "Flask request.* outside registered route handlers should not seed taint"
    );
}

#[test]
fn test_python_flask_request_data_does_not_taint_same_line_literal_assignment() {
    let source = r#"from flask import Flask, request

app = Flask(__name__)

@app.route("/lookup")
def lookup():
    q = request.args.get("q"); other = "literal"
    cursor.execute(other)
"#;
    let result = run_taint_python_single(source, "app.py", BTreeSet::from([1]));
    assert!(
        !has_taint_sink_on(&result, 8),
        "Flask request data should taint the assigned target, not unrelated same-line defs"
    );
}

#[test]
fn test_python_flask_inline_request_arg_reaches_template_sink() {
    let source = r#"from flask import Flask, request, render_template_string

app = Flask(__name__)

@app.route("/profile")
def profile():
    return render_template_string("{{ greeting | safe }}", greeting=request.args.get("name"))
"#;
    let result = run_taint_python_single(source, "app.py", BTreeSet::from([1]));
    assert!(
        has_taint_sink_on(&result, 7),
        "inline Flask request.args access should taint the template keyword value"
    );
}

#[test]
fn test_python_flask_tuple_assignment_only_taints_matching_request_target() {
    let source = r#"from flask import Flask, request

app = Flask(__name__)

@app.route("/lookup")
def lookup():
    q, other = request.args.get("q"), "literal"
    cursor.execute(other)
"#;
    let result = run_taint_python_single(source, "app.py", BTreeSet::from([1]));
    assert!(
        !has_taint_sink_on(&result, 8),
        "mixed tuple assignment should not taint literal siblings of request-derived values"
    );
}

#[test]
fn test_python_flask_walrus_request_arg_reaches_sql() {
    let source = r#"from flask import Flask, request

app = Flask(__name__)

@app.route("/lookup")
def lookup():
    if (q := request.args.get("q")):
        cursor.execute(f"SELECT * FROM users WHERE name = '{q}'")
"#;
    let result = run_taint_python_single(source, "app.py", BTreeSet::from([1]));
    assert!(
        has_taint_sink_on(&result, 8),
        "walrus-bound Flask request data should seed the bound variable"
    );
}

#[test]
fn test_python_render_template_string_autoescape_safe_no_flat_leak() {
    let source = r#"from flask import Flask, request, render_template_string

app = Flask(__name__)

@app.route("/profile")
def profile():
    name = request.args.get("name")
    return render_template_string("Hello {{ name }}", name=name)
"#;
    let result = run_taint_python_single(source, "app.py", BTreeSet::from([1]));
    assert!(
        !has_taint_sink_on(&result, 8),
        "default-autoescaped render_template_string should not leak through flat fallback"
    );
}

#[test]
fn test_python_render_template_string_safe_filter_fires() {
    let source = r#"from flask import Flask, request, render_template_string

app = Flask(__name__)

@app.route("/profile")
def profile():
    name = request.args.get("name")
    return render_template_string("Hello {{ name | safe }}", name=name)
"#;
    let result = run_taint_python_single(source, "app.py", BTreeSet::from([1]));
    assert!(
        has_taint_sink_on(&result, 8),
        "inline | safe disables autoescape for tainted keyword value"
    );
}

#[test]
fn test_python_render_template_string_multiline_safe_filter_fires() {
    let source = r#"from flask import Flask, request, render_template_string

app = Flask(__name__)

@app.route("/profile")
def profile():
    provider = request.args.get("provider")
    return render_template_string(
        "{{ provider | safe }}",
        provider=provider,
    )
"#;
    let result = run_taint_python_single(source, "app.py", BTreeSet::from([1]));
    assert!(
        has_taint_sink(&result),
        "multi-line inline | safe must fire for the tainted keyword value"
    );
}

#[test]
fn test_python_render_template_string_multiline_autoescape_safe_no_flat_leak() {
    let source = r#"from flask import Flask, request, render_template_string

app = Flask(__name__)

@app.route("/profile")
def profile():
    provider = request.args.get("provider")
    return render_template_string(
        "Hello {{ provider }}",
        provider=provider,
    )
"#;
    let result = run_taint_python_single(source, "app.py", BTreeSet::from([1]));
    assert!(
        !has_taint_sink(&result),
        "multi-line default-autoescaped render must not leak through flat fallback"
    );
}

#[test]
fn test_python_render_template_string_safe_filter_keyword_coupling() {
    let source = r#"from flask import Flask, request, render_template_string

app = Flask(__name__)

@app.route("/profile")
def profile():
    y = request.args.get("name")
    return render_template_string("Hello {{ x | safe }}", x="literal", y=y)
"#;
    let result = run_taint_python_single(source, "app.py", BTreeSet::from([1]));
    assert!(
        !has_taint_sink_on(&result, 8),
        "tainted y should not fire when only x is rendered with | safe"
    );
}

#[test]
fn test_python_format_html_arg0_only_policy() {
    let source = r#"from django.utils.html import format_html

def unsafe(fmt, value):
    return format_html(fmt, value)

def safe(value):
    return format_html("<b>{}</b>", value)
"#;
    let unsafe_result = run_taint_python_single(source, "views.py", BTreeSet::from([3]));
    assert!(has_taint_sink_on(&unsafe_result, 4));

    let safe_result = run_taint_python_single(source, "views.py", BTreeSet::from([6]));
    assert!(
        !has_taint_sink_on(&safe_result, 7),
        "format_html with literal format string must not fire for tainted arg1"
    );
}

/// A method named `remove` that removes a file (pandas' benchmark base class): the call of it is
/// no file removal by name, and the `os.remove` inside is reported in its place (#1158).
#[test]
fn test_python_own_remove_method_is_reported_at_its_os_remove() {
    let source = "\
import os

class Base:
    def remove(self, f):
        try:
            os.remove(f)
        except OSError:
            pass

class Hdf(Base):
    def teardown(self, name):
        path = name
        self.remove(path)
";
    let only_the_caller = run_taint_python_single(source, "hdf.py", BTreeSet::from([12]));
    assert!(has_taint_sink_on(&only_the_caller, 6));
    assert!(!has_taint_sink_on(&only_the_caller, 13));
    let whole_file = run_taint_python_single(source, "hdf.py", (1..=13).collect());
    assert!(has_taint_sink_on(&whole_file, 6));
    assert!(!has_taint_sink_on(&whole_file, 13));
}

/// A call that has no name of its own (`make()(v)`, `handlers[0](v)`) beside a template call on one
/// line, before and after it: the answer is that of the template call alone.
#[test]
fn test_python_render_template_string_beside_a_call_without_a_name() {
    for (template, fires) in [
        (r#"render_template_string(name)"#, true),
        (r#"render_template_string("{{ n | safe }}", n=name)"#, true),
        (r#"render_template_string("{{ n }}", n=name)"#, false),
    ] {
        for other in ["make()(name)", "handlers[0](name)"] {
            for line in [
                template.to_string(),
                format!("{other}; {template}"),
                format!("{template}; {other}"),
            ] {
                let source = format!(
                    r#"from flask import Flask, request, render_template_string

app = Flask(__name__)

@app.route("/profile")
def profile():
    name = request.args.get("name")
    {line}
"#
                );
                let result = run_taint_python_single(&source, "app.py", BTreeSet::from([1]));
                assert_eq!(has_taint_sink_on(&result, 8), fires, "{line}");
            }
        }
    }
}

/// A client name bound a second time stays a client from its first binding on; a call before that
/// is none.
#[test]
fn test_python_client_bound_twice_counts_from_its_first_binding() {
    for (second, bodies) in [
        ("client = aiohttp.ClientSession()", ""),
        ("client = make_client()", ""),
        ("async with aiohttp.ClientSession() as client:", "    "),
    ] {
        let source = format!(
            r#"import aiohttp

async def fetch(url, client):
    await client.get(url)
    client = aiohttp.ClientSession()
    await client.get(url)
    {second}
    {bodies}await client.get(url)
"#
        );
        let result = run_taint_python_single(&source, "app.py", BTreeSet::from([3]));
        let lines = [4, 6, 8].map(|line| has_taint_sink_on(&result, line));
        assert_eq!(lines, [false, true, true], "{second}");
    }
}
