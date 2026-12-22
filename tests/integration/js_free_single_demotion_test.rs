//! #891 (D2): every cross-file bare-name hit (R5 `free_single`) from a JS-family caller is
//! NameOnly with the same kind and target (owner decision 2026-10-13: demote, do not drop):
//! a name match is no binding proof between JS files, whatever their shapes. Rows `891/a..g`
//! are the issue-pass fixtures; same-file, import-proven and non-JS resolutions are controls.
use super::js_wrapped_export_test::graph;
use prism::call_graph::CallGraph;

/// Every call site of `file`, as `L<line> <callee>: <outcome>`.
fn sites(cg: &CallGraph, file: &str) -> Vec<String> {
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

fn check(files: &[(&str, &str)], caller: &str, want: &[&str]) {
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

#[test]
fn control_python_cross_file_free_function_is_unchanged() {
    let a = "def helper():\n    return 1\n";
    let b = "def main():\n    return helper()\n";
    check(
        &[("a.py", a), ("b.py", b)],
        "b.py",
        &["L2 helper: Exact free_single a.py:helper@1-2"],
    );
}
