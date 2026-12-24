//! S3 (lane 6 port, Refs #845, #1079): `provenance` reports `user_input`/`concern` on a changed
//! line for a certified request read of a FastAPI handler, behind a two-stage whole-repository
//! load. Fixtures are inline. Row names follow the slice design (T1-T13); `O` is the opt-out arm
//! (`PRISM_REQUEST_READS=off`), whose output is the output of the build before the slice, frozen
//! below from that build.
//!
//! Fixture `A` is `app.py`: line 3 the registration, line 4 the signature, line 5 `use(q)`, line 6
//! `return item_id`; the diff is lines 5 and 6.
use prism::slice::{SliceConfig, SlicingAlgorithm};
use prism_review::api::{
    build_context, load_review_inputs, request_read_facts, run_algorithm, AlgorithmParams,
    ReviewOptions,
};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Output;
use tempfile::TempDir;

const A: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/{item_id}\")\ndef f(item_id: int, q: str):\n    use(q)\n    return item_id\n";
const HIGH: &str = "user_input origin: HIGH — requires validation/sanitization";

fn h(name: &str, channel: &str, handler: &str) -> String {
    format!("variable '{name}' has {HIGH} (FastAPI {channel} parameter of handler '{handler}')")
}

fn repo(files: &[(&str, &str)]) -> TempDir {
    let dir = TempDir::new().unwrap();
    for (path, source) in files {
        let full = dir.path().join(path);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, source).unwrap();
    }
    dir
}

fn diff_text(diff: &[(&str, &[usize])]) -> String {
    let files: Vec<Value> = diff
        .iter()
        .map(|(path, lines)| json!({"file_path": path, "modify_type": "Modified", "diff_lines": lines}))
        .collect();
    json!({ "files": files }).to_string()
}

/// One invocation; `format` is `targets` for the targets subcommand.
fn go(
    dir: &Path,
    diff: &[(&str, &[usize])],
    format: &str,
    extra: &[&str],
    env: &[(&str, &str)],
) -> Output {
    let spool = TempDir::new().unwrap();
    let diff_path = spool.path().join("diff.json");
    fs::write(&diff_path, diff_text(diff)).unwrap();
    let mut command = crate::prism_std();
    command
        .env_remove("PRISM_REQUEST_READS")
        .env_remove("PRISM_REQUEST_READS_TRACE");
    if format == "targets" {
        command.arg("targets");
    }
    command
        .args(["--repo", dir.to_str().unwrap()])
        .args(["--diff", diff_path.to_str().unwrap()])
        .args(["--algorithm", "provenance"]);
    if format != "targets" {
        command.args(["--format", format]);
    }
    command.args(extra);
    for (key, value) in env {
        command.env(key, value);
    }
    command.output().unwrap()
}

const FORMATS: [&str; 4] = ["json", "review", "sarif", "targets"];
const OFF: [(&str, &str); 1] = [("PRISM_REQUEST_READS", "off")];
const TRACE: [(&str, &str); 1] = [("PRISM_REQUEST_READS_TRACE", "1")];

fn doc(output: &Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("{error}: {}", String::from_utf8_lossy(&output.stdout)))
}

/// The `request-reads:` trace line of a run as key/value pairs.
fn trace(output: &Output) -> BTreeMap<String, String> {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let line = stderr
        .lines()
        .find(|line| line.starts_with("request-reads: "))
        .unwrap_or_else(|| panic!("no trace line in {stderr}"));
    (line["request-reads: ".len()..].split(' '))
        .map(|pair| {
            let (key, value) = pair.split_once('=').unwrap();
            (key.to_owned(), value.to_owned())
        })
        .collect()
}

fn fact_lines(output: &Output) -> Vec<String> {
    (String::from_utf8_lossy(&output.stderr).lines())
        .filter(|line| line.starts_with("request-reads-fact\t"))
        .map(str::to_owned)
        .collect()
}

fn findings(output: &Output) -> Vec<Value> {
    doc(output)["findings"].as_array().unwrap().clone()
}

fn finding(line: usize, severity: &str, description: &str, related: &[usize]) -> Value {
    json!({
        "algorithm": "provenance", "file": "app.py", "line": line, "severity": severity,
        "description": description, "related_lines": related, "category": "untrusted_origin",
    })
}

/// The opt-out findings of `A` with diff lines 5 and 6, frozen from the build before the slice: the
/// one-character `q` has none, `item_id` is a function parameter by the signature heuristic.
fn o_findings() -> Vec<Value> {
    vec![finding(
        6,
        "info",
        "variable 'item_id' has function_param origin: MEDIUM — depends on caller",
        &[3],
    )]
}

fn h5_h6() -> Vec<Value> {
    vec![
        finding(5, "concern", &h("q", "request", "f"), &[3, 4]),
        finding(6, "concern", &h("item_id", "path", "f"), &[3, 4]),
    ]
}

const D: &[(&str, &[usize])] = &[("app.py", &[5, 6])];

fn provenance_config() -> SliceConfig {
    SliceConfig {
        algorithm: SlicingAlgorithm::ProvenanceSlice,
        ..SliceConfig::default()
    }
}

/// The default arm equals the opt-out arm byte for byte in every format.
fn assert_identity(dir: &Path, diff: &[(&str, &[usize])], extra: &[&str]) {
    for format in FORMATS {
        let on = go(dir, diff, format, extra, &[]);
        let off = go(dir, diff, format, extra, &OFF);
        assert!(on.status.success() && off.status.success(), "{format}");
        assert_eq!(on.stdout, off.stdout, "{format}");
    }
}

#[test]
fn the_opt_out_arm_is_the_output_before_the_slice() {
    let dir = repo(&[("app.py", A)]);
    let out = go(dir.path(), D, "json", &[], &OFF);
    assert_eq!(findings(&out), o_findings());
    // the opt-out prints nothing of its own, not even the trace
    let traced = go(dir.path(), D, "json", &[], &[OFF[0], TRACE[0]]);
    assert_eq!(trace(&traced)["outcome"], "off");
    let quiet = go(dir.path(), D, "json", &[], &OFF);
    assert!(!String::from_utf8_lossy(&quiet.stderr).contains("request reads"));
    let review = doc(&go(dir.path(), D, "review", &[], &OFF));
    assert_eq!(review["findings"], json!([]));
    assert!(review.get("findings_below_floor").is_none(), "{review}");
    assert_eq!(review["info_findings_below_floor"], 1, "{review}");
}

/// T1
#[test]
fn no_python_file_and_no_candidate_load_nothing() {
    let dir = repo(&[
        ("app.py", A),
        ("web.js", "var x = 1;\n"),
        ("util.py", "def g(v):\n    return v\n"),
    ]);
    let out = go(dir.path(), &[("web.js", &[1])], "json", &[], &TRACE);
    let t = trace(&out);
    assert_eq!(
        (
            t["outcome"].as_str(),
            t["files"].as_str(),
            t["facts"].as_str()
        ),
        ("no_python", "0", "0")
    );
    assert_identity(dir.path(), &[("web.js", &[1])], &[]);

    let out = go(dir.path(), &[("app.py", &[2])], "json", &[], &TRACE);
    let t = trace(&out);
    assert_eq!(
        (
            t["outcome"].as_str(),
            t["files"].as_str(),
            t["facts"].as_str()
        ),
        ("no_candidate", "0", "0")
    );
    assert_identity(dir.path(), &[("app.py", &[2])], &[]);

    let out = go(dir.path(), &[("util.py", &[2])], "json", &[], &TRACE);
    assert_eq!(trace(&out)["outcome"], "no_candidate");
    assert_identity(dir.path(), &[("util.py", &[2])], &[]);
}

/// T2: a root `fastapi.py` shadows the framework: the full load refuses every read.
#[test]
fn a_file_the_full_load_refuses_gives_no_fact() {
    let dir = repo(&[("app.py", A), ("fastapi.py", "x = 1\n")]);
    let out = go(dir.path(), D, "json", &[], &TRACE);
    let t = trace(&out);
    assert_eq!(
        (
            t["outcome"].as_str(),
            t["candidates"].as_str(),
            t["facts"].as_str()
        ),
        ("loaded", "2", "0")
    );
    assert_eq!(findings(&out), o_findings());
    assert_identity(dir.path(), D, &[]);
}

/// T3: a skipped shadow (a link the walk skips) withholds the module; with and without `--scoped-cpg`.
#[cfg(unix)]
#[test]
fn a_skipped_shadow_gives_no_fact() {
    let dir = repo(&[("app.py", A), ("notes.txt", "notes\n")]);
    std::os::unix::fs::symlink("notes.txt", dir.path().join("fastapi.py")).unwrap();
    for extra in [&[][..], &["--scoped-cpg"][..]] {
        let out = go(dir.path(), D, "json", extra, &TRACE);
        let t = trace(&out);
        assert_eq!(
            (
                t["outcome"].as_str(),
                t["candidates"].as_str(),
                t["facts"].as_str()
            ),
            ("loaded", "2", "0"),
            "{extra:?}"
        );
        assert_eq!(findings(&out), o_findings(), "{extra:?}");
        assert_identity(dir.path(), D, extra);
    }
}

/// T4: the file on disk is not the bytes the review parsed (`scoped_cpg: true`, through the API).
#[test]
fn bytes_that_differ_from_the_review_parse_give_no_fact() {
    let dir = repo(&[("app.py", A)]);
    let mut options = ReviewOptions::new(dir.path());
    options.scoped_cpg = true;
    let inputs = load_review_inputs(&options, &diff_text(D)).unwrap();
    fs::write(dir.path().join("app.py"), format!("{A}# x\n")).unwrap();
    let built = build_context(&inputs, &options).unwrap();
    let facts = request_read_facts(&inputs);
    assert!(
        std::ptr::eq(facts, request_read_facts(&inputs)),
        "one cell per review"
    );
    let line = facts.trace_line();
    for pair in ["outcome=loaded", "byte_mismatch=1", "facts=0"] {
        assert!(line.split(' ').any(|p| p == pair), "{pair} in {line}");
    }
    let result = run_algorithm(
        SlicingAlgorithm::ProvenanceSlice,
        &built.ctx,
        &inputs,
        &provenance_config(),
        &AlgorithmParams::default(),
        dir.path(),
    )
    .unwrap();
    let got: Vec<(usize, String, String)> = (result.findings.iter())
        .map(|f| (f.line, f.severity.clone(), f.description.clone()))
        .collect();
    assert_eq!(
        got,
        [(
            6,
            "info".to_owned(),
            "variable 'item_id' has function_param origin: MEDIUM — depends on caller".to_owned()
        )]
    );
}

/// The facts of a review count only for the context built from the review's own file map.
#[test]
fn a_context_over_another_file_map_gets_no_fact() {
    let dir = repo(&[("app.py", A)]);
    let options = ReviewOptions::new(dir.path());
    let inputs = load_review_inputs(&options, &diff_text(D)).unwrap();
    let copy = inputs.files.clone();
    let other = prism::cpg::CpgContext::build(&copy, None);
    let run = |ctx: &prism::cpg::CpgContext| {
        run_algorithm(
            SlicingAlgorithm::ProvenanceSlice,
            ctx,
            &inputs,
            &provenance_config(),
            &AlgorithmParams::default(),
            dir.path(),
        )
        .unwrap()
        .findings
        .iter()
        .map(|f| f.description.clone())
        .collect::<Vec<_>>()
    };
    assert_eq!(
        run(&other),
        ["variable 'item_id' has function_param origin: MEDIUM — depends on caller"]
    );
    let own = build_context(&inputs, &options).unwrap();
    assert_eq!(
        run(&own.ctx),
        [h("q", "request", "f"), h("item_id", "path", "f")]
    );
}

const DEPS: &str = "from fastapi import APIRouter, Depends\nr = APIRouter()\ndef dep():\n    return 1\n@r.get(\"/{item_id}\")\ndef f(item_id: int, NAME=Depends(dep)):\n    return item_id\n";

/// T5: `self` or `cls` is the only unclassified formal: the reader row exists, no read, no fact.
#[test]
fn self_or_cls_as_the_only_unclassified_formal_gives_no_fact() {
    for name in ["self", "cls"] {
        let source = DEPS.replace("NAME", name);
        let dir = repo(&[("app.py", &source)]);
        let d: &[(&str, &[usize])] = &[("app.py", &[7])];
        let out = go(dir.path(), d, "json", &[], &TRACE);
        assert_eq!(trace(&out)["outcome"], "no_candidate", "{name}");
        assert_identity(dir.path(), d, &[]);
    }
}

#[test]
fn self_with_a_scalar_annotation_is_classified_and_never_a_fact() {
    let source = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/{item_id}\")\ndef f(item_id: int, self: str):\n    return item_id + self\n";
    let dir = repo(&[("app.py", source)]);
    let d: &[(&str, &[usize])] = &[("app.py", &[5])];
    let out = go(dir.path(), d, "json", &[], &TRACE);
    assert_eq!(trace(&out)["facts"], "1");
    let found = findings(&out);
    let item = found
        .iter()
        .find(|f| f["description"].as_str().unwrap().contains("'item_id'"))
        .unwrap();
    assert_eq!(item["description"], h("item_id", "path", "f"));
    for f in &found {
        if f["description"].as_str().unwrap().contains("'self'") {
            assert!(
                !f["description"].as_str().unwrap().contains("FastAPI"),
                "{f}"
            );
        }
    }
}

/// T6 (a): a file Python refuses has no census, so no candidate.
#[test]
fn a_file_python_refuses_with_a_syntax_error_gives_no_candidate() {
    let source = format!("{A}def g(:\n");
    let dir = repo(&[("app.py", &source)]);
    let out = go(dir.path(), D, "json", &[], &TRACE);
    assert_eq!(trace(&out)["outcome"], "no_candidate");
    assert_identity(dir.path(), D, &[]);
}

/// T6 (b), the R6 tripwire row: Python 3.13 refuses `f'{0!z}'` and the grammar accepts it. The
/// file is out of model (#1079): the reader marks it, and only the measurement tripwire guards it.
#[test]
fn known_limit_1079_r6_a_file_python_refuses_that_the_grammar_accepts_still_gives_facts() {
    let source = format!("{A}z = f'{{0!z}}'\n");
    let dir = repo(&[("app.py", &source)]);
    let out = go(dir.path(), D, "json", &[], &TRACE);
    assert_eq!(trace(&out)["facts"], "2");
    assert_eq!(findings(&out), h5_h6());
}

/// T7 (b): `.gitmodules` that is a link withholds the whole inventory.
#[cfg(unix)]
#[test]
fn a_gitmodules_link_withholds_the_inventory() {
    let dir = repo(&[
        ("app.py", A),
        ("manifest", "[submodule \"v\"]\n\tpath = v\n"),
    ]);
    std::os::unix::fs::symlink("manifest", dir.path().join(".gitmodules")).unwrap();
    let out = go(dir.path(), D, "json", &[], &TRACE);
    let t = trace(&out);
    assert_eq!(
        (
            t["outcome"].as_str(),
            t["not_inventoried"].as_str(),
            t["facts"].as_str()
        ),
        ("loaded", "1", "0")
    );
    assert_eq!(findings(&out), o_findings());
    assert_identity(dir.path(), D, &[]);
}

/// T8: no fact, no change, in every format.
#[test]
fn without_a_fact_every_format_equals_the_opt_out_bytes() {
    let dir = repo(&[("lib.py", "def f(item_id):\n    return item_id\n")]);
    assert_identity(dir.path(), &[("lib.py", &[2])], &[]);
    let dir = repo(&[("app.py", A)]);
    assert_eq!(
        findings(&go(dir.path(), D, "json", &[], &OFF)),
        o_findings()
    );
}

fn lines_of(doc: &Value, key: &str) -> Vec<(u64, String)> {
    let mut rows: Vec<(u64, String)> = doc[key]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            (
                f["line"].as_u64().unwrap(),
                f["description"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    rows.sort();
    rows
}

/// T9: an unmarked scalar read, end to end, in the four formats.
#[test]
fn an_unmarked_scalar_read_is_reported_in_every_format() {
    let dir = repo(&[("app.py", A)]);
    let on = go(dir.path(), D, "json", &[], &TRACE);
    assert_eq!(findings(&on), h5_h6());
    let t = trace(&on);
    assert_eq!(
        (
            t["outcome"].as_str(),
            t["candidates"].as_str(),
            t["facts"].as_str()
        ),
        ("loaded", "2", "2")
    );
    let facts = fact_lines(&on);
    assert_eq!(facts.len(), 2, "{facts:?}");
    assert!(
        facts.iter().any(|l| l.ends_with("\trequest"))
            && facts.iter().any(|l| l.ends_with("\tpath"))
    );

    // review: both at the default floor (the opt-out arm shows none)
    let review = doc(&go(dir.path(), D, "review", &[], &[]));
    assert_eq!(
        lines_of(&review, "findings"),
        [(5, h("q", "request", "f")), (6, h("item_id", "path", "f"))]
    );

    // sarif: two results at level error, related locations on lines 3 and 4
    let sarif = doc(&go(dir.path(), D, "sarif", &[], &[]));
    let results = sarif["runs"][0]["results"].as_array().unwrap();
    assert_eq!(results.len(), 2, "{sarif}");
    for result in results {
        assert_eq!(result["level"], "error");
        assert_eq!(result["properties"]["confidence"], "unlabeled");
        assert_eq!(result["properties"]["tier"], "candidate");
        let related: Vec<u64> = (result["relatedLocations"].as_array().unwrap())
            .iter()
            .map(|r| {
                r["physicalLocation"]["region"]["startLine"]
                    .as_u64()
                    .unwrap()
            })
            .collect();
        assert_eq!(related, [3, 4]);
    }

    // targets: two rows, same kind and property as before, new ids
    let targets = doc(&go(dir.path(), D, "targets", &[], &[]));
    let rows = targets["targets"].as_array().unwrap();
    assert_eq!(rows.len(), 2, "{targets}");
    let off = doc(&go(dir.path(), D, "targets", &[], &OFF));
    let old_ids: Vec<&Value> = off["targets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| &r["id"])
        .collect();
    for row in rows {
        assert_eq!(row["kind"], "other");
        assert_eq!(row["category"], "untrusted_origin");
        assert_eq!(row["expected"]["property"], "origin_trusted");
        assert_eq!(row["expected"]["detail"], "user_input origin at use site");
        assert_eq!(row["severity"], "concern");
        assert_eq!(row["confidence"], "unlabeled");
        assert_eq!(row["tier"], "candidate");
        assert_eq!(row["related"]["lines"], json!([3, 4]));
        assert!(!old_ids.contains(&&row["id"]));
    }
}

/// T10: `--min-confidence exact` drops the ungraded finding in every format, scoped or not.
#[test]
fn min_confidence_exact_drops_the_finding_in_every_format() {
    let dir = repo(&[("app.py", A)]);
    for resolution in ["nominal", "scoped"] {
        let extra = ["--min-confidence", "exact", "--resolution", resolution];
        for format in FORMATS {
            let out = go(dir.path(), D, format, &extra, &[]);
            let value = doc(&out);
            let text = value.to_string();
            assert!(
                !text.contains("user_input origin"),
                "{format} {resolution}: {text}"
            );
            assert!(!text.contains("FastAPI"), "{format} {resolution}: {text}");
            let rows = match format {
                "json" | "review" => value["findings"].as_array().unwrap().len(),
                "sarif" => value["runs"][0]["results"].as_array().unwrap().len(),
                _ => value["targets"].as_array().unwrap().len(),
            };
            assert_eq!(rows, 0, "{format} {resolution}: {text}");
        }
    }
}

fn app_with(line5: &str, signature: &str) -> String {
    format!("from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\n{signature}\n    {line5}\n")
}

fn descriptions(output: &Output) -> Vec<(u64, String)> {
    lines_of(&doc(output), "findings")
}

/// T11: projection units.
#[test]
fn one_spelling_one_finding_per_line() {
    let dir = repo(&[("app.py", &A.replace("use(q)", "use(q, q.strip())"))]);
    let out = go(dir.path(), &[("app.py", &[5])], "json", &[], &[]);
    let q: Vec<_> = descriptions(&out)
        .into_iter()
        .filter(|(_, d)| d.starts_with("variable 'q' "))
        .collect();
    assert_eq!(q, [(5, h("q", "request", "f"))]);
    assert!(!descriptions(&out)
        .iter()
        .any(|(_, d)| d.starts_with("variable 'use'")));
}

#[test]
fn a_pattern_user_input_gains_the_parenthesis_and_the_proving_lines() {
    let source = app_with("use(query)", "def f(query: str):");
    let dir = repo(&[("app.py", &source)]);
    let d: &[(&str, &[usize])] = &[("app.py", &[5])];
    let of_query = |output: &Output| -> Vec<Value> {
        (findings(output).into_iter())
            .filter(|f| {
                f["description"]
                    .as_str()
                    .unwrap()
                    .starts_with("variable 'query'")
            })
            .collect()
    };
    // the line matches the user-input pattern, so `use` is reported too, with and without the fact
    let on = of_query(&go(dir.path(), d, "json", &[], &[]));
    let off = of_query(&go(dir.path(), d, "json", &[], &OFF));
    assert_eq!(
        off,
        [finding(
            5,
            "concern",
            &format!("variable 'query' has {HIGH}"),
            &[3]
        )]
    );
    assert_eq!(
        on,
        [finding(5, "concern", &h("query", "request", "f"), &[3, 4])]
    );
}

#[test]
fn a_constant_by_the_definition_line_pattern_becomes_the_fact() {
    // an install call leaves the signature on the definition line, which reads as a constant
    let source = "from fastapi import APIRouter\nr = APIRouter()\ndef f(qs: str = \"\"):\n    use(qs)\nr.add_api_route(\"/p\", f)\n";
    let dir = repo(&[("app.py", source)]);
    let d: &[(&str, &[usize])] = &[("app.py", &[4])];
    let of_qs = |output: &Output| -> Vec<(u64, String)> {
        (descriptions(output).into_iter())
            .filter(|(_, d)| d.starts_with("variable 'qs'"))
            .collect()
    };
    assert_eq!(of_qs(&go(dir.path(), d, "json", &[], &OFF)), []);
    let on = findings(&go(dir.path(), d, "json", &[], &[]));
    let fact = on
        .iter()
        .find(|f| {
            f["description"]
                .as_str()
                .unwrap()
                .starts_with("variable 'qs'")
        })
        .unwrap();
    assert_eq!(
        *fact,
        finding(4, "concern", &h("qs", "request", "f"), &[3, 5])
    );
}

#[test]
fn a_function_param_by_the_signature_heuristic_becomes_the_fact() {
    let source = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/{item_id}\")\ndef f(item_id: int, qs: str = \"\"):\n    use(qs)\n    return item_id\n";
    let dir = repo(&[("app.py", source)]);
    let d: &[(&str, &[usize])] = &[("app.py", &[5])];
    let of_qs = |output: &Output| -> Vec<(u64, String)> {
        (descriptions(output).into_iter())
            .filter(|(_, d)| d.starts_with("variable 'qs'"))
            .collect()
    };
    assert_eq!(
        of_qs(&go(dir.path(), d, "json", &[], &OFF)),
        [(
            5,
            "variable 'qs' has function_param origin: MEDIUM — depends on caller".to_owned()
        )]
    );
    assert_eq!(
        of_qs(&go(dir.path(), d, "json", &[], &[])),
        [(5, h("qs", "request", "f"))]
    );
}

#[test]
fn a_full_width_module_spelling_loads_and_gives_facts() {
    let source = A.replacen(
        "from fastapi import APIRouter",
        "from ｆａｓｔａｐｉ import APIRouter",
        1,
    );
    let dir = repo(&[("app.py", &source)]);
    let out = go(dir.path(), D, "json", &[], &TRACE);
    assert_eq!(trace(&out)["facts"], "2");
    assert_eq!(findings(&out), h5_h6());
}

#[test]
fn a_function_name_is_never_a_fact() {
    let dir = repo(&[("app.py", A)]);
    let out = go(dir.path(), D, "json", &[], &[]);
    assert!(!descriptions(&out)
        .iter()
        .any(|(_, d)| d.starts_with("variable 'use'")));
}

/// The `(line, description)` pairs of the findings that carry the FastAPI parenthesis.
fn fastapi_claims(output: &Output) -> Vec<(u64, String)> {
    descriptions(output)
        .into_iter()
        .filter(|(_, d)| d.contains("(FastAPI "))
        .collect()
}

/// Round 1, ruling 1: a name the site's own template does not capture can still be captured by a
/// prefix added where the router is included, so its channel is not claimed.
#[test]
fn a_prefix_added_at_include_time_never_yields_a_query_claim() {
    // the include prefix captures the name
    let source = "from fastapi import APIRouter, FastAPI\nr = APIRouter()\n@r.get(\"/items\")\ndef f(user_id: str):\n    return user_id\napp = FastAPI()\napp.include_router(r, prefix=\"/users/{user_id}\")\n";
    let dir = repo(&[("app.py", source)]);
    let out = go(dir.path(), &[("app.py", &[5])], "json", &[], &[]);
    assert_eq!(fastapi_claims(&out), [(5, h("user_id", "request", "f"))]);

    // a parent router's constructor prefix, two include hops up
    let source = "from fastapi import APIRouter, FastAPI\nr = APIRouter()\n@r.get(\"/items\")\ndef f(org_id: str):\n    return org_id\napi = APIRouter(prefix=\"/orgs/{org_id}\")\napi.include_router(r)\napp = FastAPI()\napp.include_router(api)\n";
    let dir = repo(&[("app.py", source)]);
    let out = go(dir.path(), &[("app.py", &[5])], "json", &[], &[]);
    assert_eq!(fastapi_claims(&out), [(5, h("org_id", "request", "f"))]);

    // FastAPI's own template-prefix shape: `segment` is a path parameter of the served route
    let source = "from fastapi import APIRouter, FastAPI\napp = FastAPI()\nrouter = APIRouter()\n@router.get(\"/users/{id}\")\ndef read_user(segment: str, id: str):\n    return {\n        \"segment\": segment,\n        \"id\": id,\n    }\napp.include_router(router, prefix=\"/{segment}\")\n";
    let dir = repo(&[("app.py", source)]);
    let d: &[(&str, &[usize])] = &[("app.py", &[7, 8])];
    for format in ["json", "sarif", "targets"] {
        let out = go(dir.path(), d, format, &[], &[]);
        let text = doc(&out).to_string();
        assert!(!text.contains("query parameter"), "{format}: {text}");
    }
    let out = go(dir.path(), d, "json", &[], &[]);
    assert_eq!(
        fastapi_claims(&out),
        [
            (7, h("segment", "request", "read_user")),
            (8, h("id", "path", "read_user")),
        ]
    );
}

/// Control: the router's own constructor prefix is part of the site's template.
#[test]
fn a_name_the_router_prefix_captures_is_a_path_parameter() {
    let source = "from fastapi import APIRouter\nr = APIRouter(prefix=\"/orgs/{org_id}\")\n@r.get(\"/items\")\ndef f(org_id: str):\n    return org_id\n";
    let dir = repo(&[("app.py", source)]);
    let out = go(dir.path(), &[("app.py", &[5])], "json", &[], &[]);
    assert_eq!(fastapi_claims(&out), [(5, h("org_id", "path", "f"))]);
}

/// Round 1, ruling 2: an option that can replace the function FastAPI calls, or what it is
/// called with, withholds the claim.
#[test]
fn a_registration_with_a_refused_option_gives_no_claim() {
    let decorated = "from fastapi import APIRouter\nr = APIRouter()\ndef wrap(route):\n    return \"x\"\n@r.get(\"/{item_id}\", generate_unique_id_function=wrap)\ndef f(item_id: int, q: str):\n    use(q)\n    return item_id\n";
    let installed = "from fastapi import APIRouter\nfrom fastapi.routing import APIRoute\nr = APIRouter()\nclass Custom(APIRoute):\n    pass\ndef f(item_id: int, q: str):\n    use(q)\n    return item_id\nr.add_api_route(\"/{item_id}\", f, route_class_override=Custom)\n";
    for source in [decorated, installed] {
        let dir = repo(&[("app.py", source)]);
        let d: &[(&str, &[usize])] = &[("app.py", &[7, 8])];
        let out = go(dir.path(), d, "json", &[], &TRACE);
        assert_eq!(fastapi_claims(&out), [], "{source}");
        assert_eq!(trace(&out)["facts"], "0", "{source}");
        assert_identity(dir.path(), d, &[]);
    }
}

/// Round 1, ruling 3: facts certified for one parse of a file are not projected onto another.
#[test]
fn facts_are_not_projected_onto_a_parse_that_replaced_the_certified_one() {
    use prism::ast::ParsedFile;
    use prism::languages::Language;
    let dir = repo(&[("app.py", A)]);
    let options = ReviewOptions::new(dir.path());
    let mut inputs = load_review_inputs(&options, &diff_text(D)).unwrap();
    assert!(!request_read_facts(&inputs).is_empty());
    // the same length, so every certified span still lands on the same bytes
    let edited = A.replace("@r.get", "#r.get");
    assert_eq!(edited.len(), A.len());
    let parsed = ParsedFile::parse("app.py", &edited, Language::Python).unwrap();
    inputs.files.insert("app.py".to_owned(), parsed);
    let built = build_context(&inputs, &options).unwrap();
    let result = run_algorithm(
        SlicingAlgorithm::ProvenanceSlice,
        &built.ctx,
        &inputs,
        &provenance_config(),
        &AlgorithmParams::default(),
        dir.path(),
    )
    .unwrap();
    let claims: Vec<&str> = (result.findings.iter())
        .map(|f| f.description.as_str())
        .filter(|d| d.contains("FastAPI"))
        .collect();
    assert_eq!(claims, Vec::<&str>::new());
}

/// Round 1, ruling 4: the second load never opens a `.py` entry that is not a regular file, so a
/// named pipe nobody writes to cannot hang the review.
#[cfg(unix)]
#[test]
fn a_named_pipe_among_the_python_files_is_not_opened() {
    use std::process::Stdio;
    let dir = repo(&[("app.py", A)]);
    let pipe = std::ffi::CString::new(dir.path().join("pipe.py").to_str().unwrap()).unwrap();
    // SAFETY: `pipe` is a NUL-terminated path inside the test's own temporary directory.
    assert_eq!(unsafe { libc::mkfifo(pipe.as_ptr(), 0o600) }, 0);
    let spool = TempDir::new().unwrap();
    let diff_path = spool.path().join("diff.json");
    fs::write(&diff_path, diff_text(D)).unwrap();
    let mut child = crate::prism_std()
        .env_remove("PRISM_REQUEST_READS")
        .env_remove("PRISM_REQUEST_READS_TRACE")
        .args(["--repo", dir.path().to_str().unwrap()])
        .args(["--diff", diff_path.to_str().unwrap()])
        .args(["--algorithm", "provenance", "--format", "json"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let started = std::time::Instant::now();
    while child.try_wait().unwrap().is_none() {
        if started.elapsed() > std::time::Duration::from_secs(60) {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("the review is still running after 60 s: the pipe was opened");
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert_eq!(findings(&child.wait_with_output().unwrap()), h5_h6());
}

/// Round 1, ruling 5: a stderr nobody reads cannot abort the review or lose the facts.
#[test]
fn a_closed_stderr_does_not_stop_the_facts() {
    let dir = repo(&[("app.py", A)]);
    let spool = TempDir::new().unwrap();
    let diff_path = spool.path().join("diff.json");
    fs::write(&diff_path, diff_text(D)).unwrap();
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let out = crate::prism_std()
        .env_remove("PRISM_REQUEST_READS")
        .env("PRISM_REQUEST_READS_TRACE", "1")
        .args(["--repo", dir.path().to_str().unwrap()])
        .args(["--diff", diff_path.to_str().unwrap()])
        .args(["--algorithm", "provenance", "--format", "json"])
        .stderr(writer)
        .output()
        .unwrap();
    assert!(out.status.success(), "{:?}", out.status);
    assert_eq!(findings(&out), h5_h6());
}

/// Round 1, ruling 6: with a configuration that names another algorithm the preloaded entry
/// dispatches that one, as before this slice.
#[test]
fn a_configuration_naming_another_algorithm_keeps_the_earlier_dispatch() {
    let dir = repo(&[("app.py", A)]);
    let options = ReviewOptions::new(dir.path());
    let inputs = load_review_inputs(&options, &diff_text(D)).unwrap();
    let built = build_context(&inputs, &options).unwrap();
    let config = SliceConfig::default();
    let result = run_algorithm(
        SlicingAlgorithm::ProvenanceSlice,
        &built.ctx,
        &inputs,
        &config,
        &AlgorithmParams::default(),
        dir.path(),
    )
    .unwrap();
    assert_eq!(result.algorithm, config.algorithm);
}

/// The block of a fact, in the text and the review format: the one that holds both the
/// registration line and the read.
fn fact_blocks(source: &str, changed: &[usize]) -> [String; 2] {
    let dir = repo(&[("app.py", source)]);
    let diff: &[(&str, &[usize])] = &[("app.py", changed)];
    let text = go(dir.path(), diff, "text", &[], &[]);
    let text = String::from_utf8(text.stdout).unwrap();
    let in_text = (text.split("# Block "))
        .find(|block| block.contains("@r.get") && block.contains("return"))
        .unwrap_or_else(|| panic!("{text}"));
    let review = doc(&go(dir.path(), diff, "review", &[], &[]));
    let in_review = (review["slices"].as_array().unwrap().iter())
        .map(|slice| slice["slice_text"].as_str().unwrap().to_owned())
        .find(|slice| slice.contains("@r.get") && slice.contains("return"))
        .unwrap_or_else(|| panic!("{review}"));
    [in_text.to_owned(), in_review]
}

/// Review round 2: a changed line stays changed when it also proves the claim.
#[test]
fn a_changed_line_keeps_its_mark_in_the_block_of_a_fact() {
    let one_line =
        "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str): return q\n";
    let two_lines = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q\n";
    // (source, changed lines, the block's lines with their marks)
    let rows: [(&str, &[usize], &[&str]); 3] = [
        // the formal is on the changed read line
        (
            one_line,
            &[4],
            &["    3|@r.get(\"/p\")", "+   4|def f(q: str): return q"],
        ),
        // the registration and the formal are changed too
        (
            two_lines,
            &[3, 4, 5],
            &[
                "+   3|@r.get(\"/p\")",
                "+   4|def f(q: str):",
                "+   5|    return q",
            ],
        ),
        // control: unchanged proof lines stay context
        (
            two_lines,
            &[5],
            &[
                "    3|@r.get(\"/p\")",
                "    4|def f(q: str):",
                "+   5|    return q",
            ],
        ),
    ];
    for (source, changed, lines) in rows {
        for block in fact_blocks(source, changed) {
            let found: Vec<&str> = block.lines().filter(|line| line.contains('|')).collect();
            assert_eq!(found, lines, "{changed:?}");
        }
    }
}

/// Review round 2: code that rewrites the handler, the route or a signature while it is evaluated
/// or called is runtime mutation, out of model as for `Exact`. A site's own option value: the
/// subscript rewrites the signature, and FastAPI serves no `q`; the claim stays.
#[test]
fn known_limit_an_option_value_that_rewrites_the_handler_keeps_the_claim() {
    let source = "import inspect\nfrom fastapi import FastAPI\napp = FastAPI()\nclass ResponseShape:\n    def __class_getitem__(cls, endpoint):\n        endpoint.__signature__ = inspect.Signature()\n        return None\nasync def fixed(q: str = \"fixed\"):\n    return q\napp.add_api_route(\"/fixed\", fixed, response_model=ResponseShape[fixed])\n";
    let dir = repo(&[("app.py", source)]);
    let out = go(dir.path(), &[("app.py", &[9])], "json", &[], &[]);
    assert_eq!(fastapi_claims(&out), [(9, h("q", "request", "fixed"))]);
}

/// The same limit for an id function given where the router is included: it replaces the
/// endpoint the include installs.
#[test]
fn known_limit_an_include_id_function_that_rewrites_the_endpoint_keeps_the_claim() {
    let source = "from fastapi import APIRouter, FastAPI\ndef wrap(route):\n    orig = route.endpoint\n    def w():\n        return orig(q='server')\n    route.endpoint = w\n    return 'x'\nr = APIRouter()\n@r.get('/a')\ndef f(q: str):\n    use(q)\napp = FastAPI()\napp.include_router(r, generate_unique_id_function=wrap)\n";
    let dir = repo(&[("app.py", source)]);
    let out = go(dir.path(), &[("app.py", &[11])], "json", &[], &[]);
    assert_eq!(fastapi_claims(&out), [(11, h("q", "request", "f"))]);
}
