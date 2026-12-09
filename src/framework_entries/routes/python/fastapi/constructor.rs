use super::{
    publication::evidence::installed,
    snapshots::{ignorable_value, prefix, prefix_text},
    *,
};

const DOCS: &[&str] = &[
    "openapi_url",
    "docs_url",
    "redoc_url",
    "swagger_ui_oauth2_redirect_url",
];

pub(super) struct Constructor {
    pub prefix: Result<String, Reason>,
    pub uncertified_lifespan: Option<Site>,
}

pub(super) fn validate<'a>(
    bindings: &PythonBindings<'a>,
    file: &'a ParsedFile,
    call: Node<'a>,
    kind: PythonKind,
) -> Constructor {
    Constructor {
        prefix: constructor_prefix(bindings, file, call, kind, true),
        uncertified_lifespan: arguments(call)
            .keyword(file, "lifespan")
            .written()
            .filter(|value| !super::lifespan::certified(bindings, file, *value))
            .map(|value| site(file, value)),
    }
}

pub(super) fn constructor_prefix<'a>(
    bindings: &PythonBindings<'a>,
    file: &'a ParsedFile,
    call: Node<'a>,
    kind: PythonKind,
    publication: bool,
) -> Result<String, Reason> {
    let args = arguments(call);
    let app = kind == PythonKind::FastApiApp;
    if !args.accepts(file, &[], true)
        || args.unpacked()
        || !args.nodes().into_iter().all(|arg| {
            let Some((name, value)) = arg
                .child_by_field_name("name")
                .zip(arg.child_by_field_name("value").map(ungroup))
            else {
                return false;
            };
            let key = normalized(file.node_text(&name));
            match key.as_ref() {
                "lifespan" => true,
                "responses" => ignorable_value(bindings, file, &key, value),
                "include_in_schema" => call_free(value),
                "title" | "version" if app => {
                    call_free(value) && !all_arms(value, &|arm| empty_literal(file, arm))
                }
                "description" | "openapi_tags" | "swagger_ui_parameters" if app => call_free(value),
                "exception_handlers" if app => {
                    matches!(value.kind(), "dictionary" | "identifier" | "attribute")
                        && call_free(value)
                }
                key if app && DOCS.contains(&key) => {
                    call_free(value)
                        && (publication
                            || (key != "swagger_ui_oauth2_redirect_url" && value.kind() == "none"))
                }
                "prefix" if !app => true,
                "tags" if !app => {
                    value.kind() == "list"
                        && children(value)
                            .into_iter()
                            .all(|item| literal_string(file, item).is_some())
                }
                "dependencies" if !app => ignorable_value(bindings, file, &key, value),
                _ => false,
            }
        })
        || (app && publication && !docs_valid(file, &args))
    {
        return Err(Reason::UnsupportedRegistration);
    }
    if app {
        Ok(String::new())
    } else {
        prefix_text(&prefix(file, args.keyword(file, "prefix"))).map(str::to_owned)
    }
}

/// Only these expression shapes can be treated as call-free constructor data.
fn call_free(node: Node<'_>) -> bool {
    if node.has_error() {
        return false;
    }
    match node.kind() {
        "integer" | "float" | "true" | "false" | "none" | "ellipsis" | "identifier"
        | "string_start" | "string_content" | "string_end" | "type_conversion" => true,
        "attribute" => node.child_by_field_name("object").is_some_and(call_free),
        "unary_operator" => signed_number(node).is_some(),
        "parenthesized_expression"
        | "list"
        | "tuple"
        | "set"
        | "dictionary"
        | "pair"
        | "list_splat"
        | "dictionary_splat"
        | "subscript"
        | "slice"
        | "conditional_expression"
        | "string"
        | "concatenated_string"
        | "interpolation"
        | "format_specifier"
        | "format_expression"
        | "expression_list" => children(node).into_iter().all(call_free),
        _ => false,
    }
}

fn signed_number(node: Node<'_>) -> Option<Node<'_>> {
    if !matches!(node.child_by_field_name("operator")?.kind(), "+" | "-") {
        return None;
    }
    let number = ungroup(node.child_by_field_name("argument")?);
    matches!(number.kind(), "integer" | "float").then_some(number)
}

fn empty_literal(file: &ParsedFile, node: Node<'_>) -> bool {
    match node.kind() {
        "none" | "false" => true,
        "list" | "tuple" | "dictionary" | "set" => children(node).is_empty(),
        "unary_operator" => signed_number(node).is_some_and(|number| empty_literal(file, number)),
        "integer" => {
            let text = file.node_text(&node).to_ascii_lowercase().replace('_', "");
            let text = text.trim_end_matches('j');
            let digits = ["0b", "0o", "0x"]
                .into_iter()
                .find_map(|base| text.strip_prefix(base))
                .unwrap_or(text);
            !digits.is_empty() && digits.bytes().all(|digit| digit == b'0')
        }
        "float" => file
            .node_text(&node)
            .replace('_', "")
            .trim_end_matches(['j', 'J'])
            .parse::<f64>()
            .is_ok_and(|number| number == 0.0),
        "concatenated_string" => children(node)
            .into_iter()
            .all(|part| empty_literal(file, part)),
        "string" => {
            literal_string(file, node).is_some_and(|text| text.is_empty())
                || children(node)
                    .into_iter()
                    .all(|part| matches!(part.kind(), "string_start" | "string_end"))
        }
        _ => false,
    }
}

fn all_arms<'a>(node: Node<'a>, check: &impl Fn(Node<'a>) -> bool) -> bool {
    let node = ungroup(node);
    if node.kind() != "conditional_expression" {
        return check(node);
    }
    let parts = children(node);
    let [yes, condition, no] = parts.as_slice() else {
        return false;
    };
    let condition = ungroup(*condition).kind();
    (matches!(condition, "false" | "none") || all_arms(*yes, check))
        && (condition == "true" || all_arms(*no, check))
}

fn docs_valid(file: &ParsedFile, args: &PythonArgs<'_>) -> bool {
    let disabled = |node: Node| {
        node.kind() == "none" || literal_string(file, node).is_some_and(|path| path.is_empty())
    };
    let check = |key| match args.keyword(file, key) {
        PythonArg::Absent => Some(true),
        PythonArg::Written(node) => all_arms(node, &|arm| {
            disabled(arm)
                || literal_string(file, arm)
                    .is_some_and(|path| installed(&path, PythonKind::FastApiApp))
        })
        .then(|| !all_arms(node, &disabled)),
        PythonArg::Unknown(_) => None,
    };
    match check("openapi_url") {
        Some(false) => true,
        Some(true) => {
            check("redoc_url").is_some()
                && match check("docs_url") {
                    Some(false) => true,
                    Some(true) => check("swagger_ui_oauth2_redirect_url").is_some(),
                    None => false,
                }
        }
        None => false,
    }
}
