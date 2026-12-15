//! Boundaries on a positive C/C++ lookup witness.
use super::*;

// Only a body edge can cross an introducer that declares nothing. Never
// feed the captures or parameter list to the prior-sibling search.
pub(super) fn plain_lambda(lambda: Node<'_>, child: Node<'_>) -> bool {
    let Some(captures) = lambda.child_by_field_name("captures") else {
        return false;
    };
    let decl = lambda.child_by_field_name("declarator");
    if lambda.child_by_field_name("body") != Some(child)
        || child.is_missing()
        || child.is_error()
        || lambda.child_by_field_name("template_parameters").is_some()
        || captures.kind() != "lambda_capture_specifier"
        || captures.has_error()
        || !captures.named_children(&mut captures.walk()).all(|n| {
            matches!(
                n.kind(),
                "lambda_default_capture" | "identifier" | "this" | "comment"
            )
        })
    {
        return false;
    }
    // Recovery can leave an ERROR beside two clean fields. Match actual
    // children in order without consulting errors inside the body.
    let expected = [Some(captures), decl, Some(child)];
    if !lambda
        .children(&mut lambda.walk())
        .filter(|n| n.kind() != "comment" || n.has_error() || n.is_missing())
        .eq(expected.into_iter().flatten())
    {
        return false;
    }
    decl.is_none_or(|d| {
        d.kind() == "abstract_function_declarator"
            && !d.has_error()
            && d.child_count() == 1
            && d.child_by_field_name("parameters").is_some_and(|p| {
                // The variadic token is visible but unnamed.
                p.kind() == "parameter_list"
                    && p.children(&mut p.walk())
                        .filter(|n| n.kind() != "comment")
                        .map(|n| n.kind())
                        .eq(["(", ")"])
            })
    })
}

// A bare anonymous aggregate can export names even if the raw body contains
// only an include. A field belongs to its enclosing record. In C a *tag*
// introduced in a named record can still have enclosing block scope.
pub(super) fn member_scope(body: Node<'_>, cpp: bool) -> Result<bool, ()> {
    let record = body.parent().ok_or(())?;
    let parent = record.parent().ok_or(())?;
    if record.child_by_field_name("body") != Some(body) {
        return Err(());
    }
    let named = record
        .child_by_field_name("name")
        .is_some_and(|n| !n.is_missing());
    let object = parent.kind() == "declaration"
        && parent.child_by_field_name("type") == Some(record)
        && parent
            .child_by_field_name("declarator")
            .is_some_and(|n| !n.is_missing())
        && !parent.has_error();
    if !named && !object && parent.kind() != "field_declaration" {
        return Err(());
    }
    Ok(cpp)
}

// Prove a simple ordinary prototype by its fields and its enclosing scopes.
// In particular an abstract declarator in a type operand is never a prototype
// witness, even if its parameters look like ordinary parameter declarations.
pub(super) fn prototype(list: Node<'_>) -> bool {
    let Some(f) = list.parent() else { return false };
    let Some(decl) = f.parent() else { return false };
    if f.kind() != "function_declarator"
        || f.child_by_field_name("parameters") != Some(list)
        || !matches!(decl.kind(), "function_definition" | "declaration")
        || !decl.child_by_field_name("type").is_some_and(|t| {
            matches!(
                t.kind(),
                "primitive_type"
                    | "sized_type_specifier"
                    | "struct_specifier"
                    | "union_specifier"
                    | "enum_specifier"
            )
        })
        || decl.child_by_field_name("declarator") != Some(f)
        || !f
            .child_by_field_name("declarator")
            .is_some_and(|n| n.kind() == "identifier")
        || f.has_error()
        || list.child_count() > 256
        || !list.children(&mut list.walk()).all(|n| {
            matches!(
                n.kind(),
                "(" | ")" | "," | "comment" | "parameter_declaration" | "variadic_parameter"
            )
        })
    {
        return false;
    }
    for scope in std::iter::successors(decl.parent(), |n| n.parent()).take(64) {
        match scope.kind() {
            "translation_unit" => return true,
            "compound_statement" | "function_definition" => (),
            _ => return false,
        }
    }
    false
}

fn blank(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | 0x0b | 0x0c)
}

fn literal(file: &ParsedFile, start: usize, end: usize) -> bool {
    let node = file.tree.root_node().descendant_for_byte_range(start, end);
    std::iter::successors(node, |n| n.parent())
        .take(64)
        .any(|n| {
            if !matches!(
                n.kind(),
                "string_literal" | "raw_string_literal" | "char_literal"
            ) {
                return false;
            }
            // The grammar can recover the text *after* a CRLF/blank splice
            // inside a quoted literal. Require real delimiters and a clean
            // prefix up to the hazard when the complete node has an error.
            !n.has_error()
                || (n.child_count() <= 256
                    && n.child(n.child_count().saturating_sub(1)).is_some_and(|c| {
                        matches!(c.kind(), "\"" | "'") && !c.is_missing() && c.start_byte() >= end
                    })
                    && n.children(&mut n.walk())
                        .take_while(|c| c.start_byte() <= start)
                        .all(|c| !c.has_error()))
        })
}

const MAX_PHASE_BYTES: usize = 65_536;

// Include the binder's physical line prefix and any splice entering that
// line (e.g. the previous physical line ends with a continued // comment).
pub(super) fn binding_clean(file: &ParsedFile, first: usize, end: usize) -> bool {
    let src = file.source.as_bytes();
    let floor = first.saturating_sub(MAX_PHASE_BYTES);
    let mut lo = first;
    while lo > floor && !matches!(src[lo - 1], b'\r' | b'\n') {
        lo -= 1;
    }
    if lo == floor && floor > 0 {
        return false;
    }
    if lo > 0 {
        let mut p = lo - 1;
        if src[p] == b'\n' && p > 0 && src[p - 1] == b'\r' {
            p -= 1;
        }
        while p > floor && blank(src[p - 1]) {
            p -= 1;
        }
        if p == floor && floor > 0 {
            return false;
        }
        if src[..p].ends_with(b"??/") {
            lo = p - 3;
        } else if src[..p].ends_with(b"\\") {
            lo = p - 1;
        }
    }
    phase_clean(file, lo, end)
}

// Owner-level translation-phase belt (#818 S4b round 3). A range check
// cannot know the lexical state at its own start: a splice or trigraph
// earlier in the owner can open a comment, move a literal's closing quote or
// hide an operator keyword. So any trigraph, any backslash followed by
// optional blanks and a line end, or any lone CR anywhere in the owner's
// text, literals and comments included, refuses every positive S4b proof in
// that owner. The owner is the outermost enclosing function definition, else
// the top-level item. The class is the same as `c_prune::phase_divergence`
// (#630 slice 6d-2s), which the data-flow layer owns. Residual: a hazard
// before the owner whose effect reaches into it (disclosed).
pub(in crate::ast::def_sites) fn owner_phase_clean(file: &ParsedFile, n: Node<'_>) -> bool {
    let mut owner = n;
    let mut function = None;
    for a in std::iter::successors(Some(n), |a| a.parent()) {
        if a.kind() == "function_definition" {
            function = Some(a);
        }
        if a.parent().is_some() {
            owner = a;
        }
    }
    let owner = function.unwrap_or(owner);
    let src = file.source.as_bytes();
    phase_range_clean(src, owner.start_byte()..owner.end_byte().min(src.len()))
}

pub(in crate::ast::def_sites) fn phase_range_clean(
    src: &[u8],
    range: std::ops::Range<usize>,
) -> bool {
    for i in range {
        match src[i] {
            b'?' if src.get(i + 1) == Some(&b'?')
                && src.get(i + 2).is_some_and(|b| b"=/'()!<>-".contains(b)) =>
            {
                return false;
            }
            b'\\' => {
                let mut j = i + 1;
                while src.get(j).is_some_and(|&b| blank(b)) {
                    j += 1;
                }
                if matches!(src.get(j), Some(b'\n' | b'\r')) {
                    return false;
                }
            }
            b'\r' if src.get(i + 1) != Some(&b'\n') => return false,
            _ => {}
        }
    }
    true
}

// Inspect gaps, comments and skipped subtrees. A splice beginning immediately
// after the final token can join it to the next physical line.
pub(super) fn phase_clean(file: &ParsedFile, lo: usize, end: usize) -> bool {
    let src = file.source.as_bytes();
    if end < lo || end > src.len() || src.is_empty() || end - lo > MAX_PHASE_BYTES {
        return false;
    }
    for i in lo..=end.min(src.len().saturating_sub(1)) {
        let stop = match src[i] {
            b'?' if src.get(i + 1) == Some(&b'?')
                && src.get(i + 2).is_some_and(|b| b"=/'()!<>-".contains(b)) =>
            {
                i + 3
            }
            b'\\' => {
                let mut j = i + 1;
                while src.get(j).is_some_and(|&b| blank(b)) {
                    j += 1;
                    if j - lo > MAX_PHASE_BYTES {
                        return false;
                    }
                }
                if !matches!(src.get(j), Some(b'\n' | b'\r')) {
                    continue;
                }
                j + 1
            }
            _ => continue,
        };
        if !literal(file, i, stop) {
            return false;
        }
    }
    true
}
