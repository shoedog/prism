//! #797 (js-cfg slice F1): a loop test certified constant-true. A positive certificate over a closed
//! list, after stripping parentheses: an absent `for` test, `true`, a non-zero number literal, `!0` and
//! `!false`. Anything else (another constant expression included: `1 + 0`, `!!1`, `"a"`) stays a two-way
//! branch. Inside an admitted tree such a loop has no normal completion through its header (or a `do`'s
//! condition): it is left only by a jump, and `break` edges reach `after(loop)` on their own.
use tree_sitter::Node;

/// Whether `node` (a `while`, `for` or `do` statement) has a test that is certified constant-true.
pub(super) fn is_constant_true(source: &str, node: Node<'_>) -> bool {
    match node.kind() {
        "for_statement" => match node.child_by_field_name("condition") {
            None => true,
            Some(c) if c.kind() == "empty_statement" => true,
            Some(c) => certified(source, c),
        },
        "while_statement" | "do_statement" => node
            .child_by_field_name("condition")
            .is_some_and(|c| certified(source, c)),
        _ => false,
    }
}

/// The expression with every enclosing parenthesis taken off (comments inside them ignored).
fn strip(mut node: Node<'_>) -> Option<Node<'_>> {
    while node.kind() == "parenthesized_expression" {
        let mut cursor = node.walk();
        let inner: Vec<_> = node
            .named_children(&mut cursor)
            .filter(|c| c.kind() != "comment")
            .collect();
        let [only] = inner[..] else {
            return None;
        };
        node = only;
    }
    Some(node)
}

fn certified(source: &str, node: Node<'_>) -> bool {
    let Some(node) = strip(node) else {
        return false;
    };
    let text = |n: Node<'_>| &source[n.start_byte()..n.end_byte()];
    match node.kind() {
        "true" => text(node) == "true",
        "number" => number_is_zero(text(node)) == Some(false),
        "unary_expression" => {
            let operator_is_not = node
                .child_by_field_name("operator")
                .is_some_and(|o| text(o) == "!");
            let Some(arg) = node.child_by_field_name("argument").and_then(strip) else {
                return false;
            };
            operator_is_not
                && match arg.kind() {
                    "false" => text(arg) == "false",
                    "number" => number_is_zero(text(arg)) == Some(true),
                    _ => false,
                }
        }
        _ => false,
    }
}

/// Whether a JS numeric literal is zero, or `None` when its spelling is not one this reader knows.
fn number_is_zero(text: &str) -> Option<bool> {
    let t: String = text.chars().filter(|&c| c != '_').collect();
    let t = t.strip_suffix('n').unwrap_or(&t);
    let lower = t.to_ascii_lowercase();
    let (digits, radix): (&str, u32) = if let Some(rest) = lower.strip_prefix("0x") {
        (rest, 16)
    } else if let Some(rest) = lower.strip_prefix("0o") {
        (rest, 8)
    } else if let Some(rest) = lower.strip_prefix("0b") {
        (rest, 2)
    } else {
        // A decimal literal is a double: one that underflows (`1e-4000`) is zero at run time.
        return lower.parse::<f64>().ok().map(|v| v == 0.0);
    };
    if digits.is_empty() || !digits.chars().all(|c| c.is_digit(radix)) {
        return None;
    }
    Some(digits.chars().all(|c| c == '0'))
}

#[cfg(test)]
mod tests {
    use super::number_is_zero;

    #[test]
    fn number_literals() {
        for zero in [
            "0", "00", "0.0", ".0", "0e5", "0x0", "0o0", "0b0", "0n", "0_0",
        ] {
            assert_eq!(number_is_zero(zero), Some(true), "{zero}");
        }
        for one in [
            "1", "0.5", "1e-9", "0x1", "0o7", "0b1", "1n", "1_000", "010",
        ] {
            assert_eq!(number_is_zero(one), Some(false), "{one}");
        }
        // A decimal literal that underflows is zero at run time.
        for zero in ["1e-4000", "0.0e10", "5e-325"] {
            assert_eq!(number_is_zero(zero), Some(true), "{zero}");
        }
        for one in ["5e-324", "1e308", "1e400", "1.", "08", "0.000_1"] {
            assert_eq!(number_is_zero(one), Some(false), "{one}");
        }
        assert_eq!(number_is_zero("0xg"), None);
        assert_eq!(number_is_zero(""), None);
    }
}
