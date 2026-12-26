//! The list of module candidates: what it holds, in which order, and when it cannot be used.

use super::module_candidates::{NodeRef, BUILDS};
use crate::ast::ParsedFile;
use crate::languages::Language;

fn parse(source: &str, language: Language) -> ParsedFile {
    ParsedFile::parse("app", source, language).unwrap()
}

/// Texts of the `import` statements and of the declarators that the list holds for a module.
fn candidates<'a>(parsed: &'a ParsedFile, module: &str) -> (Vec<&'a str>, Vec<&'a str>) {
    let (imports, declarators) = parsed
        .js_ts_module_candidates(module)
        .expect("the list is usable");
    let text = |nodes: Vec<tree_sitter::Node<'a>>| {
        nodes
            .into_iter()
            .map(|node| &parsed.source[node.byte_range()])
            .collect()
    };
    (text(imports), text(declarators))
}

const NONE: (Vec<&str>, Vec<&str>) = (Vec::new(), Vec::new());

#[test]
fn each_declarator_is_a_candidate_by_itself() {
    let parsed = parse(
        "const unused = 0, { get: g } = require(\"axios\"), k = require('got').post;\n\
         const p = (require(\"axios\")), q = (require(`axios`).get), r = load(\"axios\");\n",
        Language::JavaScript,
    );
    assert_eq!(
        candidates(&parsed, "axios"),
        (
            Vec::new(),
            vec![
                "{ get: g } = require(\"axios\")",
                "p = (require(\"axios\"))",
                "q = (require(`axios`).get)",
            ]
        )
    );
    assert_eq!(
        candidates(&parsed, "got"),
        (Vec::new(), vec!["k = require('got').post"])
    );
    assert_eq!(candidates(&parsed, "lodash"), NONE);
}

#[test]
fn candidates_keep_the_order_of_the_old_search() {
    let parsed = parse(
        "function f() {\n  const a = require(\"m\");\n}\n\
         import x from \"m\";\n\
         const b = require(\"m\");\n\
         if (c) {\n  const d = require(\"m\").y;\n}\n\
         import { z } from 'm';\n\
         import w from \"other\";\n\
         function g() {\n  import(\"m\");\n}\n",
        Language::JavaScript,
    );
    assert_eq!(
        candidates(&parsed, "m"),
        (
            vec!["import x from \"m\";", "import { z } from 'm';"],
            vec![
                "a = require(\"m\")",
                "b = require(\"m\")",
                "d = require(\"m\").y"
            ]
        )
    );
}

#[test]
fn import_only_program_finds_its_statement_again() {
    // The program and its one statement have the same byte range.
    for language in [Language::JavaScript, Language::TypeScript, Language::Tsx] {
        for source in [
            "import axios from \"axios\"",
            "import axios from \"axios\";\n",
        ] {
            let parsed = parse(source, language);
            let (imports, declarators) = parsed.js_ts_module_candidates("axios").unwrap();
            assert_eq!(imports.len(), 1, "{source:?}");
            assert_eq!(imports[0].kind(), "import_statement", "{source:?}");
            assert_eq!(
                Some(imports[0].id()),
                parsed.tree.root_node().named_child(0).map(|node| node.id())
            );
            assert!(declarators.is_empty());
        }
    }
}

#[test]
fn list_is_built_once_per_file() {
    let parsed = parse("const a = require(\"axios\");\n", Language::JavaScript);
    let before = BUILDS.with(|builds| builds.get());
    for question in 0..100 {
        let module = if question % 2 == 0 { "axios" } else { "got" };
        assert!(parsed.js_ts_module_candidates(module).is_some());
    }
    assert_eq!(BUILDS.with(|builds| builds.get()) - before, 1);
}

#[test]
fn changed_tree_makes_the_list_unusable() {
    let source = "const a = require(\"axios\");\n";
    let mut parsed = parse(source, Language::JavaScript);
    assert!(parsed.js_ts_module_candidates("axios").is_some());
    // The same text parsed again is still another tree, with other nodes.
    parsed.tree = parse(source, Language::JavaScript).tree;
    for module in ["axios", "got"] {
        assert!(parsed.js_ts_module_candidates(module).is_none(), "{module}");
    }
}

#[test]
fn a_clone_of_the_file_uses_the_same_list() {
    let parsed = parse("const a = require(\"axios\");\n", Language::JavaScript);
    assert_eq!(candidates(&parsed, "axios").1.len(), 1);
    let before = BUILDS.with(|builds| builds.get());
    let clone = parsed.clone();
    assert_eq!(candidates(&clone, "axios").1, ["a = require(\"axios\")"]);
    assert_eq!(BUILDS.with(|builds| builds.get()), before);
}

#[test]
fn a_range_that_does_not_lead_back_to_its_node_is_not_used() {
    let parsed = parse("const a = require(\"axios\");\n", Language::JavaScript);
    let root = parsed.tree.root_node();
    let declarator = root.named_child(0).unwrap().named_child(0).unwrap();
    let at = NodeRef::of(declarator);
    assert_eq!(at.find(root).map(|node| node.id()), Some(declarator.id()));

    let wrong_kind = NodeRef {
        kind: "import_statement",
        ..at
    };
    assert!(wrong_kind.find(root).is_none());
    let no_node = NodeRef {
        start_byte: at.start_byte + 1,
        ..at
    };
    assert!(no_node.find(root).is_none());
}

#[test]
fn import_equals_and_re_export_are_no_candidates() {
    for language in [Language::TypeScript, Language::Tsx] {
        let parsed = parse(
            "import ax = require(\"axios\");\n\
             export { get as g } from \"axios\";\n\
             export * from \"axios\";\n\
             async function f() {\n  const { get } = await import(\"axios\");\n}\n\
             let h;\nh = require(\"axios\");\n",
            language,
        );
        assert_eq!(candidates(&parsed, "axios"), NONE);
    }
}
