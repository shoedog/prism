//! Forms tree-sitter-python accepts without an ERROR or MISSING node that Python 3.13's parser
//! rejects (the script's `SyntaxError`, so the script has no census for the file).
//!
//! Input contract: a census exists only for sources tree-sitter-python accepts. This rejects list
//! is closed and not complete: it names the forms observed on the oracle corpus or reviewed as
//! Python 2 or parser-level Python 3 errors detectable by node kind and token, not every Python 2
//! form (a backtick repr, for one, is missed) nor every Python 3 parser error (`f'{a!z}'`). A
//! source with any other form Python rejects can still get a census here (a declared known limit).
use super::syntax::{children, except_alias, field, has_token, preorder};
use crate::ast::ParsedFile;
use tree_sitter::Node;

pub(super) fn python_rejects(file: &ParsedFile, root: Node<'_>) -> bool {
    let mut rejected = false;
    preorder(root, |node| {
        rejected = rejected || rejects(file, node);
        !rejected
    });
    rejected
}

fn rejects(file: &ParsedFile, node: Node<'_>) -> bool {
    let text = || file.node_text(&node);
    match node.kind() {
        // `except A, B:` (Python 2's `except E, e`, PEP 758 in 3.14) and `except E as a.b:`.
        "except_clause" | "except_group_clause" => {
            has_token(node, ",")
                || except_alias(node).is_some_and(|alias| alias.kind() != "identifier")
        }
        "block" => children(node).is_empty() || misindented(file, node, None),
        "module" => misindented(file, node, Some(0)),
        // `print x` (Python 2); `print >>f, x` is a valid Python 3 tuple.
        "print_statement" => !children(node).iter().any(|c| c.kind() == "chevron"),
        "exec_statement" => true,
        "comparison_operator" => has_token(node, "<>"),
        "integer" => bad_integer(text()),
        "string" => bad_string(text()),
        "parameters" | "lambda_parameters" => bad_parameters(node),
        // `raise E, "message"` (Python 2).
        "raise_statement" => children(node)
            .first()
            .is_some_and(|c| c.kind() == "expression_list"),
        "identifier" => matches!(text(), "async" | "await"),
        "argument_list" => bad_arguments(node),
        "delete_statement" => !children(node).into_iter().all(deletable),
        // `import a,` / `from m import a,`: a trailing comma needs parentheses.
        "import_statement" | "import_from_statement" | "future_import_statement" => {
            let mut cursor = node.walk();
            let last = node.children(&mut cursor).last();
            last.is_some_and(|last| last.kind() == ",")
        }
        _ => false,
    }
}

/// `10L` (Python 2 long) or a decimal with a leading zero (`012`, `0_7`); `00`, `07.5` and `07j`
/// are valid.
fn bad_integer(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    if lower.ends_with('l') {
        return true;
    }
    let digits: String = lower.chars().filter(|c| *c != '_').collect();
    let based = ["0x", "0o", "0b"]
        .iter()
        .any(|base| digits.starts_with(base));
    !based
        && !digits.ends_with('j')
        && digits.starts_with('0')
        && digits.chars().any(|c| matches!(c, '1'..='9'))
}

/// A `u` prefix combined with another (`ur''`), or a bytes literal with a non-ASCII character.
fn bad_string(text: &str) -> bool {
    // A string node always has its opening quote.
    let quote = text.find(['\'', '"']).unwrap_or(0);
    let prefix = text[..quote].to_ascii_lowercase();
    (prefix.contains('u') && prefix.len() > 1) || (prefix.contains('b') && !text.is_ascii())
}

/// Python 2 tuple parameters, a non-default positional parameter after a default one, and a
/// bare `*` with no keyword-only parameter after it.
fn bad_parameters(parameters: Node<'_>) -> bool {
    let (mut default, mut star, mut bare_star) = (false, false, false);
    for parameter in children(parameters) {
        let head = match parameter.kind() {
            "typed_parameter" => children(parameter).first().copied().unwrap_or(parameter),
            _ => parameter,
        };
        match head.kind() {
            "tuple_pattern" => return true,
            "default_parameter" | "typed_default_parameter" => {
                if field(head, "name").is_some_and(|name| name.kind() == "tuple_pattern") {
                    return true;
                }
                default = true;
                bare_star = false;
            }
            "identifier" => {
                if default && !star {
                    return true;
                }
                bare_star = false;
            }
            "list_splat_pattern" => star = true,
            "keyword_separator" => (star, bare_star) = (true, true),
            "dictionary_splat_pattern" if bare_star => return true,
            _ => {}
        }
    }
    bare_star
}

/// A positional argument after a keyword argument or `**`, or `*` after `**`.
fn bad_arguments(arguments: Node<'_>) -> bool {
    let (mut keyword, mut double) = (false, false);
    for argument in children(arguments) {
        match argument.kind() {
            "keyword_argument" => keyword = true,
            "dictionary_splat" => (keyword, double) = (true, true),
            "list_splat" if double => return true,
            "list_splat" => {}
            _ if keyword => return true,
            _ => {}
        }
    }
    false
}

/// A `del` target: a name, attribute or subscript, or a tuple or list of them.
fn deletable(target: Node<'_>) -> bool {
    match target.kind() {
        "identifier" | "attribute" | "subscript" => true,
        "tuple" | "list" | "expression_list" | "parenthesized_expression" => {
            children(target).into_iter().all(deletable)
        }
        _ => false,
    }
}

/// Whether a line-starting statement of `block` is at another indentation than its siblings
/// (for the module, than column 0). A form feed resets the column, as Python's tokenizer does.
fn misindented(file: &ParsedFile, block: Node<'_>, expected: Option<usize>) -> bool {
    let source = file.source.as_bytes();
    let mut indent = expected;
    for statement in children(block) {
        let start = statement.start_byte();
        let line_start = source[..start]
            .iter()
            .rposition(|&b| b == b'\n' || b == b'\r')
            .map_or(0, |i| i + 1);
        let prefix = &source[line_start..start];
        let prefix = match line_start {
            0 => prefix.strip_prefix("\u{feff}".as_bytes()).unwrap_or(prefix),
            _ => prefix,
        };
        if !prefix.iter().all(|b| matches!(b, b' ' | b'\t' | b'\x0c')) {
            continue;
        }
        let column = prefix
            .rsplit(|&b| b == b'\x0c')
            .next()
            .map_or(0, <[u8]>::len);
        match indent {
            Some(expected) if expected != column => return true,
            _ => indent = Some(column),
        }
    }
    false
}
