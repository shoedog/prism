//! Integration and split-API fail-closed tests for F3 (`ReviewOptions::skip_cpg`
//! AST-only review fast path skipping CPG construction, cache I/O, and repo walks).

use super::schema_support::{check_against_schema, contract_schema};
use assert_cmd::Command;
use prism::slice::{SliceConfig, SlicingAlgorithm};
use prism_review::api::{
    build_context, load_review_inputs, review, run_algorithm, run_algorithm_authorized, run_review,
    run_review_authorized, AlgorithmParams, ReviewAuthority, ReviewOptions,
};
use prism_review::output::try_to_callers_output;
use serde_json::Value;
use std::fs;
use std::path::Path;
use tempfile::TempDir;

fn prism_cmd() -> Command {
    crate::prism_bin().unwrap()
}

fn dir_is_empty(dir: &Path) -> bool {
    fs::read_dir(dir).unwrap().next().is_none()
}

#[test]
fn ast_only_algorithms_skip_cpg_build_and_split_api_guards_fail_closed() {
    let cache = TempDir::new().unwrap();

    // 1. Single AST-only algorithm (`thin`) skips CPG build and leaves cache_dir empty.
    let thin_out = prism_cmd()
        .args([
            "--repo",
            "tests/fixtures/nav_compat",
            "--diff",
            "tests/fixtures/nav_compat/d.json",
            "--algorithm",
            "thin",
            "--cache-dir",
            cache.path().to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(thin_out.status.success());
    assert!(
        dir_is_empty(cache.path()),
        "AST-only `thin` run must not build or persist a CPG cache"
    );

    // 2. Multi-algorithm AST-only suite (`absence,contract,symmetry`) skips CPG build.
    let multi_ast = prism_cmd()
        .args([
            "--repo",
            "tests/fixtures/targets",
            "--diff",
            "tests/fixtures/targets/diff.json",
            "--algorithm",
            "absence,contract,symmetry",
            "--format",
            "json",
            "--cache-dir",
            cache.path().to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(multi_ast.status.success());
    let multi_doc: Value = serde_json::from_slice(&multi_ast.stdout).unwrap();
    assert!(!multi_doc["all_findings"].as_array().unwrap().is_empty());
    assert!(
        dir_is_empty(cache.path()),
        "AST-only multi-algorithm run must not build or persist a CPG cache"
    );

    // 3. `prism targets` with AST-only algorithms (`absence,contract,symmetry`) skips CPG build.
    let targets_ast = prism_cmd()
        .args([
            "targets",
            "--repo",
            "tests/fixtures/targets",
            "--diff",
            "tests/fixtures/targets/diff.json",
            "--algorithm",
            "absence,contract,symmetry",
            "--cache-dir",
            cache.path().to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(targets_ast.status.success());
    let targets_doc: Value = serde_json::from_slice(&targets_ast.stdout).unwrap();
    check_against_schema(&targets_doc, &contract_schema("targets.schema.json"));
    assert!(!targets_doc["targets"].as_array().unwrap().is_empty());
    assert!(
        dir_is_empty(cache.path()),
        "AST-only `prism targets` run must not build or persist a CPG cache"
    );

    // 4. Control: `--format callers` DOES require the CPG even if `--algorithm thin` is set.
    let callers_out = prism_cmd()
        .args([
            "--repo",
            "tests/fixtures/nav_compat",
            "--diff",
            "tests/fixtures/nav_compat/d.json",
            "--algorithm",
            "thin",
            "--format",
            "callers",
            "--cache-dir",
            cache.path().to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(callers_out.status.success());
    assert!(
        !dir_is_empty(cache.path()),
        "`--format callers` must still build the CPG and populate --cache-dir"
    );

    // 5. Library API: `ReviewOptions::skip_cpg = true` works for AST-only and rejects CPG
    //    algorithms across `review()`, `run_algorithm`, `run_algorithm_authorized`, `run_review`,
    //    `run_review_authorized`, and `try_to_callers_output` (even when `inputs` had `skip_cpg = false`
    //    and only `build_context` had `skip_cpg = true`).
    let tmp = TempDir::new().unwrap();
    fs::write(
        tmp.path().join("a.py"),
        "def callee():\n    f = open('x')\n    return f\n\ndef caller():\n    return callee()\n",
    )
    .unwrap();
    let diff_json = r#"{"files":[{"file_path":"a.py","modify_type":"Modified","diff_lines":[2]}]}"#;
    let mut skip_opts = ReviewOptions::new(tmp.path());
    skip_opts.skip_cpg = true;

    let ok_outcome = review(
        &skip_opts,
        diff_json,
        &[SlicingAlgorithm::AbsenceSlice],
        &SliceConfig::default(),
        &AlgorithmParams::default(),
    )
    .unwrap();
    assert!(!ok_outcome.run.findings.is_empty());

    let err_outcome = review(
        &skip_opts,
        diff_json,
        &[SlicingAlgorithm::LeftFlow],
        &SliceConfig::default(),
        &AlgorithmParams::default(),
    );
    assert!(err_outcome
        .err()
        .unwrap()
        .to_string()
        .contains("skip_cpg cannot be used with CPG-dependent algorithm"));

    let full_opts = ReviewOptions::new(tmp.path());
    let full_inputs = load_review_inputs(&full_opts, diff_json).unwrap();
    let full_built = build_context(&full_inputs, &full_opts).unwrap();
    let populated_callers = try_to_callers_output(&full_built.ctx, &full_inputs.diff, 2).unwrap();
    assert_eq!(populated_callers.callers[0].callers.len(), 1);

    let skipped_built = build_context(&full_inputs, &skip_opts).unwrap();
    assert!(skipped_built.ctx.is_cpg_skipped());
    assert!(try_to_callers_output(&skipped_built.ctx, &full_inputs.diff, 2).is_err());

    assert!(run_algorithm(
        SlicingAlgorithm::LeftFlow,
        &skipped_built.ctx,
        &full_inputs,
        &SliceConfig::default(),
        &AlgorithmParams::default(),
        tmp.path(),
    )
    .is_err());
    assert!(run_algorithm_authorized(
        SlicingAlgorithm::Taint,
        &skipped_built.ctx,
        ReviewAuthority::capture(&full_inputs),
        &SliceConfig::default().with_algorithm(SlicingAlgorithm::Taint),
        &AlgorithmParams::default(),
        tmp.path(),
    )
    .is_err());
    assert!(run_algorithm(
        SlicingAlgorithm::AbsenceSlice,
        &skipped_built.ctx,
        &full_inputs,
        &SliceConfig::default(),
        &AlgorithmParams::default(),
        tmp.path(),
    )
    .is_err());
    assert!(run_algorithm(
        SlicingAlgorithm::AbsenceSlice,
        &skipped_built.ctx,
        &full_inputs,
        &SliceConfig::default().with_algorithm(SlicingAlgorithm::AbsenceSlice),
        &AlgorithmParams::default(),
        tmp.path(),
    )
    .is_ok());

    let mixed_run = run_review(
        &skipped_built.ctx,
        &full_inputs,
        &[SlicingAlgorithm::AbsenceSlice, SlicingAlgorithm::EchoSlice],
        &SliceConfig::default(),
        &AlgorithmParams::default(),
        tmp.path(),
    );
    assert_eq!(mixed_run.errors.len(), 1);
    assert_eq!(mixed_run.errors[0].algorithm, "EchoSlice");
    assert!(!mixed_run.findings.is_empty());

    let mixed_auth = run_review_authorized(
        &skipped_built.ctx,
        ReviewAuthority::capture(&full_inputs),
        &[SlicingAlgorithm::AbsenceSlice, SlicingAlgorithm::Taint],
        &SliceConfig::default(),
        &AlgorithmParams::default(),
        tmp.path(),
    );
    assert_eq!(mixed_auth.errors.len(), 1);
    assert_eq!(mixed_auth.errors[0].algorithm, "Taint");
    assert!(!mixed_auth.findings.is_empty());
}
