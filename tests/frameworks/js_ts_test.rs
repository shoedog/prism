use prism::ast::ParsedFile;
use prism::frameworks;
use prism::languages::Language;

fn parse_js(source: &str) -> ParsedFile {
    ParsedFile::parse("app.js", source, Language::JavaScript).unwrap()
}

fn parse_ts(source: &str) -> ParsedFile {
    ParsedFile::parse("app.ts", source, Language::TypeScript).unwrap()
}

#[test]
fn test_detect_express_import() {
    let parsed = parse_js(
        r#"import express from "express";
const app = express();
"#,
    );
    assert_eq!(
        frameworks::detect_for(&parsed).map(|s| s.name),
        Some("express")
    );
}

#[test]
fn test_detect_fastify_require() {
    let parsed = parse_js(
        r#"const fastify = require("fastify");
const app = fastify();
"#,
    );
    assert_eq!(
        frameworks::detect_for(&parsed).map(|s| s.name),
        Some("fastify")
    );
}

#[test]
fn test_detect_koa_import() {
    let parsed = parse_js(
        r#"import Koa from "koa";
const app = new Koa();
"#,
    );
    assert_eq!(frameworks::detect_for(&parsed).map(|s| s.name), Some("koa"));
}

#[test]
fn test_detect_nestjs_import_takes_precedence() {
    let parsed = parse_ts(
        r#"import { Controller } from "@nestjs/common";
import express from "express";
"#,
    );
    assert_eq!(
        frameworks::detect_for(&parsed).map(|s| s.name),
        Some("nestjs")
    );
}

#[test]
fn test_no_js_framework_without_import() {
    let parsed = parse_js(
        r#"function handler(req, res) {
  res.send(req.query.q);
}
"#,
    );
    assert_eq!(frameworks::detect_for(&parsed).map(|s| s.name), None);
}

#[test]
fn comment_round1_require_module() {
    let parsed = parse_js("const express = require(/* c */ 'express');");
    let mut calls = Vec::new();
    prism::ast::tree_helpers::collect_calls_on_line(&parsed, 1, &mut calls);
    assert_eq!(
        frameworks::js_ts::call_classify::js_ts_require_call_module(&parsed, &calls[0]).as_deref(),
        Some("express")
    );
}

#[test]
fn comment_round1_express_path_slot() {
    use prism::framework_entries::express::{express_route_candidates, ExpressHandlerArg};
    let parsed = parse_js(
        "import express from 'express';\nconst app = express();\napp.get(/* c */ PATH, handler);",
    );
    let candidates = express_route_candidates(&parsed);
    assert!(
        matches!(&candidates[0].args[..], [ExpressHandlerArg::Identifier(name)] if name == "handler"),
        "expected only the handler, got {:?}",
        candidates[0].args
    );
}

#[test]
fn comment_round1_react_dependency_slot() {
    let parsed = parse_js("function Component(x) { useEffect(() => render(x), /* c */ [x]); }");
    let hooks =
        frameworks::js_ts::react_hooks::detect_hooks(&std::collections::BTreeMap::from([(
            "app.js".to_string(),
            parsed,
        )]));
    let deps = hooks["app.js"][0].deps.as_ref().unwrap();
    assert!(
        !deps.is_missing,
        "comment swallowed the dependency array: {deps:?}"
    );
    assert_eq!(deps.identifiers, [("x".to_string(), 1)]);
}
