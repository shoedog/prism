// Java truth labeller (the syntactic rule behind truth.py for `.java` fixtures), #818 layer 1.
//
// javac's effectively-final rule makes every write to a local variable syntactic: a local can be written only by an assignment
// target, an update (`++`/`--`) operand, or its own declarator, and only in the method or lambda that declares it. Java has no
// address-of and no unevaluated operand, so only WRITE, READ and NONVAR occur. The rule, per `identifier` node of tree-sitter-java:
//   declarator name with a value, enhanced-for variable, resource, pattern variable -> WRITE (roles decl-name, decl-name-rangefor,
//                                                                                             decl-name-pattern)
//   declarator name without a value, parameter, catch parameter                      -> NONVAR (decl-name-noinit, param-name, decl-name-catch)
//   assignment `left`, update operand                                               -> WRITE (assign-target, update-*)
//   method name, field name, label, scoped-name part, name that no declaration spells -> NONVAR (a type or package name)
//   any other identifier that a declaration spells                                  -> READ, role by position
// String, text-block and character literals and comments are emitted as range-only NONVAR entries.
//
// Usage: truth_java FILE   (one JSON object per line; truth.py adds line numbers)
use prism::ast::ParsedFile;
use prism::languages::Language;
use std::collections::BTreeSet;
use std::{env, fs};
use tree_sitter::Node;

fn esc(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn text<'a>(n: Node, src: &'a str) -> &'a str {
    &src[n.start_byte()..n.end_byte()]
}

fn field_of(n: Node) -> String {
    let p = match n.parent() {
        Some(p) => p,
        None => return String::new(),
    };
    let mut c = p.walk();
    for (i, ch) in p.children(&mut c).enumerate() {
        if ch.id() == n.id() {
            return p.field_name_for_child(i as u32).unwrap_or("").to_string();
        }
    }
    String::new()
}

fn declared_names(root: Node, src: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut stack = vec![root];
    while let Some(n) = stack.pop() {
        let k = n.kind();
        let name_field = matches!(k, "variable_declarator" | "formal_parameter" | "spread_parameter" | "catch_formal_parameter" | "enhanced_for_statement" | "resource" | "instanceof_expression");
        if name_field {
            if let Some(nm) = n.child_by_field_name("name") {
                out.insert(text(nm, src).to_string());
            }
        }
        if matches!(k, "type_pattern" | "record_pattern_component") {
            let mut c = n.walk();
            for ch in n.children(&mut c) {
                if ch.kind() == "identifier" {
                    out.insert(text(ch, src).to_string());
                }
            }
        }
        if k == "inferred_parameters" {
            let mut c = n.walk();
            for ch in n.children(&mut c) {
                if ch.kind() == "identifier" {
                    out.insert(text(ch, src).to_string());
                }
            }
        }
        if k == "lambda_expression" {
            if let Some(p) = n.child_by_field_name("parameters") {
                if p.kind() == "identifier" {
                    out.insert(text(p, src).to_string());
                }
            }
        }
        let mut c = n.walk();
        for ch in n.children(&mut c) {
            stack.push(ch);
        }
    }
    out
}

struct Emit {
    lines: Vec<String>,
}

impl Emit {
    fn occ(&mut self, n: Node, src: &str, label: &str, role: &str, rule: &str, extra: &str) {
        // Assertion condition and detail expressions run only with assertions enabled.
        // Stop at callable/class boundaries: a lambda body inside an assertion has
        // its own execution context, even though its creation is conditional.
        let assertion = label == "WRITE" && ancestors(n).iter()
            .take_while(|a| !matches!(a.kind(), "lambda_expression" | "method_declaration" | "constructor_declaration" | "class_body"))
            .any(|a| a.kind() == "assert_statement");
        let sub = if assertion { ",\"sub\":\"assert-conditional\"" } else { "" };
        self.lines.push(format!(
            "{{\"start\":{},\"end\":{},\"text\":{},\"label\":\"{}\",\"role\":\"{}\",\"basis\":\"java-rule:{}\"{}{}}}",
            n.start_byte(), n.end_byte(), esc(text(n, src)), label, role, rule, extra, sub
        ));
    }
}

fn ancestors<'a>(n: Node<'a>) -> Vec<Node<'a>> {
    let mut v = vec![];
    let mut cur = n.parent();
    while let Some(p) = cur {
        v.push(p);
        cur = p.parent();
    }
    v
}

fn in_subtree(anc: Node, n: Node, field: &str) -> bool {
    anc.child_by_field_name(field).map(|f| f.start_byte() <= n.start_byte() && n.end_byte() <= f.end_byte()).unwrap_or(false)
}

/// The token lies in the value of a variable declarator (a lambda or anonymous class inside an initialiser).
fn in_initializer(n: Node) -> bool {
    ancestors(n).iter().any(|a| a.kind() == "variable_declarator" && in_subtree(*a, n, "value"))
}

/// Resolve the specific field-vs-captured-local ambiguity at an anonymous class.
/// A nearer local/parameter wins; a field is visible throughout its class body.
fn anonymous_field(n: Node, src: &str) -> bool {
    let name = text(n, src);
    for scope in ancestors(n) {
        if matches!(scope.kind(), "block" | "constructor_body" | "for_statement") {
            let mut c = scope.walk();
            for stmt in scope.named_children(&mut c) {
                if stmt.start_byte() > n.start_byte() { break; }
                if stmt.kind() == "local_variable_declaration" {
                    let mut dc = stmt.walk();
                    if stmt.named_children(&mut dc).any(|d| d.kind() == "variable_declarator" &&
                        d.child_by_field_name("name").map(|nm| nm.start_byte() <= n.start_byte() && text(nm, src) == name).unwrap_or(false)) { return false; }
                }
            }
        }
        if scope.kind() == "enhanced_for_statement" && in_subtree(scope, n, "body") &&
            scope.child_by_field_name("name").map(|nm| text(nm, src) == name).unwrap_or(false) { return false; }
        if scope.kind() == "catch_clause" {
            let mut c = scope.walk();
            if scope.named_children(&mut c).filter(|p| p.kind() == "catch_formal_parameter")
                .any(|p| p.child_by_field_name("name").map(|nm| text(nm, src) == name).unwrap_or(false)) { return false; }
        }
        if matches!(scope.kind(), "method_declaration" | "constructor_declaration" | "lambda_expression") {
            if let Some(params) = scope.child_by_field_name("parameters") {
                if params.kind() == "identifier" && text(params, src) == name { return false; }
                let mut c = params.walk();
                if params.named_children(&mut c).any(|p| p.child_by_field_name("name")
                    .map(|nm| text(nm, src) == name).unwrap_or(p.kind() == "identifier" && text(p, src) == name)) { return false; }
            }
        }
        if scope.kind() == "class_body" {
            let mut c = scope.walk();
            for field in scope.named_children(&mut c).filter(|f| f.kind() == "field_declaration") {
                let mut dc = field.walk();
                if field.named_children(&mut dc).any(|d| d.kind() == "variable_declarator" &&
                    d.child_by_field_name("name").map(|nm| text(nm, src) == name).unwrap_or(false)) {
                    return scope.parent().map(|p| p.kind() == "object_creation_expression").unwrap_or(false);
                }
            }
        }
    }
    false
}

fn classify_read(n: Node, src: &str, vars: &BTreeSet<String>, emit: &mut Emit) {
    let anc = ancestors(n);
    let mut in_lambda = false;
    let mut in_lhs: Option<Node> = None;
    let mut in_init: Option<Node> = None;
    let mut path_kinds: Vec<String> = vec![];
    for a in &anc {
        let k = a.kind();
        if k == "lambda_expression" && in_subtree(*a, n, "body") {
            in_lambda = true;
            break;
        }
        if matches!(k, "method_declaration" | "constructor_declaration" | "class_body") {
            break;
        }
        if k == "assignment_expression" && in_subtree(*a, n, "left") {
            in_lhs = Some(*a);
            break;
        }
        if k == "variable_declarator" && in_subtree(*a, n, "value") {
            in_init = Some(*a);
            break;
        }
        path_kinds.push(k.to_string());
    }
    let parent = n.parent().unwrap();
    let pk = parent.kind();
    let fld = field_of(n);
    let mut role = "expr-operand".to_string();
    if let Some(lhs) = in_lhs {
        let left = lhs.child_by_field_name("left").unwrap();
        role = match left.kind() {
            "array_access" if pk == "array_access" && fld == "array" => "subscript-store-base",
            "array_access" => "subscript-store-index",
            "method_invocation" => if fld == "object" { "target-callee" } else { "target-call-arg" },
            _ => "store-operand",
        }
        .to_string();
    } else if in_init.is_some() {
        let has = |s: &str| path_kinds.iter().any(|k| k == s);
        role = if has("field_access") || has("array_access") {
            "init-member-subscript"
        } else if has("array_initializer") {
            "init-list-element"
        } else if has("object_creation_expression") && has("argument_list") {
            "init-ctor-arg"
        } else if has("method_invocation") {
            if pk == "method_invocation" && fld == "object" { "init-callee" } else { "init-call-arg" }
        } else if has("method_reference") {
            "init-capture-operand"
        } else {
            "init-value"
        }
        .to_string();
    } else if pk == "assignment_expression" && fld == "right" {
        role = "rhs-value".to_string();
    } else if matches!(pk, "argument_list") {
        role = "call-arg".to_string();
    }
    if in_lambda {
        role = format!("{}", if role == "expr-operand" { "lambda-body-read" } else { role.as_str() });
    }
    let extra = if in_lambda { ",\"in_lambda\":true" } else { "" };
    emit.occ(n, src, "READ", &role, "identifier-read", extra);
}

fn visit_identifier(n: Node, src: &str, vars: &BTreeSet<String>, emit: &mut Emit) {
    let parent = match n.parent() {
        Some(p) => p,
        None => return,
    };
    let pk = parent.kind();
    let fld = field_of(n);
    let name = text(n, src);
    let is_var = vars.contains(name);
    // declarations
    match (pk, fld.as_str()) {
        ("variable_declarator", "name") => {
            let has_value = parent.child_by_field_name("value").is_some();
            let gp = parent.parent().map(|g| g.kind()).unwrap_or("");
            if has_value {
                emit.occ(n, src, "WRITE", "decl-name", "declarator-with-value", "");
            } else {
                let first = gp != "" && parent.parent().and_then(|g| g.child_by_field_name("declarator")).map(|d| d.id() == parent.id()).unwrap_or(true);
                let role = if first { "decl-name-noinit" } else { "decl-name-noinit-later" };
                emit.occ(n, src, "NONVAR", role, "declarator-without-value", "");
            }
            return;
        }
        ("enhanced_for_statement", "name") => return emit.occ(n, src, "WRITE", "decl-name-rangefor", "enhanced-for-variable", ""),
        ("resource", "name") => return emit.occ(n, src, "WRITE", "decl-name", "resource", ""),
        ("formal_parameter", "name") | ("spread_parameter", "name") => {
            let role = if in_initializer(n) { "nested-callable-param-name" } else { "param-name" };
            return emit.occ(n, src, "NONVAR", role, "parameter", "");
        }
        ("catch_formal_parameter", "name") => return emit.occ(n, src, "NONVAR", "decl-name-catch", "catch-parameter", ""),
        ("instanceof_expression", "name") => return emit.occ(n, src, "WRITE", "decl-name-pattern", "pattern-variable", ""),
        ("type_pattern", _) | ("record_pattern_component", _) => return emit.occ(n, src, "WRITE", "decl-name-pattern", "pattern-variable", ""),
        ("inferred_parameters", _) | ("lambda_expression", "parameters") => {
            let role = if in_initializer(n) { "nested-callable-param-name" } else { "param-name" };
            return emit.occ(n, src, "NONVAR", role, "lambda-parameter", "");
        }
        _ => {}
    }
    // names that are not variables
    match (pk, fld.as_str()) {
        ("method_invocation", "name") => return emit.occ(n, src, "NONVAR", "callee", "method-name", ""),
        ("field_access", "field") => return emit.occ(n, src, "NONVAR", "member-name", "field-name", ""),
        ("method_declaration", "name") | ("class_declaration", "name") | ("constructor_declaration", "name") | ("interface_declaration", "name") | ("enum_declaration", "name") | ("record_declaration", "name") => {
            return emit.occ(n, src, "NONVAR", "other-name", "declaration-name", "")
        }
        ("labeled_statement", _) | ("break_statement", _) | ("continue_statement", _) | ("scoped_identifier", _) | ("annotation", _) | ("marker_annotation", _) | ("enum_constant", _) => {
            return emit.occ(n, src, "NONVAR", "other-name", "label-or-qualified-name", "")
        }
        ("method_reference", _) => {
            // `o::m`: the first child is the receiver, the last the method
            let mut c = parent.walk();
            let first = parent.children(&mut c).next().map(|f| f.id());
            if first != Some(n.id()) {
                return emit.occ(n, src, "NONVAR", "callee", "method-reference-name", "");
            }
        }
        _ => {}
    }
    if !is_var {
        return emit.occ(n, src, "NONVAR", "other-name", "type-or-package-name", "");
    }
    if anonymous_field(n, src) {
        return emit.occ(n, src, "NONVAR", "member-name", "anonymous-class-field", "");
    }
    // writes
    let mut target = n;
    while let Some(p) = target.parent() {
        if p.kind() != "parenthesized_expression" { break; }
        target = p;
    }
    let target_parent = target.parent().unwrap();
    if target_parent.kind() == "assignment_expression" && field_of(target) == "left" {
        let in_init = ancestors(n).iter().any(|a| a.kind() == "variable_declarator" && in_subtree(*a, n, "value"));
        let role = if in_init { "assign-nested-init" } else { "assign-target" };
        return emit.occ(n, src, "WRITE", role, "assignment-target", "");
    }
    if target_parent.kind() == "update_expression" {
        let anc = ancestors(target);
        let gp = anc.get(1).map(|g| g.kind()).unwrap_or("");
        let in_init = anc.iter().any(|a| a.kind() == "variable_declarator" && in_subtree(*a, n, "value"));
        let role = if matches!(gp, "expression_statement" | "for_statement") && !in_init { "update-standalone" } else if in_init { "update-nested-init" } else { "update-nested-expr" };
        return emit.occ(n, src, "WRITE", role, "update-operand", "");
    }
    classify_read(n, src, vars, emit);
}

/// The installed Java grammar excludes parenthesized assignment LHSs and may
/// recover `(o) = 3` as ERROR/inferred_parameters. Reparse a byte-preserving
/// clone with only redundant target parentheses blanked. Actual lambda parameter
/// lists (`->`) and parenthesized value expressions do not qualify.
fn assignment_parse_source(src: &str, root: Node) -> String {
    fn bare_identifier(n: Node) -> bool {
        if n.kind() == "identifier" { return true; }
        if !matches!(n.kind(), "parenthesized_expression" | "inferred_parameters") { return false; }
        let mut c = n.walk();
        let named: Vec<_> = n.named_children(&mut c).collect();
        named.len() == 1 && bare_identifier(named[0])
    }
    let mut bytes = src.as_bytes().to_vec();
    let mut stack = vec![root];
    while let Some(n) = stack.pop() {
        if matches!(n.kind(), "parenthesized_expression" | "inferred_parameters") && bare_identifier(n) {
            let tail = src[n.end_byte()..].trim_start();
            let assignment = (tail.starts_with('=') && !tail.starts_with("==") && !tail.starts_with("=>")) ||
                ["+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "<<=", ">>=", ">>>="].iter().any(|op| tail.starts_with(op));
            if assignment {
                for b in &mut bytes[n.start_byte()..n.end_byte()] {
                    if matches!(*b, b'(' | b')') { *b = b' '; }
                }
            }
        }
        let mut c = n.walk();
        stack.extend(n.named_children(&mut c));
    }
    String::from_utf8(bytes).unwrap()
}

fn main() {
    let path = env::args().nth(1).expect("usage: truth_java FILE");
    let src = fs::read_to_string(&path).unwrap();
    let parsed = ParsedFile::parse(&path, &src, Language::Java).unwrap();
    let parse_src = assignment_parse_source(&src, parsed.tree.root_node());
    let parsed = if parse_src != src { ParsedFile::parse(&path, &parse_src, Language::Java).unwrap() } else { parsed };
    let root = parsed.tree.root_node();
    let mode = env::args().nth(2).unwrap_or_default();
    if mode == "--strict" || mode == "--geometry" {
        assert!(!root.has_error(), "partial Java syntax tree refused");
        println!("{{\"oracle\":\"java-syntax-v1\",\"complete\":true}}");
    }
    let vars = declared_names(root, &src);
    let mut emit = Emit { lines: vec![] };
    let mut stack = vec![root];
    while let Some(n) = stack.pop() {
        match n.kind() {
            "identifier" if mode == "--geometry" => emit.lines.push(format!("{{\"start\":{},\"end\":{}}}", n.start_byte(), n.end_byte())),
            "identifier" => visit_identifier(n, &src, &vars, &mut emit),
            "string_literal" | "character_literal" | "text_block" => {
                if mode == "--geometry" { continue; }
                emit.lines.push(format!("{{\"start\":{},\"end\":{},\"text\":{},\"label\":\"NONVAR\",\"role\":\"literal\",\"basis\":\"literal\",\"range_only\":true}}", n.start_byte(), n.end_byte(), esc(&text(n, &src).chars().take(40).collect::<String>())));
                continue;
            }
            "line_comment" | "block_comment" => {
                if mode == "--geometry" { continue; }
                emit.lines.push(format!("{{\"start\":{},\"end\":{},\"text\":{},\"label\":\"NONVAR\",\"role\":\"comment\",\"basis\":\"comment\",\"range_only\":true}}", n.start_byte(), n.end_byte(), esc(&text(n, &src).chars().take(40).collect::<String>())));
                continue;
            }
            _ => {}
        }
        let mut c = n.walk();
        for ch in n.children(&mut c) {
            stack.push(ch);
        }
    }
    for l in emit.lines {
        println!("{}", l);
    }
}
