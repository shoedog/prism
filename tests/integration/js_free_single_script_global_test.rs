//! #891 (D2): a cross-file bare-name hit (R5 `free_single`) from a JS-family caller is Exact
//! only with the script-global certificate: caller and target are classic scripts (no
//! `import`/`export`, `require`, `module.exports` or `exports.`), the target is a top-level
//! function declaration and the caller has no binding of the name. Every other such hit is
//! demoted to NameOnly with the same kind (owner decision 2026-10-13: demote, do not drop).
//! Rows `891/a..g` are the issue-pass fixtures; same-file, import-proven and non-JS
//! resolutions are controls.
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
fn row_891_d_control_two_classic_scripts_stay_exact() {
    let app = "function f() { return helper(); }\n";
    let other = "function helper() { return 1; }\n";
    check(
        &[("app.js", app), ("other.js", other)],
        "app.js",
        &["L1 helper: Exact free_single other.js:helper@1-1"],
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
fn each_certificate_condition_is_required() {
    let script_helper = "function helper() { return 1; }\n";
    let script_caller = "function f() { return helper(); }\n";
    let exact = ["L1 helper: Exact free_single other.js:helper@1-1"];
    let demoted = ["L1 helper: NameOnly free_single other.js:helper@1-1"];
    // Positive variants: a TypeScript script pair and a generator declaration.
    check(
        &[("app.ts", script_caller), ("other.ts", script_helper)],
        "app.ts",
        &["L1 helper: Exact free_single other.ts:helper@1-1"],
    );
    check(
        &[
            ("app.js", script_caller),
            ("other.js", "function* helper() { yield 1; }\n"),
        ],
        "app.js",
        &exact,
    );
    // The target file is not a classic script: `require`, `module.exports`, `exports.`, ESM.
    for other in [
        "function helper() { return 1; }\nconst fs = require('fs');\n",
        "function helper() { return 1; }\nmodule.exports = {};\n",
        "function helper() { return 1; }\nexports.x = 1;\n",
        "function helper() { return 1; }\nimport './side.js';\n",
        "function helper() { return 1; }\nexport {};\n",
    ] {
        check(
            &[("app.js", script_caller), ("other.js", other)],
            "app.js",
            &demoted,
        );
    }
    // The calling file is not a classic script.
    for app in [
        "function f() { return helper(); }\nfunction g() { return require('x'); }\n",
        "function f() { return helper(); }\nmodule.exports = f;\n",
        "function f() { return helper(); }\nexports.f = f;\n",
        "function f() { return helper(); }\nexport {};\n",
    ] {
        let out = sites(
            &graph(&[("app.js", app), ("other.js", script_helper)]),
            "app.js",
        );
        let helper: Vec<_> = out.iter().filter(|s| s.contains(" helper:")).collect();
        assert_eq!(helper, demoted.iter().collect::<Vec<_>>(), "caller {app:?}");
    }
    // `.mjs` is a module and `.cjs` is CommonJS whatever their syntax.
    check(
        &[("app.mjs", script_caller), ("other.js", script_helper)],
        "app.mjs",
        &demoted,
    );
    check(
        &[("app.js", script_caller), ("other.cjs", script_helper)],
        "app.js",
        &["L1 helper: NameOnly free_single other.cjs:helper@1-1"],
    );
    // The target is not a top-level function declaration.
    for other in [
        "var helper = function () { return 1; };\n",
        "const helper = () => 1;\n",
        "{ function helper() { return 1; } }\n",
    ] {
        let out = sites(
            &graph(&[("app.js", script_caller), ("other.js", other)]),
            "app.js",
        );
        assert!(
            out.iter().all(|s| !s.contains("Exact")),
            "non-declaration target {other:?}: {out:?}"
        );
    }
}

#[test]
fn negative_a_bound_name_never_certifies_and_an_es_module_binding_stays_unresolved() {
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
    // A classic-script caller with any binding of the name does not certify.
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
