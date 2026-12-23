//! The `overrides` map of a `pnpm-workspace.yaml`, read as a closed subset of YAML.
//!
//! The whole file must be a block map at the left margin: lines `key: ...` with a plain or
//! simply quoted key, items `- ...`, and indented lines, whose text belongs to the key above.
//! `overrides` itself holds one flow map on its line, or a block of `key: scalar` lines of one
//! indentation. Any line outside this (a second document, an anchor, a tag, an explicit or
//! escaped key, a merge) could hold or feed an `overrides` key, so it refuses the file.

/// `text` without its first scalar and the scalar, when it is quoted without an escape.
fn quoted(text: &str) -> Option<(&str, &str)> {
    let quote = text.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    let (inner, rest) = text[1..].split_once(quote)?;
    (!inner.contains('\\') && !rest.starts_with(quote)).then_some((inner, rest))
}

/// Whether nothing but a comment follows.
fn ends(rest: &str) -> bool {
    let t = rest.trim_start();
    t.is_empty() || t.starts_with('#') && t.len() < rest.len()
}

/// The key of `key: rest` and the rest.
fn key(line: &str) -> Option<(&str, &str)> {
    let (key, rest) = if line.starts_with(['"', '\'']) {
        let (key, rest) = quoted(line)?;
        (key, rest.trim_start_matches(' ').strip_prefix(':')?)
    } else {
        let colon = line
            .match_indices(':')
            .find(|(i, _)| line[i + 1..].is_empty() || line[i + 1..].starts_with([' ', '\t']))?;
        (line[..colon.0].trim_end(), &line[colon.0 + 1..])
    };
    let plain = line.starts_with(['"', '\''])
        || key.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
            && !key.contains([' ', '\t']);
    let spaced = rest.is_empty() || rest.starts_with([' ', '\t']);
    (plain && spaced && !key.is_empty()).then_some((key, rest))
}

/// A plain scalar that no indicator starts and no `: ` or comment splits.
fn plain(text: &str) -> Option<String> {
    let t = text.trim();
    let indicator = t.starts_with(|c: char| "&*!|>%@`[]{}?,:-\"'#".contains(c));
    let split = t.contains(": ") || t.contains(":\t") || t.ends_with(':');
    (!t.is_empty() && !indicator && !split).then(|| t.to_owned())
}

fn block_value(rest: &str) -> Option<String> {
    let t = rest.trim_start();
    if t.starts_with(['"', '\'']) {
        let (value, rest) = quoted(t)?;
        return ends(rest).then(|| value.to_owned());
    }
    let cut = t
        .match_indices('#')
        .find(|(i, _)| t[..*i].ends_with([' ', '\t']));
    plain(cut.map_or(t, |(i, _)| &t[..i]))
}

/// `{ key: scalar, .. }` on one line, with nothing but a comment after it.
fn flow_map(text: &str) -> Option<Vec<(String, String)>> {
    let mut rest = text.strip_prefix('{')?.trim_start();
    let mut out = Vec::new();
    loop {
        if let Some(tail) = rest.strip_prefix('}') {
            return ends(tail).then_some(out);
        }
        let (k, tail) = key(rest)?;
        if k.contains([',', '{', '}', '[', ']']) && !rest.starts_with(['"', '\'']) {
            return None;
        }
        let tail = tail.trim_start();
        let (value, tail) = if tail.starts_with(['"', '\'']) {
            let (value, tail) = quoted(tail)?;
            (value.to_owned(), tail)
        } else {
            let end = tail.find([',', '}'])?;
            let value = plain(&tail[..end])?;
            if value.contains(['{', '[', ']', '#']) {
                return None;
            }
            (value, &tail[end..])
        };
        out.push((k.to_owned(), value));
        let tail = tail.trim_start();
        rest = match tail.strip_prefix(',') {
            Some(next) => next.trim_start(),
            None if tail.starts_with('}') => tail,
            None => return None,
        };
    }
}

/// The entries of the `overrides` map, empty without one; `None` for a file outside the subset.
pub(super) fn pnpm_overrides(bytes: &[u8]) -> Option<Vec<(String, String)>> {
    enum At {
        Start,
        /// Under a key whose lines are not read.
        Other,
        /// In the block of `overrides`, with its indentation once an entry gave it.
        Block(Option<usize>),
        /// After a flow map: no line may continue it.
        Closed,
    }
    let text = std::str::from_utf8(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes)).ok()?;
    let (mut out, mut at, mut seen) = (Vec::new(), At::Start, false);
    for line in text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.contains('\r') {
            return None;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if line.starts_with([' ', '\t']) {
            match &mut at {
                At::Start | At::Closed => return None,
                At::Other => {}
                At::Block(indent) => {
                    let entry = line.trim_start_matches(' ');
                    let width = line.len() - entry.len();
                    if *indent.get_or_insert(width) != width {
                        return None;
                    }
                    let (k, value) = key(entry)?;
                    out.push((k.to_owned(), block_value(value)?));
                }
            }
        } else if trimmed == "---" && matches!(at, At::Start) {
            at = At::Other;
        } else if line == "-" || line.starts_with("- ") {
            if !matches!(at, At::Other) {
                return None;
            }
        } else {
            let (k, value) = key(line)?;
            if !k
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
            {
                return None;
            }
            at = At::Other;
            if k == "overrides" {
                if std::mem::replace(&mut seen, true) {
                    return None;
                }
                at = if ends(value) {
                    At::Block(None)
                } else {
                    out = flow_map(value.trim_start())?;
                    At::Closed
                };
            }
        }
    }
    Some(out)
}
