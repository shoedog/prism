use prism::{ast::ParsedFile, data_flow::DataFlowGraph, languages::Language};
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

const DIALECTS: [(&str, Language); 2] = [
    ("test.ts", Language::TypeScript),
    ("test.tsx", Language::Tsx),
];

fn nodes(root: Node<'_>) -> Vec<Node<'_>> {
    let mut found = vec![root];
    let mut next = 0;
    while let Some(node) = found.get(next).copied() {
        found.extend(node.named_children(&mut node.walk()));
        next += 1;
    }
    found
}

fn text<'a>(node: Node<'_>, source: &'a str) -> &'a str {
    &source[node.byte_range()]
}

#[test]
fn tagged_type_arguments_have_call_fields() {
    for (path, language) in DIALECTS {
        for (source, tags, parent) in [
            (
                "const Box = styled.div<{ isError?: boolean }>`display: flex;`;",
                &["styled.div"][..],
                "variable_declarator",
            ),
            (
                "const Title = styled(Base)<Props>`color: red;`;",
                &["styled(Base)"],
                "variable_declarator",
            ),
            ("a < b > `x`;", &["a"], "expression_statement"),
            ("a.b<T>`x`;", &["a.b"], "expression_statement"),
            ("f(x)<A, B>`x`;", &["f(x)"], "expression_statement"),
            ("f().a(x).b<T>`x`;", &["f().a(x).b"], "expression_statement"),
            (
                "tag<Styled<Theme<A>>>`x`;",
                &["tag"],
                "expression_statement",
            ),
            ("tag<A & B>`x`;", &["tag"], "expression_statement"),
            ("tag<A | B>`x`;", &["tag"], "expression_statement"),
            ("tag<T[]>`x`;", &["tag"], "expression_statement"),
            ("tag<typeof x>`x`;", &["tag"], "expression_statement"),
            (
                "tag<{ a: string; b?: () => void }>`x`;",
                &["tag"],
                "expression_statement",
            ),
            ("tag<\n  T,\n  U\n>\n`x`;", &["tag"], "expression_statement"),
            (
                "tag<T> /* comment */ `x`;",
                &["tag"],
                "expression_statement",
            ),
            ("use(tag<T>`x`);", &["tag"], "arguments"),
            (
                "async function f() { await tag<T>`x`; }",
                &["tag"],
                "await_expression",
            ),
            (
                "function f() { return tag<T>`x`; }",
                &["tag"],
                "return_statement",
            ),
            ("const f = () => tag<T>`x`;", &["tag"], "arrow_function"),
            (
                "class Foo { field = tag<T>`x`; }",
                &["tag"],
                "public_field_definition",
            ),
            (
                "first<T>`x`;\nsecond<U>`y`;",
                &["first", "second"],
                "expression_statement",
            ),
            ("tag<T>`x``y`;", &["tag"], "call_expression"),
        ] {
            let parsed = ParsedFile::parse(path, source, language).unwrap();
            let root = parsed.tree.root_node();
            assert!(!root.has_error(), "{path}: {source}\n{}", root.to_sexp());
            let calls: Vec<_> = nodes(root)
                .into_iter()
                .filter(|node| {
                    node.kind() == "call_expression"
                        && node
                            .child_by_field_name("arguments")
                            .is_some_and(|n| n.kind() == "template_string")
                        && node.child_by_field_name("type_arguments").is_some()
                })
                .collect();
            assert_eq!(
                calls.len(),
                tags.len(),
                "{path}: {source}\n{}",
                root.to_sexp()
            );
            for (call, tag) in calls.into_iter().zip(tags) {
                assert_eq!(
                    text(call.child_by_field_name("function").unwrap(), source),
                    *tag
                );
                assert_eq!(call.parent().unwrap().kind(), parent);
                assert_eq!(
                    call.child_by_field_name("type_arguments").unwrap().kind(),
                    "type_arguments"
                );
            }
        }
    }
}

#[test]
fn tagged_type_arguments_keep_other_expression_shapes() {
    for (path, language) in DIALECTS {
        for (source, value, kind, children) in [
            (
                "a < b;",
                "a < b",
                "binary_expression",
                &["identifier", "identifier"][..],
            ),
            (
                "a < b > c;",
                "a < b > c",
                "binary_expression",
                &["binary_expression", "identifier"],
            ),
            (
                "a < b > (c);",
                "a < b > (c)",
                "call_expression",
                &["identifier", "type_arguments", "arguments"],
            ),
            (
                "f<T>(x);",
                "f<T>(x)",
                "call_expression",
                &["identifier", "type_arguments", "arguments"],
            ),
            (
                "x = a < b ? `t` : c;",
                "a < b ? `t` : c",
                "ternary_expression",
                &["binary_expression", "template_string", "identifier"],
            ),
            (
                "a > `x`;",
                "a > `x`",
                "binary_expression",
                &["identifier", "template_string"],
            ),
            (
                "a < b && c > `x`;",
                "a < b && c > `x`",
                "binary_expression",
                &["binary_expression", "binary_expression"],
            ),
            (
                "a < b || c > `x`;",
                "a < b || c > `x`",
                "binary_expression",
                &["binary_expression", "binary_expression"],
            ),
            (
                "a < b + c > `x`;",
                "a < b + c > `x`",
                "binary_expression",
                &["binary_expression", "template_string"],
            ),
            (
                "styled.div`..`;",
                "styled.div`..`",
                "call_expression",
                &["member_expression", "template_string"],
            ),
            (
                "const g = f<T>;",
                "f<T>",
                "instantiation_expression",
                &["identifier", "type_arguments"],
            ),
            (
                "async function run() { await f<T>(x); }",
                "await f<T>(x)",
                "await_expression",
                &["call_expression"],
            ),
            (
                "new C<T>();",
                "new C<T>()",
                "new_expression",
                &["identifier", "type_arguments", "arguments"],
            ),
            (
                "class C extends Base<T> {}",
                "extends Base<T>",
                "extends_clause",
                &["identifier", "type_arguments"],
            ),
            (
                "const arrow = <T,>(x: T) => x;",
                "<T,>(x: T) => x",
                "arrow_function",
                &["type_parameters", "formal_parameters", "identifier"],
            ),
            (
                "const jsx = <A<T> />;",
                "<A<T> />",
                "jsx_self_closing_element",
                &["identifier", "type_arguments"],
            ),
        ] {
            if language == Language::TypeScript && kind == "jsx_self_closing_element" {
                continue;
            }
            let parsed = ParsedFile::parse(path, source, language).unwrap();
            let root = parsed.tree.root_node();
            assert!(!root.has_error(), "{path}: {source}\n{}", root.to_sexp());
            let node = nodes(root)
                .into_iter()
                .find(|node| node.kind() == kind && text(*node, source) == value)
                .unwrap_or_else(|| panic!("{path}: {source}\n{}", root.to_sexp()));
            let actual: Vec<_> = node
                .named_children(&mut node.walk())
                .map(|n| n.kind())
                .collect();
            assert_eq!(actual, children, "{path}: {source}");
        }
    }
}

#[test]
fn tagged_type_arguments_are_erased_but_substitutions_are_live() {
    for (path, language) in DIALECTS {
        let prefix = "function render(x: string, erased: string, obj: Shape) {\n  obj.gone = x;\n  obj.live = x;\n  return tag";
        let template = "`${(p) => p.theme} ${helper(x, obj.live)}`;\n}";
        let facts = |types| {
            let source = format!("{prefix}{types}{template}");
            let parsed = ParsedFile::parse(path, &source, language).unwrap();
            let lines = BTreeSet::from([4]);
            let calls = parsed.call_names_on_lines(&[4]);
            let callees = nodes(parsed.tree.root_node())
                .into_iter()
                .filter(|node| node.kind() == "call_expression")
                .filter_map(|call| parsed.call_function_node(&call))
                .map(|callee| text(callee, &source).to_owned())
                .collect::<BTreeSet<_>>();
            let reads = parsed.rvalue_identifier_paths_on_lines(&parsed.tree.root_node(), &lines);
            let dfg = DataFlowGraph::build(&BTreeMap::from([(path.into(), parsed)]));
            let uses: BTreeSet<_> = dfg
                .uses()
                .flat_map(|(_, uses)| uses)
                .filter(|usage| usage.line == 4)
                .map(|usage| usage.path.clone())
                .collect();
            let edges: BTreeSet<_> = dfg
                .edges()
                .iter()
                .filter(|edge| edge.to.line == 4)
                .map(|edge| (edge.from.path.clone(), edge.to.path.clone()))
                .collect();
            (calls, reads, uses, edges, callees)
        };
        let plain = facts("");
        assert_eq!(
            plain.0,
            BTreeMap::from([(4, vec!["tag".into(), "helper".into()])])
        );
        assert!(
            plain
                .1
                .iter()
                .any(|(path, _)| path.to_string() == "p.theme"),
            "{plain:?}"
        );
        assert!(plain.2.iter().any(|path| path.base == "x"), "{plain:?}");
        assert!(
            plain.3.iter().any(|(from, to)| {
                from.to_string() == "obj.live" && to.to_string() == "obj.live"
            }),
            "{plain:?}"
        );
        assert_eq!(
            facts("<typeof erased, typeof obj.gone, typeof import(\"types\")>"),
            plain
        );
    }
}

#[test]
fn tagged_type_argument_limits_match_ordinary_calls() {
    for (path, language) in DIALECTS {
        for (tag, types, kind) in [
            ("a ", "< typeof f() >", "type_query"),
            ("tag", "<A & & B>", "intersection_type"),
        ] {
            let parse = |args| {
                let source = format!("{tag}{types}{args};");
                let parsed = ParsedFile::parse(path, &source, language).unwrap();
                let root = parsed.tree.root_node();
                assert!(!root.has_error(), "{path}: {source}\n{}", root.to_sexp());
                let call = root.named_child(0).unwrap().named_child(0).unwrap();
                assert_eq!(call.kind(), "call_expression", "{path}: {source}");
                let args = call.child_by_field_name("type_arguments").unwrap();
                assert_eq!(args.named_child(0).unwrap().kind(), kind);
                args.to_sexp()
            };
            assert_eq!(parse("`x`"), parse("(x)"));
        }
    }
}

#[test]
fn tagged_type_arguments_parse_a_whole_styled_controls_file() {
    let source = r#"
import { styled, css } from './theme';

type ThemeCell<T> = { theme: T };
type Theme = { gap: number; color: string };

export const Row = styled.div<{
  active?: boolean;
}>`
  gap: ${({ theme }) => theme.gap}px;
  color: ${({ active, theme }) => active ? theme.color : 'inherit'};
`;

const Hint = styled(Row)<ThemeCell<Theme>>`
  ${({ theme }) => `
    padding: ${theme.gap}px;
    &:hover { color: ${theme.color}; }
  `}
  ${({ theme }) => theme.gap > 0 && css`display: block;`}
`;

export const Label = styled.span<{ compact?: boolean }>`
  margin: ${({ compact, theme }) => compact ? 0 : theme.gap}px;
`;

export function Options() {
  return <Row><Hint /><Label /></Row>;
}
"#;
    let parsed = ParsedFile::parse("controls.tsx", source, Language::Tsx).unwrap();
    let root = parsed.tree.root_node();
    assert!(!root.has_error(), "{}", root.to_sexp());
    let typed_tags = nodes(root)
        .into_iter()
        .filter(|node| {
            node.kind() == "call_expression"
                && node.child_by_field_name("type_arguments").is_some()
                && node
                    .child_by_field_name("arguments")
                    .is_some_and(|arg| arg.kind() == "template_string")
        })
        .count();
    assert_eq!(typed_tags, 3);
}
