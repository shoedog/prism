//! #891 (D2): every cross-file bare-name hit (R5 `free_single`) from a JS-family caller is
//! NameOnly with the same kind and target (owner decision 2026-10-13: demote, do not drop):
//! a name match is no binding proof between JS files, whatever their shapes. Rows `891/a..g`
//! are the issue-pass fixtures; same-file, import-proven and non-JS resolutions are controls.
use super::js_wrapped_export_test::graph;
use prism::call_graph::CallGraph;

/// Every call site of `file`, as `L<line> <callee>: <outcome>`.
pub(super) fn sites(cg: &CallGraph, file: &str) -> Vec<String> {
    let mut out = Vec::new();
    for site in cg.calls.values().flatten() {
        if site.caller.file != file {
            continue;
        }
        let outcome = cg.resolve_call_site_full(site);
        let shown = match outcome.drop {
            Some(reason) => format!("drop {reason:?}"),
            None => outcome
                .resolved
                .iter()
                .map(|r| {
                    let t = r.target;
                    format!(
                        "{:?} {} {}:{}@{}-{}",
                        r.confidence,
                        r.kind.as_str(),
                        t.file,
                        t.name,
                        t.start_line,
                        t.end_line
                    )
                })
                .collect::<Vec<_>>()
                .join(", "),
        };
        out.push(format!("L{} {}: {shown}", site.line, site.callee_name));
    }
    out.sort();
    out.dedup();
    out
}

pub(super) fn check(files: &[(&str, &str)], caller: &str, want: &[&str]) {
    assert_eq!(sites(&graph(files), caller), want, "caller {caller}");
}

#[test]
fn row_891_a_host_global_names_in_an_es_module_are_name_only() {
    let a = "export function parseInt(vals) {\n  inspect(vals);\n}\nexport const escape = (s) \
        =>\n  inspect(s);\n";
    let b = "export function main(v) {\n  parseInt(v);\n  escape(v);\n}\n";
    check(
        &[("a.js", a), ("b.js", b)],
        "b.js",
        &[
            "L2 parseInt: NameOnly free_single a.js:parseInt@1-3",
            "L3 escape: NameOnly free_single a.js:escape@4-5",
        ],
    );
}

#[test]
fn row_891_b_bare_set_timeout_is_name_only_and_the_renamed_import_stays_exact() {
    let a = "export function setTimeout(cb, ms) { const input = read(); cb(input); }\n";
    let b = "import { setTimeout as localTimer } from \"./a.js\";\nexport function main(other) \
        {\n  localTimer(other, 0);\n  setTimeout(other, 0);\n}\n";
    check(
        &[("a.js", a), ("b.js", b)],
        "b.js",
        &[
            // Control: the import-proven route is untouched.
            "L3 localTimer: Exact import_member a.js:setTimeout@1-1",
            "L4 setTimeout: NameOnly free_single a.js:setTimeout@1-1",
        ],
    );
}

#[test]
fn row_891_c_unexported_and_unimported_helpers_are_name_only() {
    let app =
        "export function f() { return helper(); }\nexport function g() { return shared(); }\n";
    let other = "function helper() { return 1; }\nexport function shared() { return 2; }\n";
    check(
        &[("app.js", app), ("other.js", other)],
        "app.js",
        &[
            "L1 helper: NameOnly free_single other.js:helper@1-1",
            "L2 shared: NameOnly free_single other.js:shared@2-2",
        ],
    );
}

#[test]
fn row_891_d_two_classic_scripts_are_name_only() {
    // Two classic scripts may share a global, but the hit is still a name match only.
    let app = "function f() { return helper(); }\n";
    let other = "function helper() { return 1; }\n";
    check(
        &[("app.js", app), ("other.js", other)],
        "app.js",
        &["L1 helper: NameOnly free_single other.js:helper@1-1"],
    );
}

#[test]
fn row_891_e_control_import_member_stays_exact() {
    let a = "export function parseInt(vals) { inspect(vals); }\n";
    let b = "import { parseInt } from \"./a.js\";\nexport function main(v) { parseInt(v); }\n";
    check(
        &[("a.js", a), ("b.js", b)],
        "b.js",
        &["L2 parseInt: Exact import_member a.js:parseInt@1-1"],
    );
}

#[test]
fn row_891_f_control_a_method_of_the_name_is_no_free_function() {
    let a = "export class Timer { setTimeout(cb, ms) { cb(); } fetch(u) { return u; } }\n";
    let b = "export function main(o) { setTimeout(o, 0); fetch(o); }\n";
    check(
        &[("a.ts", a), ("b.ts", b)],
        "b.ts",
        &[
            "L1 fetch: drop UnknownName",
            "L1 setTimeout: drop UnknownName",
        ],
    );
}

#[test]
fn row_891_g_commonjs_caller_and_producer_are_name_only() {
    let a = "function isNaN(v) { return v !== v; }\nmodule.exports = { isNaN };\n";
    let b = "module.exports = function main(v) { return isNaN(v); };\n";
    check(
        &[("a.js", a), ("b.js", b)],
        "b.js",
        &["L1 isNaN: NameOnly free_single a.js:isNaN@1-1"],
    );
}

#[test]
fn every_js_family_pair_is_name_only_whatever_the_file_shapes() {
    let helper = "function helper() { return 1; }\n";
    let caller = "function f() { return helper(); }\n";
    let demoted = ["L1 helper: NameOnly free_single other.js:helper@1-1"];
    check(
        &[("app.ts", caller), ("other.ts", helper)],
        "app.ts",
        &["L1 helper: NameOnly free_single other.ts:helper@1-1"],
    );
    check(
        &[
            ("app.js", caller),
            ("other.js", "function* helper() { yield 1; }\n"),
        ],
        "app.js",
        &demoted,
    );
    for other in [
        "function helper() { return 1; }\nconst fs = require('fs');\n",
        "function helper() { return 1; }\nmodule.exports = {};\n",
        "function helper() { return 1; }\nimport './side.js';\n",
        "var helper = function () { return 1; };\n",
        "const helper = () => 1;\n",
    ] {
        check(
            &[("app.js", caller), ("other.js", other)],
            "app.js",
            &demoted,
        );
    }
    check(
        &[("app.mjs", caller), ("other.js", helper)],
        "app.mjs",
        &demoted,
    );
}

#[test]
fn negative_a_bound_name_is_never_exact_and_an_es_module_binding_stays_unresolved() {
    let lib = "export function helper() { return 1; }\n";
    // An ES-module caller whose name is a local binding keeps today's drop.
    check(
        &[
            (
                "app.js",
                "export function f() { const helper = 1; return helper(); }\n",
            ),
            ("lib.js", lib),
        ],
        "app.js",
        &["L1 helper: drop UnknownName"],
    );
    check(
        &[
            (
                "app.js",
                "let helper = 1;\nexport function f() { return helper(); }\n",
            ),
            ("lib.js", lib),
        ],
        "app.js",
        &["L2 helper: drop UnknownName"],
    );
    // A caller with any binding of the name never resolves Exact.
    let other = "function helper() { return 1; }\n";
    for app in [
        "function f() { var helper = 2; return helper(); }\n",
        "function f(helper) { return helper(); }\n",
        "var helper = 2;\nfunction f() { return helper(); }\n",
        "function f() { try { g(); } catch (helper) { return helper(); } }\n",
        "class helper {}\nfunction f() { return helper(); }\n",
    ] {
        let out = sites(&graph(&[("app.js", app), ("other.js", other)]), "app.js");
        assert!(
            out.iter().all(|s| !s.contains("Exact free_single")),
            "bound caller {app:?}: {out:?}"
        );
    }
    // A `with` body may bind the name: the caller's binding walk does not answer `unbound`,
    // so the hit keeps its candidate at NameOnly (the shadow guard does not drop it).
    check(
        &[
            ("app.js", "function f() { with (o) { return helper(); } }\n"),
            ("other.js", other),
        ],
        "app.js",
        &["L1 helper: NameOnly free_single other.js:helper@1-1"],
    );
}

/// A Python bare name with no import evidence is dropped by main's own rule (#1106), not by the
/// demotion; the imported form keeps its Exact import route.
#[test]
fn control_python_cross_file_bare_name_is_mains_answer() {
    let a = "def helper():\n    return 1\n";
    check(
        &[("a.py", a), ("b.py", "def main():\n    return helper()\n")],
        "b.py",
        &["L2 helper: drop UnknownName"],
    );
    check(
        &[
            ("a.py", a),
            (
                "b.py",
                "from a import helper\n\ndef main():\n    return helper()\n",
            ),
        ],
        "b.py",
        &["L4 helper: Exact import_member a.py:helper@1-2"],
    );
}

/// A language that still reaches the repository-wide rung keeps its Exact `free_single` hit.
#[test]
fn control_c_cross_file_free_function_keeps_its_exact_hit() {
    check(
        &[
            ("a.c", "int helper(void) {\n    return 1;\n}\n"),
            ("b.c", "int run(void) {\n    return helper();\n}\n"),
        ],
        "b.c",
        &["L2 helper: Exact free_single a.c:helper@1-3"],
    );
}

/// The sites of `file` when every file is parsed as `language`, whatever its path suffix.
fn sites_as(
    files: &[(&str, &str)],
    language: prism::languages::Language,
    file: &str,
) -> Vec<String> {
    let parsed = files
        .iter()
        .map(|&(path, src)| {
            (
                path.to_string(),
                prism::ast::ParsedFile::parse(path, src, language).unwrap(),
            )
        })
        .collect::<std::collections::BTreeMap<_, _>>();
    sites(&CallGraph::build(&parsed), file)
}

/// Review round 3, finding 4: the parsed caller language decides, not the path suffix. A
/// Python pair parsed at `.js` paths keeps main's Exact hit.
#[test]
fn a_python_pair_parsed_at_js_paths_keeps_its_exact_hit() {
    let got = sites_as(
        &[
            ("lib.js", "def helper():\n    return 1\n"),
            ("app.js", "def main():\n    return helper()\n"),
        ],
        prism::languages::Language::Python,
        "app.js",
    );
    assert_eq!(got, ["L2 helper: Exact free_single lib.js:helper@1-2"]);
}

/// Review round 3, finding 4: a JavaScript pair parsed at `.py` paths is NameOnly.
#[test]
fn a_javascript_pair_parsed_at_python_paths_is_name_only() {
    let got = sites_as(
        &[
            ("lib.py", "function helper() { return 1; }\n"),
            ("app.py", "function main() { return helper(); }\n"),
        ],
        prism::languages::Language::JavaScript,
        "app.py",
    );
    assert_eq!(got, ["L1 helper: NameOnly free_single lib.py:helper@1-1"]);
}
