//! The index of `new C()` (#892): what one graph build keeps, sorted, per site.

use super::*;
use crate::languages::Language;

fn graph(files: &[(&str, &str)]) -> CallGraph {
    let parsed = files
        .iter()
        .map(|(path, source)| {
            let language = Language::from_path(path).expect("language");
            let file = ParsedFile::parse(path, source, language).expect("parse");
            (path.to_string(), file)
        })
        .collect();
    CallGraph::build(&parsed)
}

#[test]
fn every_new_has_a_target_or_a_reason_in_file_and_byte_order() {
    let cg = graph(&[
        (
            "main.mjs",
            "import { B } from './b.mjs';\nfunction f() { new B(); new Error(); new x.y(); }\n",
        ),
        ("b.mjs", "export class B { constructor() {} }\nnew B();\n"),
    ]);
    let index = &cg.js_anonymous.constructors;
    let rows: Vec<_> = index
        .sites
        .iter()
        .map(|site| {
            let outcome = match &site.outcome {
                Ok(link) => format!("{} -> {}", link.caller.name, link.target.start_line),
                Err(reason) => reason.as_str().to_string(),
            };
            format!(
                "{}:{} {:?} {outcome}",
                site.file, site.line, site.class_name
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            "b.mjs:2 Some(\"B\") <anon@module> -> 1",
            "main.mjs:2 Some(\"B\") f -> 1",
            "main.mjs:2 Some(\"Error\") outside_name",
            "main.mjs:2 None not_a_plain_name",
        ]
    );
    assert_eq!(
        index.stats().expect("sites"),
        serde_json::json!({
            "sites": 4,
            "linked": 2,
            "refused": {"not_a_plain_name": 1, "outside_name": 1},
        })
    );
    for row in index.dump_rows() {
        assert_ne!(row["exact_target"].is_null(), row["refused"].is_null());
        assert_eq!(row["caller"].is_null(), row["exact_target"].is_null());
    }
}

#[test]
fn a_repository_without_new_has_no_statistics() {
    let cg = graph(&[("a.mjs", "function newer() {}\n"), ("b.py", "x = 1\n")]);
    assert!(cg.js_anonymous.constructors.sites.is_empty());
    assert!(cg.js_anonymous.constructors.stats().is_none());
}

#[test]
fn classic_script_runtime_rewrites_are_outside_binding_proof() {
    let defs = "class C { constructor() {} }\nfunction run() { return new C(); }\n";
    let cross_file = graph(&[
        ("defs.js", defs),
        ("patch.js", "class D { constructor() {} }\nC = D;\nrun();\n"),
    ]);
    let eval = format!("{defs}(0, eval)('C = class {{ constructor() {{}} }}');\nrun();\n");
    let indirect = graph(&[("defs.js", &eval)]);
    for cg in [&cross_file, &indirect] {
        let index = &cg.js_anonymous.constructors;
        assert_eq!(index.sites.len(), 1);
        let link = index.sites[0].outcome.as_ref().unwrap();
        assert_eq!(link.caller.name, "run");
        assert_eq!(
            (link.target.file.as_str(), link.target.start_line),
            ("defs.js", 1)
        );
    }
}

#[test]
fn commonjs_bracket_write_preserves_the_esm_class_fact() {
    let cg = graph(&[
        (
            "defs.ts",
            "declare const exports: Record<string, unknown>;\nexport class C { constructor() {} }\nclass D { constructor() {} }\nexports[\"C\"] = D;\n",
        ),
        ("main.ts", "import { C } from './defs';\nnew C();\n"),
    ]);
    let index = &cg.js_anonymous.constructors;
    assert_eq!(index.sites.len(), 1);
    let link = index.sites[0].outcome.as_ref().unwrap();
    assert_eq!(
        (link.target.file.as_str(), link.target.start_line),
        ("defs.ts", 2)
    );
}

#[test]
fn a_link_before_class_initialization_names_the_binding() {
    let cg = graph(&[("a.mjs", "new C();\nclass C { constructor() {} }\n")]);
    let index = &cg.js_anonymous.constructors;
    assert_eq!(index.sites.len(), 1);
    assert_eq!(index.sites[0].line, 1);
    let target = &index.sites[0].outcome.as_ref().unwrap().target;
    assert_eq!(
        (target.name.as_str(), target.start_line),
        ("constructor", 2)
    );
}

#[test]
fn invalid_instance_constructor_modifiers_refuse_links() {
    for file in ["a.js", "a.ts"] {
        for member in [
            "get constructor() {}",
            "set constructor(v) {}",
            "async constructor() {}",
            "*constructor() {}",
        ] {
            for other in ["", "constructor() {}"] {
                let source = format!("class C {{\n{member}\n{other}\n}}\nnew C();\n");
                let cg = graph(&[(file, &source)]);
                let index = &cg.js_anonymous.constructors;
                assert_eq!(index.sites.len(), 1, "{file}: {source}");
                assert_eq!(
                    index.sites[0].outcome,
                    Err(NewRefusal::NoOwnConstructor),
                    "{file}: {source}"
                );
            }
        }
    }
}

#[test]
fn a_removal_or_a_merge_drops_the_links() {
    let fresh = || graph(&[("b.mjs", "class B { constructor() {} }\nnew B();\n")]);
    let mut removed = fresh();
    assert_eq!(removed.js_anonymous.constructors.links().count(), 1);
    removed.js_anonymous.remove_files(&BTreeSet::new());
    assert!(removed.js_anonymous.constructors.sites.is_empty());
    let mut merged = fresh();
    merged.js_anonymous.merge(fresh().js_anonymous);
    assert!(merged.js_anonymous.constructors.sites.is_empty());
}
