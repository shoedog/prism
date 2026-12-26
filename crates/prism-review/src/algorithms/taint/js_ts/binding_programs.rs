// The programs of the module-binding tests, with the answer that the binary of `fc1d30a1` gave for
// each with all its lines changed. A "yes" for `type_only_import` and `shadowed_on_the_same_line` is
// not ideal; they are pinned, not corrected.
//
// Included by `bindings_tests.rs` and by `tests/cli/taint_module_bindings_test.rs`.

/// Programs with syntax that JavaScript does not have.
pub const TS_ONLY: [&str; 2] = ["type_only_import", "import_equals"];

/// Name, program, and whether it has a sink.
pub const PROGRAMS: &[(&str, &str, bool)] = &[
    (
        "default_import",
        "import axios from \"axios\";\napp.get(\"/x\", (req, res) => {\n  const u = req.query.u;\n  axios(u);\n});\n",
        true,
    ),
    (
        "namespace_import",
        "import * as ax from \"axios\";\napp.get(\"/x\", (req, res) => {\n  const u = req.query.u;\n  ax.get(u);\n});\n",
        true,
    ),
    (
        "named_import",
        "import { get } from \"axios\";\napp.get(\"/x\", (req, res) => {\n  const u = req.query.u;\n  get(u);\n});\n",
        true,
    ),
    (
        "renamed_import",
        "import { get as g } from \"axios\";\napp.get(\"/x\", (req, res) => {\n  const u = req.query.u;\n  g(u);\n});\n",
        true,
    ),
    (
        "import_with_comments",
        "import /* c */ { get as g } /* d */ from \"axios\";\napp.get(\"/x\", (req, res) => {\n  const u = req.query.u;\n  g(u);\n});\n",
        true,
    ),
    (
        "type_only_import",
        "import type { get as g } from \"axios\";\napp.get(\"/x\", (req, res) => {\n  const u = req.query.u;\n  g(u);\n});\n",
        true,
    ),
    (
        "plain_require",
        "const ax = require(\"axios\");\napp.get(\"/x\", (req, res) => {\n  const u = req.query.u;\n  ax.get(u);\n});\n",
        true,
    ),
    (
        "destructured",
        "const { get } = require(\"axios\");\napp.get(\"/x\", (req, res) => {\n  const u = req.query.u;\n  get(u);\n});\n",
        true,
    ),
    (
        "destructured_renamed",
        "const { get: g } = require(\"axios\");\napp.get(\"/x\", (req, res) => {\n  const u = req.query.u;\n  g(u);\n});\n",
        true,
    ),
    (
        "member_require",
        "const g = require(\"axios\").get;\napp.get(\"/x\", (req, res) => {\n  const u = req.query.u;\n  g(u);\n});\n",
        true,
    ),
    (
        "second_declarator",
        "const unused = 0, { get: g } = require(\"axios\");\napp.get(\"/x\", (req, res) => {\n  const u = req.query.u;\n  g(u);\n});\n",
        true,
    ),
    (
        "two_modules_in_one_list",
        "const { get: g } = require(\"superagent\"), { get: k } = require(\"axios\");\napp.get(\"/x\", (req, res) => {\n  const u = req.query.u;\n  g(u);\n  k(u);\n});\n",
        true,
    ),
    (
        "same_name_from_two_modules",
        "var { get: g } = require(\"lodash\");\nvar { get: g } = require(\"axios\");\napp.get(\"/x\", (req, res) => {\n  const u = req.query.u;\n  g(u);\n});\n",
        true,
    ),
    (
        "parenthesised",
        "const ax = (require(\"axios\"));\napp.get(\"/x\", (req, res) => {\n  const u = req.query.u;\n  ax.get(u);\n});\n",
        true,
    ),
    (
        "template_literal",
        "const ax = require(`axios`);\napp.get(\"/x\", (req, res) => {\n  const u = req.query.u;\n  ax.get(u);\n});\n",
        true,
    ),
    (
        "same_line",
        "const { get: g } = require(\"axios\"); app.get(\"/x\", (req, res) => { const u = req.query.u; g(u); });\n",
        true,
    ),
    (
        "require_in_the_function",
        "app.get(\"/x\", (req, res) => {\n  const u = req.query.u;\n  const { get: g } = require(\"axios\");\n  g(u);\n});\n",
        true,
    ),
    (
        "require_after_the_callback",
        "app.get(\"/x\", (req, res) => {\n  const u = req.query.u;\n  g(u);\n});\nconst { get: g } = require(\"axios\");\n",
        true,
    ),
    (
        "require_in_another_function",
        "function other() {\n  const { get: g } = require(\"axios\");\n}\napp.get(\"/x\", (req, res) => {\n  const u = req.query.u;\n  g(u);\n});\n",
        false,
    ),
    (
        "require_in_an_ended_block",
        "{\n  const { get: g } = require(\"axios\");\n}\napp.get(\"/x\", (req, res) => {\n  const u = req.query.u;\n  g(u);\n});\n",
        false,
    ),
    (
        "shadowed_by_a_parameter",
        "const { get: g } = require(\"axios\");\napp.get(\"/x\", (req, g) => {\n  const u = req.query.u;\n  g(u);\n});\n",
        false,
    ),
    (
        "shadowed_by_a_local",
        "const { get: g } = require(\"axios\");\napp.get(\"/x\", (req, res) => {\n  const u = req.query.u;\n  const g = (x) => x;\n  g(u);\n});\n",
        false,
    ),
    (
        "shadowed_on_the_same_line",
        "const { get: g } = require(\"axios\");\napp.get(\"/x\", (req, res) => {\n  const u = req.query.u;\n  const g = (x) => x; g(u);\n});\n",
        true,
    ),
    (
        "bare_yaml_load",
        "const { load } = require(\"js-yaml\");\napp.get(\"/x\", (req, res) => {\n  const u = req.query.u;\n  load(u);\n});\n",
        true,
    ),
    (
        "bare_yaml_renamed",
        "const { load: l } = require(\"js-yaml\");\napp.get(\"/x\", (req, res) => {\n  const u = req.query.u;\n  l(u);\n});\n",
        true,
    ),
    (
        "bare_yaml_import",
        "import { load } from \"js-yaml\";\napp.get(\"/x\", (req, res) => {\n  const u = req.query.u;\n  load(u);\n});\n",
        true,
    ),
    (
        "yaml_safe_schema",
        "const { load, JSON_SCHEMA } = require(\"js-yaml\");\napp.get(\"/x\", (req, res) => {\n  const u = req.query.u;\n  load(u, { schema: JSON_SCHEMA });\n});\n",
        false,
    ),
    (
        "error_above",
        "const x = = 1;\nconst { get: g } = require(\"axios\");\napp.get(\"/x\", (req, res) => {\n  const u = req.query.u;\n  g(u);\n});\n",
        true,
    ),
    (
        "error_in_the_list",
        "const a = , { get: g } = require(\"axios\");\napp.get(\"/x\", (req, res) => {\n  const u = req.query.u;\n  g(u);\n});\n",
        true,
    ),
    (
        "import_equals",
        "import ax = require(\"axios\");\napp.get(\"/x\", (req, res) => {\n  const u = req.query.u;\n  ax.get(u);\n});\n",
        false,
    ),
    (
        "dynamic_import",
        "app.get(\"/x\", async (req, res) => {\n  const u = req.query.u;\n  const { get: g } = await import(\"axios\");\n  g(u);\n});\n",
        false,
    ),
    (
        "re_export",
        "export { get as g } from \"axios\";\napp.get(\"/x\", (req, res) => {\n  const u = req.query.u;\n  g(u);\n});\n",
        false,
    ),
    (
        "subscript_member",
        "const g = require(\"axios\")[\"get\"];\napp.get(\"/x\", (req, res) => {\n  const u = req.query.u;\n  g(u);\n});\n",
        false,
    ),
    (
        "nested_pattern",
        "const { a: { get: g } } = require(\"axios\");\napp.get(\"/x\", (req, res) => {\n  const u = req.query.u;\n  g(u);\n});\n",
        false,
    ),
    (
        "later_assignment",
        "let g;\ng = require(\"axios\").get;\napp.get(\"/x\", (req, res) => {\n  const u = req.query.u;\n  g(u);\n});\n",
        false,
    ),
    (
        "other_module",
        "const { get: g } = require(\"lodash\");\napp.get(\"/x\", (req, res) => {\n  const u = req.query.u;\n  g(u);\n});\n",
        false,
    ),
    (
        "module_with_suffix",
        "const { get: g } = require(\"axios/lib\");\napp.get(\"/x\", (req, res) => {\n  const u = req.query.u;\n  g(u);\n});\n",
        false,
    ),
    (
        "no_import",
        "app.get(\"/x\", (req, res) => {\n  const u = req.query.u;\n  get(u);\n});\n",
        false,
    ),
];
