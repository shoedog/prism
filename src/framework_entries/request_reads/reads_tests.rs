//! Direct tests of the S2 helpers whose behavior the generated fixtures reach only through
//! evidence text (lane 6 port, S2; Refs #845).
use super::reads::python_lines;

/// The script's `_HPModule.lines` (`re.split(rb'\r\n|\r|\n', ..)`): a form feed, a vertical tab,
/// `\x1c`-`\x1e`, NEL and the Unicode line and paragraph separators split no line (K5).
#[test]
fn lines_split_at_carriage_returns_and_line_feeds_only() {
    let lines = python_lines("a\r\nb\rc\nd\x0ce\u{2028}f\x0bg\x1ch\u{85}i\u{2029}j\n");
    assert_eq!(
        lines,
        ["a", "b", "c", "d\x0ce\u{2028}f\x0bg\x1ch\u{85}i\u{2029}j"]
    );
}

#[test]
fn lines_drop_a_leading_byte_order_mark_and_a_final_empty_line() {
    assert_eq!(python_lines("\u{feff}x\n\ny"), ["x", "", "y"]);
    assert!(python_lines("").is_empty());
}
