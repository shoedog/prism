//! Original-byte boundary for Java declared-name recovery, before Unicode translation.
use super::ParsedFile;

pub(super) fn spelling_limit(file: &ParsedFile) -> usize {
    let source = &file.source;
    let root = file.tree.root_node();
    // Java terminates a line comment at CR, but the raw grammar consumes up
    // to LF. A block opener can be hidden inside the raw comment after CR.
    let cr_limit = source
        .match_indices('\r')
        .find_map(|(i, _)| {
            (source.as_bytes().get(i + 1) != Some(&b'\n')
                && root
                    .descendant_for_byte_range(i, i + 1)
                    .is_some_and(|n| n.kind() == "line_comment"))
            .then_some(i)
        })
        .unwrap_or(source.len());
    for (start, _) in source[..cr_limit].match_indices(r"\u") {
        let preceding = source.as_bytes()[..start]
            .iter()
            .rev()
            .take_while(|&&b| b == b'\\')
            .count();
        if preceding % 2 == 1 {
            continue;
        }
        let digits = source[start + 1..].trim_start_matches('u');
        let Some(value) = digits
            .get(..4)
            .filter(|s| s.bytes().all(|b| b.is_ascii_hexdigit()))
            .and_then(|s| u16::from_str_radix(s, 16).ok())
        else {
            return start;
        };
        let tail = &digits[4..];
        let mut token = root.descendant_for_byte_range(start, start + 2);
        if token.is_some_and(|n| n.kind() == "escape_sequence") {
            token = token.and_then(|n| n.parent());
        }
        // A translated backslash can change the eligibility of the next escape.
        let safe = value != 0x5c
            && match token.map(|n| n.kind()) {
                Some("line_comment") => match value {
                    0x0a => tail.starts_with('\n'),
                    0x0d => false,
                    _ => true,
                },
                Some("block_comment") => match value {
                    // Only a close delimiter ends a block comment. An immediately
                    // adjacent escaped slash is eligible after this translated star.
                    0x2a => {
                        !(tail.starts_with('/')
                            || tail
                                .strip_prefix(r"\u")
                                .and_then(|s| s.trim_start_matches('u').get(..4))
                                .is_some_and(|s| s.eq_ignore_ascii_case("002f")))
                    }
                    // An adjacent escaped star was checked on its own iteration.
                    0x2f => {
                        !source[..start].ends_with('*')
                            || token.is_some_and(|n| start == n.start_byte() + 2)
                    }
                    _ => true,
                },
                Some("character_literal") => !matches!(value, 0x0a | 0x0d | 0x27),
                Some("string_literal" | "multiline_string_literal") => {
                    !matches!(value, 0x0a | 0x0d | 0x22)
                }
                _ => false,
            };
        if !safe {
            return start;
        }
    }
    cr_limit
}
