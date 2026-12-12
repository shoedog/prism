//! Direct tests of the S2 helpers whose behavior the generated fixtures reach only through
//! evidence text (lane 6 port, S2; Refs #845).
use super::reads::python_lines;

#[test]
fn lines_split_as_str_splitlines_does() {
    let lines = python_lines("a\r\nb\rc\nd\x0ce\u{2028}f\n");
    assert_eq!(lines, ["a", "b", "c", "d", "e", "f"]);
}

#[test]
fn lines_drop_a_leading_byte_order_mark_and_a_final_empty_line() {
    assert_eq!(python_lines("\u{feff}x\n\ny"), ["x", "", "y"]);
    assert!(python_lines("").is_empty());
}
