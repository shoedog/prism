//! `new C()` sites that get no link (#892): each program has the reason of its rule in the
//! dump. Programs marked (N) were run with Node.

use crate::js_constructor_support::*;
use prism::navigation::queries;
use prism::repo_loader::load_repo;

// --- controls: no link before and after ---

/// (N) prints replaced.
const REASSIGNED: &str = "export class A {
  constructor() { console.log('original'); }
}
A = class { constructor() { console.log('replaced'); } };
";
const NEW_A: &str = "import { A } from './a.mjs';
function direct() { return new A(); }
direct();
";

#[test]
fn control_a_reassigned_class() {
    refused(
        &[("a.mjs", REASSIGNED), ("main.mjs", NEW_A)],
        &["A export_unproved"],
    );
    // The same file.
    refused(
        &[(
            "main.mjs",
            "class A { constructor() {} }\nA = class {};\nfunction direct() { return new A(); }\ndirect();\n",
        )],
        &["A unclear_binding"],
    );
}

/// (N) prints replaced.
#[test]
fn control_a_write_spelled_with_an_escape() {
    let written = "export class A {
  constructor() { console.log('original'); }
}
\\u0041 = class { constructor() { console.log('replaced'); } };
";
    refused(
        &[("a.mjs", written), ("main.mjs", NEW_A)],
        &["A class_unproved"],
    );
}

/// (N) prints replaced.
#[test]
fn control_a_direct_eval_in_the_file_of_the_class() {
    let written = "export class A {
  constructor() { console.log('original'); }
}
eval(\"A = class { constructor() { console.log('replaced'); } }\");
";
    refused(
        &[("a.mjs", written), ("main.mjs", NEW_A)],
        &["A class_unproved"],
    );
}

/// (N) prints here, then inner; the `var` program prints here.
#[test]
fn control_another_declaration_of_the_name() {
    refused(
        &[
            BOX,
            (
                "main.mjs",
                "import { Box } from './box.mjs';
class Here { constructor() { console.log('here'); } }
function direct(Box) { return new Box(); }
direct(Here);
",
            ),
        ],
        &["Box not_a_class"],
    );
    refused(
        &[(
            "main.mjs",
            "function direct() { return new Box(); }
class Here { constructor() { console.log('here'); } }
var Box = Here;
direct();
",
        )],
        &["Box not_a_class"],
    );
    refused(
        &[
            BOX,
            (
                "main.mjs",
                "import { Box } from './box.mjs';
function direct() {
  class Box { constructor() { console.log('inner'); } }
  return new Box();
}
direct();
",
            ),
        ],
        &["Box not_module_level"],
    );
}

/// (N) `a.js` runs, not `a.ts`.
#[test]
fn control_a_specifier_with_a_js_and_a_ts_file() {
    refused(
        &[
            (
                "a.js",
                "export class A {\n  constructor() { console.log('js'); }\n}\n",
            ),
            (
                "a.ts",
                "export class A {\n  constructor() { console.log('ts'); }\n}\n",
            ),
            (
                "main.mjs",
                "import { A } from './a.js';\nfunction direct() { return new A(); }\ndirect();\n",
            ),
        ],
        // The route of `./a.js` is ambiguous (condition 3).
        &["A module_unproved"],
    );
}

#[test]
fn control_module_that_is_missing_or_a_package_or_two_exports_of_one_name() {
    refused(
        &[(
            "main.mjs",
            "import { A } from './gone.mjs';\nfunction direct() { return new A(); }\ndirect();\n",
        )],
        &["A module_unproved"],
    );
    refused(
        &[(
            "main.mjs",
            "import { A } from 'pkg';\nfunction direct() { return new A(); }\ndirect();\n",
        )],
        &["A not_relative"],
    );
    refused(
        &[
            (
                "a.mjs",
                "export class A {\n  constructor() {}\n}\nclass B {}\nexport { B as A };\n",
            ),
            ("main.mjs", NEW_A),
        ],
        &["A export_unproved"],
    );
}

#[test]
fn control_a_decorated_class() {
    let main = "import { A } from './a';\nfunction direct() { return new A(); }\ndirect();\n";
    for (a, reason) in [
        (
            "@dec\nexport class A {\n  constructor() {}\n}\n",
            "A export_unproved",
        ),
        (
            "export @dec class A {\n  constructor() {}\n}\n",
            "A export_unproved",
        ),
        (
            "@dec\nclass A {\n  constructor() {}\n}\nexport { A };\n",
            "A export_unproved",
        ),
    ] {
        refused(&[("a.ts", a), ("main.ts", main)], &[reason]);
    }
    for same_file in [
        "@dec\nclass A {\n  constructor() {}\n}\nfunction direct() { return new A(); }\n",
        "@dec\nexport class A {\n  constructor() {}\n}\nfunction direct() { return new A(); }\n",
        "@dec\nclass A {\n  constructor() {}\n}\nexport { A };\nfunction direct() { return new A(); }\n",
    ] {
        refused(&[("main.ts", same_file)], &["A class_unproved"]);
    }
}

#[test]
fn control_an_abstract_class_a_namespace_a_class_expression_and_a_type_import() {
    refused(
        &[(
            "main.ts",
            "export abstract class A {\n  constructor() {}\n}\nfunction direct() { return new A(); }\n",
        )],
        &["A not_a_class"],
    );
    refused(
        &[
            ("a.ts", "export abstract class A {\n  constructor() {}\n}\n"),
            (
                "main.ts",
                "import { A } from './a';\nfunction direct() { return new A(); }\n",
            ),
        ],
        &["A export_unproved"],
    );
    refused(
        &[(
            "main.ts",
            "namespace N {\n  export class A { constructor() {} }\n  export function direct() { return new A(); }\n}\n",
        )],
        &["A not_module_level"],
    );
    refused(
        &[(
            "main.ts",
            "const A = class {\n  constructor() {}\n};\nfunction direct() { return new A(); }\n",
        )],
        &["A not_a_class"],
    );
    refused(
        &[
            ("a.ts", "export class A {\n  constructor() {}\n}\n"),
            (
                "main.ts",
                "import type { A } from './a';\nfunction direct() { return new A(); }\n",
            ),
        ],
        // A type import declares no value, so condition 2 answers first.
        &["A outside_name"],
    );
}

/// (N) for the program with the object method: nothing of it runs as a constructor.
#[test]
fn control_no_own_constructor() {
    let direct = "function direct() { return new Box(); }\ndirect();\n";
    for class in [
        "class Box {}\n",
        "class Box { static constructor() {} }\n",
        // (N) the real constructor runs, but the two ids are equal.
        "class Box { static constructor() {} constructor() { console.log('real'); } }\n",
        "class Box {\n  make() { return { constructor() { console.log('object'); } }; }\n}\n",
    ] {
        let program = format!("{class}{direct}");
        refused(&[("main.mjs", &program)], &["Box no_own_constructor"]);
    }
    // (N) `Box` runs; inherited constructors are not part of this link.
    refused(
        &[(
            "main.mjs",
            "class Box { constructor() { console.log('base'); } }
class Sub extends Box {}
function direct() { return new Sub(); }
direct();
",
        )],
        &["Sub no_own_constructor"],
    );
}

#[test]
fn control_forms_that_are_not_a_plain_name() {
    refused(
        &[
            BOX,
            (
                "main.ts",
                "import * as ns from './box.mjs';
import { Box } from './box.mjs';
class Sub extends Box {
  constructor() { super(); }
}
class H {
  make() { return new this.Box(); }
}
type T = new () => Box;
function direct() {
  new ns.Box('n');
  new (Box)('p');
  return new Error('e');
}
",
            ),
        ],
        &[
            "- not_a_plain_name",
            "- not_a_plain_name",
            "- not_a_plain_name",
            "Error outside_name",
        ],
    );
}

#[test]
fn control_sites_in_a_class_body_have_no_caller() {
    for site in [
        "class H { field = new Box('f'); }",
        "class H { static { new Box('s'); } }",
        "class H { [new Box('k')]() {} }",
    ] {
        for program in [
            format!("import {{ Box }} from './box.mjs';\n{site}\n"),
            format!("import {{ Box }} from './box.mjs';\nfunction direct() {{\n  {site}\n}}\ndirect();\n"),
        ] {
            refused(&[BOX, ("main.mjs", &program)], &["Box no_caller"]);
        }
    }
    // A member or parameter decorator runs when the class is defined.
    for site in [
        "class H { @dec(new Box()) m() {} }",
        "class H { m(@dec(new Box()) a: number) {} }",
    ] {
        let program =
            format!("import {{ Box }} from './box.mjs';\nfunction direct() {{\n  {site}\n}}\n");
        refused(&[BOX, ("main.ts", &program)], &["Box no_caller"]);
    }
}

#[test]
fn a_computed_name_outside_every_callable_belongs_to_the_module() {
    for object in [
        "const o = { [new Box('k')]: 1 };",
        "const o = { [new Box('k').id]() {} };",
        "const o = { get [new Box('k')]() { return 1; } };",
        "const o = { async *[new Box('k')]() {} };",
        "const { [new Box('k').id]: v } = {};",
    ] {
        let main = format!("import {{ Box }} from './box.mjs';\n{object}\n");
        let s = session(&[BOX, ("main.mjs", &main)]);
        let want = link(
            &main,
            "new Box('k')",
            0,
            "main.mjs:<anon@module>@1",
            "Box",
            "box.mjs:constructor@2",
        );
        assert_eq!(links(&s), vec![want], "{object}");
    }
}

#[test]
fn a_computed_name_of_an_object_method_is_outside_the_method() {
    let main = "import { Box } from './box.mjs';
function direct() { return { [new Box('k')]() {} }; }
direct();
";
    let s = session(&[BOX, ("main.mjs", main)]);
    assert_eq!(
        links(&s),
        vec![link(
            main,
            "new Box('k')",
            0,
            "main.mjs:direct@2",
            "Box",
            "box.mjs:constructor@2"
        )]
    );
    check_counts(&s);
}

#[test]
fn control_a_parse_error_in_the_class_or_the_imported_file() {
    refused(
        &[(
            "main.mjs",
            "class A {\n  constructor() {}\n  m() { let = ; }\n}\nfunction direct() { return new A(); }\n",
        )],
        &["A class_unproved"],
    );
    refused(
        &[
            (
                "a.mjs",
                "export class A {\n  constructor() {}\n}\nfunction f( {\n",
            ),
            ("main.mjs", NEW_A),
        ],
        &["A class_unproved"],
    );
}

// --- known limits, pinned ---

#[test]
fn known_limit_export_list_at_the_end_of_the_file() {
    refused(
        &[
            ("a.mjs", "class A {\n  constructor() {}\n}\nexport { A };\n"),
            ("main.mjs", NEW_A),
        ],
        &["A export_unproved"],
    );
}

#[test]
fn known_limit_a_re_export() {
    refused(
        &[
            ("real.mjs", "export class A {\n  constructor() {}\n}\n"),
            ("a.mjs", "export { A } from './real.mjs';\n"),
            ("main.mjs", NEW_A),
        ],
        &["A export_unproved"],
    );
}

#[test]
fn known_limit_a_constructor_named_by_a_string() {
    refused(
        &[(
            "main.mjs",
            "class A {\n  'constructor'() {}\n}\nfunction direct() { return new A(); }\n",
        )],
        &["A no_own_constructor"],
    );
}

/// Truth: a declaration file leaves no code, so nothing calls the constructor.
#[test]
fn known_limit_the_heritage_of_a_class_in_a_declaration_file() {
    let s = session(&[
        ("impl.ts", "export class C { constructor() {} }\n"),
        (
            "app.d.ts",
            "import { C } from './impl';\nexport class D extends (new C(), C) {}\n",
        ),
    ]);
    let rows = links(&s);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert!(rows[0].contains("app.d.ts"), "{rows:?}");
}

/// Truth: `declare` is an expression of its own here and the constructor runs.
#[test]
fn known_limit_a_variable_named_declare_before_a_comment_with_a_line_break() {
    refused(
        &[(
            "main.ts",
            "class C { constructor() {} }\nconst declare = 0;\ndeclare /*\n*/ const x = new C();\nexport {};\n",
        )],
        &["C no_caller"],
    );
}

#[test]
fn a_graph_without_routes_links_the_same_file_only() {
    let dir = tempfile::tempdir().unwrap();
    let same = "import { Box } from './box.mjs';
class Here { constructor() {} }
function direct() { new Here(); return new Box(); }
";
    write_tree(dir.path(), &[BOX, ("main.mjs", same)]);
    let repo = load_repo(dir.path()).unwrap();
    let cg = prism::call_graph::CallGraph::build_with_scope_graph_inputs(&repo.files, None);
    let rows: Vec<String> = queries::call_site_dump(&cg)
        .into_iter()
        .filter(|r| r["record_kind"] == "js_constructor_site")
        .map(|r| {
            format!(
                "{} {}",
                r["callee_text"].as_str().unwrap(),
                r["refused"].as_str().unwrap_or("linked")
            )
        })
        .collect();
    assert_eq!(rows, ["Here linked", "Box module_unproved"]);
}
