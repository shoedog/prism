//! The Python hidden-reader hazard (#630 U/D switch, #1085 review 1): a builtin that reads a
//! function's locals by name at run time can read any name of any owner of the file. Rules U and D,
//! the #1085 comprehension scope and the positive read certificate are off in such a file.
use crate::ast::ParsedFile;
use tree_sitter::Node;

impl ParsedFile {
    /// Whether the file has the hidden-reader hazard (`file_hidden_hazard`, built once per file).
    pub(crate) fn python_file_hidden_hazard(&self) -> bool {
        self.python_hidden_hazard(file_hidden_hazard)
    }
}

/// Builtins that read a function's locals by name at run time (a string passed to `eval`/`exec`,
/// the mapping `locals()`/`vars()`/`globals()` returns, `str.format(**locals())`). Prism sees no
/// read for them, so U could take a line that reads a name this way as write-only.
const HIDDEN_READERS: [&str; 6] = ["eval", "exec", "locals", "vars", "globals", "execfile"];

/// Names through which the builtins namespace (and so every reader) is reachable:
/// `builtins.eval(..)`, `from builtins import eval as ev`, `__builtins__["eval"]`,
/// `__import__("builtins").eval`, `len.__self__.eval(..)`.
const NAMESPACE_NAMES: [&str; 5] = [
    "builtins",
    "__builtin__",
    "__builtins__",
    "__import__",
    "__self__",
];

/// Whether `node` is the member of an attribute (`model.eval`) or a keyword argument's name
/// (`f(eval=True)`): neither is the builtin.
pub(crate) fn is_member_or_keyword(node: Node<'_>) -> bool {
    node.parent().is_some_and(|p| {
        (p.kind() == "attribute"
            && p.child_by_field_name("attribute")
                .is_some_and(|a| a.id() == node.id()))
            || (p.kind() == "keyword_argument"
                && p.child_by_field_name("name")
                    .is_some_and(|a| a.id() == node.id()))
    })
}

/// File-level hazard: a reader can reach any owner of the file under another name. True when
/// the file anywhere mentions a namespace name (any position, a member included, or as a
/// string's whole content), a string spelling a reader (`getattr(ns, "eval")`), or a reader as a
/// bare name in any position, a direct call included (`ev = eval`, `(eval)`, `ev = _ = eval`,
/// `ev = eval("ev" + "al")`), or any non-ASCII identifier (NFKC normalization can spell a
/// reader): every alias spelled in the file's source needs one of these.
/// Out of model (#805): a reader carried in from another module, the builtins module obtained at
/// run time without naming it (`inspect.getmodule(len)`, `sys.modules[computed]`), names or code
/// built from or held inside strings (`"buil" + "tins"`, `"\x65val"`, `exec("ev = eval")`,
/// `pydoc.locate("builtins.eval")`), and Python 2 semantics beyond `__builtin__`/`execfile` (the
/// `exec` statement, `input()`).
fn file_hidden_hazard(parsed: &ParsedFile) -> bool {
    let mut stack = vec![parsed.tree.root_node()];
    while let Some(node) = stack.pop() {
        match node.kind() {
            "identifier" => {
                let text = parsed.node_text(&node);
                // Python NFKC-normalizes identifiers (a fullwidth spelling is `eval`), so a
                // non-ASCII identifier is compared with nothing and makes the file hazardous.
                if !text.is_ascii() || NAMESPACE_NAMES.contains(&text) {
                    return true;
                }
                if HIDDEN_READERS.contains(&text) && !is_member_or_keyword(node) {
                    return true;
                }
            }
            "string_content" => {
                let text = parsed.node_text(&node);
                if HIDDEN_READERS.contains(&text) || NAMESPACE_NAMES.contains(&text) {
                    return true;
                }
            }
            _ => {}
        }
        let mut cursor = node.walk();
        stack.extend(node.named_children(&mut cursor));
    }
    false
}
