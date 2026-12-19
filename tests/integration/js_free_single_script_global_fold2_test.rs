//! #891 review round 2 (PR #1095): the certificate's inputs at the resolver boundary. A parse
//! error, a non-declaration target and module or CommonJS syntax withhold it (the candidate
//! stays at NameOnly, never a drop); the words `require`, `exports` and `module` outside an
//! identifier position leave it standing. Direct fact rows are in
//! `src/resolution/js_ts/script_global_tests.rs`.
use super::js_wrapped_export_test::graph;

/// The outcome of every `helper` call in files whose stem is `app`, one entry per distinct
/// outcome: `<confidence> <kind> <file>:<name>` or `drop <reason>`.
fn helper_outcomes(files: &[(&str, &str)]) -> Vec<String> {
    let cg = graph(files);
    let mut out: Vec<String> = cg
        .calls
        .values()
        .flatten()
        .filter(|s| s.caller.file.starts_with("app.") && s.callee_name == "helper")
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

/// Every case is checked before the test fails.
fn assert_cases(cases: &[(Vec<(&str, &str)>, String)]) {
    let failed: Vec<String> = cases
        .iter()
        .filter_map(|(files, want)| {
            let got = helper_outcomes(files);
            (got != [want.clone()]).then(|| format!("{files:?}: got {got:?}, want {want}"))
        })
        .collect();
    assert!(
        failed.is_empty(),
        "{} case(s) failed:\n{}",
        failed.len(),
        failed.join("\n")
    );
}

const CALLER: &str = "function run() { return helper(-2); }\n";
const LIB: &str = "function helper() { return 1; }\n";

fn exact(lib: &str) -> String {
    format!("Exact free_single {lib}:helper")
}

fn name_only(lib: &str) -> String {
    format!("NameOnly free_single {lib}:helper")
}

#[test]
fn a_parse_error_in_the_caller_or_the_target_withholds_the_certificate() {
    let cases = [
        // The caller: the call sits before a broken declaration.
        (
            vec![
                (
                    "app.js",
                    "function run() { return helper(-2); }\nfunction broken( {\n",
                ),
                ("lib.js", LIB),
            ],
            name_only("lib.js"),
        ),
        // The target: a clean declaration followed by a broken one.
        (
            vec![
                ("app.js", CALLER),
                (
                    "lib.js",
                    "function helper() { return 1; }\nfunction broken( {\n",
                ),
            ],
            name_only("lib.js"),
        ),
        // The same in TypeScript.
        (
            vec![
                (
                    "app.ts",
                    "function run() { return helper(-2); }\nfunction broken( {\n",
                ),
                ("lib.ts", LIB),
            ],
            name_only("lib.ts"),
        ),
        // Control: both clean.
        (vec![("app.js", CALLER), ("lib.js", LIB)], exact("lib.js")),
    ];
    assert_cases(&cases);
}

#[test]
fn a_nested_function_or_declarator_target_is_name_only() {
    let libs = [
        "function outer() { function helper() { return 1; } return helper; }\n",
        "var helper = function () { return 1; };\n",
        "let helper = () => 1;\n",
        "const helper = () => 1;\n",
    ];
    let cases: Vec<_> = libs
        .iter()
        .map(|lib| {
            (
                vec![("app.js", CALLER), ("lib.js", *lib)],
                name_only("lib.js"),
            )
        })
        .collect();
    assert_cases(&cases);
    // A named function expression is indexed under no free name: the hit is a drop.
    assert_cases(&[(
        vec![
            ("app.js", CALLER),
            ("lib.js", "var helper = function named() { return 1; };\n"),
        ],
        "drop UnknownName".to_string(),
    )]);
}

#[test]
fn a_typescript_namespace_target_is_name_only() {
    let cases: Vec<_> = [
        "namespace N { export function helper() { return 1; } }\n",
        "module M { export function helper() { return 1; } }\n",
    ]
    .iter()
    .map(|lib| {
        (
            vec![("app.ts", CALLER), ("lib.ts", *lib)],
            name_only("lib.ts"),
        )
    })
    .collect();
    assert_cases(&cases);
    // A bodiless ambient declaration indexes no callable: the hit is a drop, never Exact.
    assert_cases(&[(
        vec![
            ("app.ts", CALLER),
            (
                "lib.ts",
                "declare namespace N { function helper(): number; }\n",
            ),
        ],
        "drop UnknownName".to_string(),
    )]);
}

#[test]
fn jsx_and_tsx_callers_and_targets_follow_the_same_rule() {
    let jsx_caller = "function run() { return <div>{helper(-2)}</div>; }\n";
    let cases = [
        (
            vec![("app.jsx", jsx_caller), ("lib.jsx", LIB)],
            exact("lib.jsx"),
        ),
        (
            vec![("app.tsx", jsx_caller), ("lib.tsx", LIB)],
            exact("lib.tsx"),
        ),
        (
            vec![("app.jsx", jsx_caller), ("lib.js", LIB)],
            exact("lib.js"),
        ),
        (
            vec![("app.tsx", jsx_caller), ("lib.ts", LIB)],
            exact("lib.ts"),
        ),
        // A module caller or target withholds it.
        (
            vec![
                (
                    "app.jsx",
                    "export function run() { return <i>{helper(-2)}</i>; }\n",
                ),
                ("lib.jsx", LIB),
            ],
            name_only("lib.jsx"),
        ),
        (
            vec![
                ("app.tsx", jsx_caller),
                ("lib.tsx", "export function helper() { return 1; }\n"),
            ],
            name_only("lib.tsx"),
        ),
        // A write of the name in a `.tsx` file anywhere withholds it.
        (
            vec![
                ("app.tsx", jsx_caller),
                ("lib.tsx", LIB),
                ("third.tsx", "window.helper = null;\n"),
            ],
            name_only("lib.tsx"),
        ),
    ];
    assert_cases(&cases);
}

/// `require`, `exports` and `module` in a string, a comment or as a property name are not
/// CommonJS: the certificate still holds, in the caller and in the target.
#[test]
fn commonjs_words_outside_an_identifier_position_do_not_withhold_the_certificate() {
    let words = [
        "var s = 'require(\"x\")';\n",
        "var s = \"module.exports = helper\";\n",
        "var s = `exports.helper`;\n",
        "// require('x'); module.exports = helper;\n",
        "/* exports */\n",
        "var o = {};\no.require('x');\n",
        "var o = {};\no.exports = 1;\n",
        "var o = {};\no.module.exports = 1;\n",
        "var o = { require: 1, exports: 2, module: 3 };\n",
    ];
    let libs: Vec<String> = words.iter().map(|e| format!("{LIB}{e}")).collect();
    let apps: Vec<String> = words.iter().map(|e| format!("{CALLER}{e}")).collect();
    let mut cases = Vec::new();
    for lib in &libs {
        cases.push((
            vec![("app.js", CALLER), ("lib.js", lib.as_str())],
            exact("lib.js"),
        ));
    }
    for app in &apps {
        cases.push((
            vec![("app.js", app.as_str()), ("lib.js", LIB)],
            exact("lib.js"),
        ));
    }
    assert_cases(&cases);
}

/// Control for the previous test: the same words as identifiers do withhold it.
#[test]
fn commonjs_words_as_identifiers_withhold_the_certificate() {
    let libs: Vec<String> = [
        "require('x');\n",
        "module.exports = helper;\n",
        "exports.helper = helper;\n",
    ]
    .iter()
    .map(|e| format!("{LIB}{e}"))
    .collect();
    let cases: Vec<_> = libs
        .iter()
        .map(|lib| {
            (
                vec![("app.js", CALLER), ("lib.js", lib.as_str())],
                name_only("lib.js"),
            )
        })
        .collect();
    assert_cases(&cases);
}

/// Direct `eval`, `with` and the `Function` constructor, in a `.ts` pair and as a property
/// (`o.eval`, which is no direct eval).
#[test]
fn dynamic_spellings_withhold_only_as_identifiers() {
    let dynamic: Vec<String> = [
        "function g(s) { eval(s); }\n",
        "function g(o) { with (o) { x(); } }\n",
        "const F = Function;\n",
    ]
    .iter()
    .map(|e| format!("{LIB}{e}"))
    .collect();
    let property = format!("{LIB}function g(o) {{ o.eval(1); }}\n");
    let mut cases: Vec<_> = dynamic
        .iter()
        .map(|lib| {
            (
                vec![("app.ts", CALLER), ("lib.ts", lib.as_str())],
                name_only("lib.ts"),
            )
        })
        .collect();
    cases.push((
        vec![("app.ts", CALLER), ("lib.ts", property.as_str())],
        exact("lib.ts"),
    ));
    assert_cases(&cases);
}
