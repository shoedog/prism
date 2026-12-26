//! `new C()` in JS/TS as a link for `nav callers` / `nav callees` (#892): one Exact link
//! from the function that holds the site to the class's own `constructor`. Programs marked
//! (N) were run with Node; each calls its entry point. Refusals are in
//! `js_constructor_refusal_test.rs`, module views and cache builds in
//! `js_constructor_view_test.rs`.

use crate::js_constructor_support::*;
use prism::navigation::queries;

// --- one link ---

#[test]
fn a_named_import_links_the_function_to_the_constructor() {
    let s = session(FIRST_FILES);
    assert_eq!(
        links(&s),
        vec![link(
            FIRST,
            "new Box('x')",
            0,
            "main.mjs:direct@3",
            "Box",
            "box.mjs:constructor@2"
        )]
    );
    assert_eq!(dump(&s), ["Box linked"]);
    check_counts(&s);
    let callers = queries::callers(&s, Some("constructor"), Some("box.mjs"), None, 1).unwrap();
    assert_eq!(callers.items.len(), 1);
    let callees = queries::callees(&s, Some("direct"), Some("main.mjs"), None, 1).unwrap();
    assert_eq!(callees.items.len(), 2, "probe and the constructor");
}

const DEFAULT_BOX: (&str, &str) = (
    "box.mjs",
    "export default class Box {\n  constructor(v) { console.log(v); }\n}\n",
);
/// (N) prints undefined.
const DEFAULT_MAIN: &str = "import Named from './box.mjs';
function probe(b) { return b; }
function direct() { return probe(new Named); }
direct();
";

#[test]
fn a_default_import_under_another_name_links() {
    let s = session(&[DEFAULT_BOX, ("main.mjs", DEFAULT_MAIN)]);
    assert_eq!(
        links(&s),
        vec![link(
            DEFAULT_MAIN,
            "new Named",
            0,
            "main.mjs:direct@3",
            "Named",
            "box.mjs:constructor@2"
        )]
    );
    check_counts(&s);
}

/// (N) prints above, then static.
const SAME_FILE: &str = "function probe(b) { return b; }
function direct() { return probe(new Box('above')); }
class Box {
  constructor(v) { console.log(v); }
  static make() { return probe(new Box('static')); }
}
direct();
Box.make();
";

#[test]
fn a_class_of_the_same_file_links_above_its_declaration_and_in_its_static_method() {
    let s = session(&[("main.mjs", SAME_FILE)]);
    let target = "main.mjs:constructor@4";
    assert_eq!(
        links(&s),
        sorted(vec![
            link(
                SAME_FILE,
                "new Box('above')",
                0,
                "main.mjs:direct@2",
                "Box",
                target
            ),
            link(
                SAME_FILE,
                "new Box('static')",
                0,
                "main.mjs:make@5",
                "Box",
                target
            ),
        ])
    );
    check_counts(&s);
}

/// (N) prints a.
const ARROW: &str = "import { Box } from './box.mjs';
function probe(b) { return b; }
function direct() { return ['a'].map((x) => probe(new Box(x))); }
direct();
";

#[test]
fn an_arrow_without_a_class_around_it_is_the_caller() {
    let s = session(&[BOX, ("main.mjs", ARROW)]);
    assert_eq!(
        links(&s),
        vec![link(
            ARROW,
            "new Box(x)",
            0,
            "main.mjs:<anon@3:38>@3",
            "Box",
            "box.mjs:constructor@2"
        )]
    );
    check_counts(&s);
}

/// (N) prints m.
const METHOD_CALLBACK: &str = "import { Box } from './box.mjs';
function probe(b) { return b; }
class Maker {
  make(xs) { return xs.map((x) => probe(new Box(x))); }
}
function direct() { return new Maker().make(['m']); }
direct();
";

#[test]
fn a_callback_inside_a_method_belongs_to_the_method() {
    let s = session(&[BOX, ("main.mjs", METHOD_CALLBACK)]);
    assert_eq!(
        links(&s),
        vec![link(
            METHOD_CALLBACK,
            "new Box(x)",
            0,
            "main.mjs:make@4",
            "Box",
            "box.mjs:constructor@2"
        )]
    );
    // `Maker` has no constructor of its own.
    assert_eq!(dump(&s), ["Box linked", "Maker no_own_constructor"]);
    check_counts(&s);
}

/// (N) prints m.
const MODULE_LEVEL: &str = "import { Box } from './box.mjs';
new Box('m');
";

#[test]
fn a_site_outside_every_callable_belongs_to_the_module() {
    let s = session(&[BOX, ("main.mjs", MODULE_LEVEL)]);
    assert_eq!(
        links(&s),
        vec![link(
            MODULE_LEVEL,
            "new Box('m')",
            0,
            "main.mjs:<anon@module>@1",
            "Box",
            "box.mjs:constructor@2"
        )]
    );
    check_counts(&s);
}

/// (N) prints d.
const DEFAULT_PARAMETER: &str = "import { Box } from './box.mjs';
function probe(b) { return b; }
const direct = (m = probe(new Box('d'))) => m;
direct();
";

#[test]
fn a_parameter_default_belongs_to_its_function() {
    let s = session(&[BOX, ("main.mjs", DEFAULT_PARAMETER)]);
    assert_eq!(
        links(&s),
        vec![link(
            DEFAULT_PARAMETER,
            "new Box('d')",
            0,
            "main.mjs:direct@3",
            "Box",
            "box.mjs:constructor@2"
        )]
    );
    check_counts(&s);
}

/// (N) prints b.
const TWO_BOXES: &str = "import { Box } from './b.mjs';
function probe(b) { return b; }
function direct() { return probe(new Box()); }
direct();
";

#[test]
fn only_the_imported_one_of_two_classes_with_one_name_is_linked() {
    let s = session(&[
        (
            "a.mjs",
            "export class Box {\n  constructor() { console.log('a'); }\n}\n",
        ),
        (
            "b.mjs",
            "export class Box {\n  constructor() { console.log('b'); }\n}\n",
        ),
        ("main.mjs", TWO_BOXES),
    ]);
    assert_eq!(
        links(&s),
        vec![link(
            TWO_BOXES,
            "new Box()",
            0,
            "main.mjs:direct@3",
            "Box",
            "b.mjs:constructor@2"
        )]
    );
    check_counts(&s);
}

#[test]
fn a_js_specifier_with_only_a_ts_file_links() {
    let main = "import { Box } from './box.js';
function probe(b: unknown) { return b; }
function direct() { return probe(new Box()); }
direct();
";
    let s = session(&[
        ("box.ts", "export class Box {\n  constructor() {}\n}\n"),
        ("main.ts", main),
    ]);
    assert_eq!(
        links(&s),
        vec![link(
            main,
            "new Box()",
            0,
            "main.ts:direct@3",
            "Box",
            "box.ts:constructor@2"
        )]
    );
    check_counts(&s);
}

#[test]
fn overload_signatures_before_the_constructor_do_not_count() {
    let main = "import { Box } from './box';
function probe(b: unknown) { return b; }
function direct() { return probe(new Box<string>('x')); }
direct();
";
    let s = session(&[
        (
            "box.ts",
            "export class Box<T> {
  constructor(v: string);
  constructor(v: number);
  constructor(v: any) { console.log(v); }
}
",
        ),
        ("main.ts", main),
    ]);
    assert_eq!(
        links(&s),
        vec![link(
            main,
            "new Box<string>('x')",
            0,
            "main.ts:direct@3",
            "Box",
            "box.ts:constructor@4"
        )]
    );
    check_counts(&s);
}

#[test]
fn tsx_links() {
    let main = "import { Box } from './box';
function probe(b: unknown) { return b; }
export function View() {
  probe(new Box());
  return <div />;
}
";
    let s = session(&[
        ("box.tsx", "export class Box {\n  constructor() {}\n}\n"),
        ("main.tsx", main),
    ]);
    assert_eq!(
        links(&s),
        vec![link(
            main,
            "new Box()",
            0,
            "main.tsx:View@3",
            "Box",
            "box.tsx:constructor@2"
        )]
    );
    check_counts(&s);
}

/// (N) prints x: the static method named `constructor` is not the constructor.
const TWO_CONSTRUCTORS: &str = "export class Box {
  static constructor() { console.log('static'); }
  constructor(v) { console.log(v); }
}
";

#[test]
fn a_static_method_named_constructor_on_its_own_line_is_not_it() {
    let s = session(&[("box.mjs", TWO_CONSTRUCTORS), ("main.mjs", FIRST)]);
    assert_eq!(
        links(&s),
        vec![link(
            FIRST,
            "new Box('x')",
            0,
            "main.mjs:direct@3",
            "Box",
            "box.mjs:constructor@3"
        )]
    );
    check_counts(&s);
}

/// The ordinary `probe` rows of the programs above; the same before and after.
#[test]
fn the_ordinary_rows_of_the_same_callers_are_unchanged() {
    let programs: [(Files, &[&str]); 6] = [
        (
            FIRST_FILES,
            &[
                "in main.mjs:direct@3 -> main.mjs:probe@2 L3 local_def",
                "out main.mjs:direct@3 -> main.mjs:probe@2 L3 local_def",
            ],
        ),
        (
            &[DEFAULT_BOX, ("main.mjs", DEFAULT_MAIN)],
            &[
                "in main.mjs:direct@3 -> main.mjs:probe@2 L3 local_def",
                "out main.mjs:direct@3 -> main.mjs:probe@2 L3 local_def",
            ],
        ),
        (
            &[("main.mjs", SAME_FILE)],
            &[
                "in main.mjs:direct@2 -> main.mjs:probe@1 L2 local_def",
                "in main.mjs:make@5 -> main.mjs:probe@1 L5 local_def",
                "out main.mjs:direct@2 -> main.mjs:probe@1 L2 local_def",
                "out main.mjs:make@5 -> main.mjs:probe@1 L5 local_def",
            ],
        ),
        (
            &[BOX, ("main.mjs", ARROW)],
            &[
                "in main.mjs:<anon@3:38>@3 -> main.mjs:probe@2 L3 local_def",
                "out main.mjs:<anon@3:38>@3 -> main.mjs:probe@2 L3 local_def",
            ],
        ),
        (
            &[BOX, ("main.mjs", METHOD_CALLBACK)],
            &[
                "in main.mjs:make@4 -> main.mjs:probe@2 L4 local_def",
                "out main.mjs:make@4 -> main.mjs:probe@2 L4 local_def",
            ],
        ),
        (
            &[BOX, ("main.mjs", DEFAULT_PARAMETER)],
            &[
                "in main.mjs:direct@3 -> main.mjs:probe@2 L3 local_def",
                "out main.mjs:direct@3 -> main.mjs:probe@2 L3 local_def",
            ],
        ),
    ];
    for (files, expected) in programs {
        assert_eq!(probe_rows(&session(files)), expected, "{files:?}");
    }
}
