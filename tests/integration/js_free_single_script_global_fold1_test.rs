//! #891 review round 1 (PR #1095): the script-global certificate is static binding under a
//! script-loading contract and must be conservative. Each test pins a witnessed member of a
//! class the first certificate admitted at Exact; every one keeps its candidate at NameOnly.
use super::js_wrapped_export_test::graph;
use prism::ast::ParsedFile;
use prism::call_graph::CallGraph;
use prism::languages::Language;
use std::collections::BTreeMap;

const LIB: &str = "function helper() { return 1; }\n";
const CALLER: &str = "function run() { return helper(-2); }\n";

/// The outcome of every `helper` call in `app.js`, as `<confidence> <kind> <file>:<name>`.
fn helper_calls(cg: &CallGraph) -> Vec<String> {
    let mut out: Vec<String> = cg
        .calls
        .values()
        .flatten()
        .filter(|s| s.caller.file == "app.js" && s.callee_name == "helper")
        .map(|site| {
            let outcome = cg.resolve_call_site_full(site);
            match outcome.drop {
                Some(reason) => format!("drop {reason:?}"),
                None => outcome
                    .resolved
                    .iter()
                    .map(|r| {
                        format!(
                            "{:?} {} {}:{}",
                            r.confidence,
                            r.kind.as_str(),
                            r.target.file,
                            r.target.name
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", "),
            }
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

const EXACT: &str = "Exact free_single lib.js:helper";
const NAME_ONLY: &str = "NameOnly free_single lib.js:helper";

fn assert_helper(files: &[(&str, &str)], want: &str) {
    assert_cases(&[(files.to_vec(), want)]);
}

/// Every case is checked before the test fails, so a red run lists each failing case.
fn assert_cases(cases: &[(Vec<(&str, &str)>, &str)]) {
    let failed: Vec<String> = cases
        .iter()
        .filter_map(|(files, want)| {
            let got = helper_calls(&graph(files));
            (got != [*want]).then(|| format!("{files:?}: got {got:?}, want {want}"))
        })
        .collect();
    assert!(
        failed.is_empty(),
        "{} case(s) failed:\n{}",
        failed.len(),
        failed.join("\n")
    );
}

#[test]
fn control_the_plain_script_pair_is_exact() {
    assert_helper(&[("app.js", CALLER), ("lib.js", LIB)], EXACT);
    // An unrelated third script and an unrelated module write leave the certificate alone.
    assert_helper(
        &[
            ("app.js", CALLER),
            ("lib.js", LIB),
            (
                "third.js",
                "var other = 1;\nother = 2;\nwindow.other = 3;\n",
            ),
            ("mod.js", "let x;\nx = 1;\nexport { x };\n"),
        ],
        EXACT,
    );
}

/// Finding 1: an escaped spelling in the calling file can be a binding of the name that the
/// binding index does not see (`helper` is `helper`).
#[test]
fn an_escaped_identifier_in_the_caller_withholds_the_certificate() {
    let cases = [
        "function run() { const hel\\u0070er = Math.abs; return helper(-2); }\n",
        "function run() { const { abs: hel\\u0070er } = Math; return helper(-2); }\n",
        "function run() { let [hel\\u0070er] = [Math.abs]; return helper(-2); }\n",
        "function run() { try { g(); } catch (hel\\u0070er) { return helper(-2); } }\n",
        "function run(xs) { for (const hel\\u0070er of xs) { return helper(-2); } }\n",
        "function run(hel\\u0070er) { return helper(-2); }\n",
        "var hel\\u0070er = Math.abs;\nfunction run() { return helper(-2); }\n",
    ]
    .map(|app| (vec![("app.js", app), ("lib.js", LIB)], NAME_ONLY));
    assert_cases(&cases);
}

/// Finding 2: an unbound lookup reads the global binding, which any script can write.
#[test]
fn a_write_of_the_global_name_anywhere_withholds_the_certificate() {
    // A write in the caller, in the target script, or in a third script.
    let mut cases = Vec::new();
    for app in [
        "function run() { helper = Math.abs; return helper(-2); }\n",
        "function run() { helper += 1; return helper(-2); }\n",
        "function run() { helper++; return helper(-2); }\n",
        "function run(xs) { [helper] = xs; return helper(-2); }\n",
        "function run(o) { ({ helper } = o); return helper(-2); }\n",
        "function run(xs) { for (helper of xs) {} return helper(-2); }\n",
        "function run(o) { for (helper in o) {} return helper(-2); }\n",
    ] {
        cases.push((vec![("app.js", app), ("lib.js", LIB)], NAME_ONLY));
    }
    for lib in [
        "function helper() { return 1; }\nfunction init() { helper = Math.abs; }\n",
        "function helper() { return 1; }\nvar helper = Math.abs;\n",
    ] {
        cases.push((vec![("app.js", CALLER), ("lib.js", lib)], NAME_ONLY));
    }
    for third in [
        "helper = Math.abs;\n",
        "var helper = Math.abs;\n",
        "globalThis.helper = Math.abs;\n",
        "window.helper = Math.abs;\n",
        "self.helper = Math.abs;\n",
        "this.helper = Math.abs;\n",
        "window['helper'] = Math.abs;\n",
        "window[name] = Math.abs;\n",
        "delete window.helper;\n",
        // A module also reaches the global object.
        "globalThis.helper = Math.abs;\nexport {};\n",
        // An escaped spelling can write any name.
        "hel\\u0070er = Math.abs;\n",
    ] {
        cases.push((
            vec![("app.js", CALLER), ("lib.js", LIB), ("third.js", third)],
            NAME_ONLY,
        ));
    }
    assert_cases(&cases);
}

/// Finding 2: direct `eval`, `with` and the `Function` constructor in the caller or the target
/// can write the global binding without spelling a write.
#[test]
fn dynamic_code_in_the_caller_or_the_target_withholds_the_certificate() {
    let extras = [
        "function g(s) { eval(s); }\n",
        "function g(o) { with (o) { x(); } }\n",
        "function g(s) { return new Function(s); }\n",
    ]
    .map(|extra| (format!("{CALLER}{extra}"), format!("{LIB}{extra}")));
    let mut cases = Vec::new();
    for (app, lib) in &extras {
        cases.push((vec![("app.js", app.as_str()), ("lib.js", LIB)], NAME_ONLY));
        cases.push((
            vec![("app.js", CALLER), ("lib.js", lib.as_str())],
            NAME_ONLY,
        ));
    }
    assert_cases(&cases);
}

/// Finding 3: CommonJS and module syntax in any spelling makes a file no classic script.
#[test]
fn module_syntax_in_any_spelling_is_no_classic_script() {
    let mut cases = Vec::new();
    for lib in [
        "function helper() { return 1; }\n(module).exports = helper;\n",
        "function helper() { return 1; }\nconst m = module;\nm.exports = helper;\n",
        "function helper() { return 1; }\nmod\\u0075le.exports = helper;\n",
        "function helper() { return 1; }\nconst r = require;\n",
        "function helper() { return 1; }\nconst e = (exports);\n",
        "function helper() { return 1; }\nconst u = import.meta.url;\n",
        "function helper() { return 1; }\nawait load();\n",
    ] {
        cases.push((vec![("app.js", CALLER), ("lib.js", lib)], NAME_ONLY));
    }
    for app in [
        "function run() { return helper(-2); }\n(module).exports = run;\n",
        "function run() { return helper(-2); }\nconst u = import.meta.url;\n",
        "function run() { return helper(-2); }\nawait load();\n",
    ] {
        cases.push((vec![("app.js", app), ("lib.js", LIB)], NAME_ONLY));
    }
    assert_cases(&cases);
}

/// Finding 5: the language gate reads the parsed language, not the path suffix.
#[test]
fn a_python_file_parsed_at_a_js_path_keeps_its_exact_fallback() {
    let parsed: BTreeMap<String, ParsedFile> = [
        ("a.js", "def helper():\n    return 1\n"),
        ("b.js", "def main():\n    return helper()\n"),
    ]
    .into_iter()
    .map(|(path, src)| {
        (
            path.to_string(),
            ParsedFile::parse(path, src, Language::Python).unwrap(),
        )
    })
    .collect();
    let cg = CallGraph::build(&parsed);
    let site = cg
        .calls
        .values()
        .flatten()
        .find(|s| s.caller.file == "b.js" && s.callee_name == "helper")
        .expect("helper call");
    let outcome = cg.resolve_call_site_full(site);
    let got: Vec<_> = outcome
        .resolved
        .iter()
        .map(|r| {
            (
                format!("{:?}", r.confidence),
                r.kind.as_str(),
                r.target.file.as_str(),
            )
        })
        .collect();
    assert_eq!(got, [("Exact".to_string(), "free_single", "a.js")]);
}

/// Finding 6: a target that is not a top-level function declaration keeps its candidate at
/// NameOnly (a drop would also not be Exact, so the candidate is asserted).
#[test]
fn non_declaration_targets_are_name_only_not_dropped() {
    let cases = [
        "var helper = function () { return 1; };\n",
        "const helper = () => 1;\n",
        "{ function helper() { return 1; } }\n",
    ]
    .map(|lib| (vec![("app.js", CALLER), ("lib.js", lib)], NAME_ONLY));
    assert_cases(&cases);
}
