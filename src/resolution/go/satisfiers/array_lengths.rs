//! Array length binding for promoted supply. The ordinary signature comparison still uses the
//! original spelling for declared methods.

use crate::call_graph::go::import_sites::GoStoredName;
use crate::call_graph::CallGraph;
use crate::resolution::dir_of;
use crate::type_providers::go::GoTypeProvider;
use regex::Regex;
use std::collections::BTreeSet;
use std::sync::LazyLock;

impl CallGraph {
    pub(super) fn go_promoted_signatures_match(
        &self,
        written: &str,
        written_file: &str,
        required: &str,
        required_files: Option<&BTreeSet<&str>>,
    ) -> bool {
        let Some(required_files) = required_files else {
            return false;
        };
        if !written.contains('[') && !required.contains('[') {
            return GoTypeProvider::canon_signatures_match(written, required);
        }
        let (Some((written_shape, written_lengths)), Some((required_shape, required_lengths))) =
            (array_shape(written), array_shape(required))
        else {
            return false;
        };
        GoTypeProvider::canon_signatures_match(&written_shape, &required_shape)
            && written_lengths.len() == required_lengths.len()
            && written_lengths
                .iter()
                .zip(required_lengths)
                .all(|(left, right)| {
                    required_files.iter().all(|file| {
                        self.go_array_lengths_match((left, written_file), (right, file))
                    })
                })
    }

    fn go_array_lengths_match(
        &self,
        (left, file): (&str, &str),
        (right, other): (&str, &str),
    ) -> bool {
        if is_length_literal(left) || is_length_literal(right) {
            return left == right;
        }
        let left_name = self.go_array_constant(left, file);
        let right_name = self.go_array_constant(right, other);
        if left_name.is_some() || right_name.is_some() || left.contains('.') || right.contains('.')
        {
            return left_name.is_some() && left_name == right_name;
        }
        // An unqualified compound expression has the same spelling and namespace. Dot imports
        // prevent proving which declarations its identifiers refer to.
        left == right
            && self
                .go_array_local_package(file)
                .is_some_and(|package| self.go_array_local_package(other) == Some(package))
    }

    fn go_array_constant<'a>(
        &'a self,
        length: &'a str,
        file: &str,
    ) -> Option<(Package<'a>, &'a str)> {
        let Some((qualifier, name)) = length.split_once('.') else {
            return is_name(length).then_some((self.go_array_local_package(file)?, length));
        };
        let (qualifier, name) = (qualifier.trim(), name.trim());
        if !is_name(qualifier) || !is_name(name) {
            return None;
        }
        let imports = self.go_import_facts.files.get(file)?;
        let mut aliases = imports
            .specs
            .iter()
            .filter(|spec| matches!(&spec.name, GoStoredName::Alias(alias) if alias == qualifier));
        let spec = if let Some(alias) = aliases.next() {
            if aliases.next().is_some() {
                return None;
            }
            alias
        } else {
            let defaults = imports.defaults(&self.go_import_facts.index, file);
            let [spec] = defaults.binders(qualifier) else {
                return None;
            };
            if defaults.damaged_for(qualifier) || defaults.incomplete || !defaults.plain {
                return None;
            }
            &imports.specs[*spec]
        };
        let path = spec.path.as_deref()?;
        crate::call_graph::go::import_index::plain_import_path(path)
            .then_some((Package::Import(path), name))
    }

    fn go_array_local_package<'a>(&'a self, file: &str) -> Option<Package<'a>> {
        let imports = self.go_import_facts.files.get(file)?;
        if imports
            .specs
            .iter()
            .any(|spec| spec.name == GoStoredName::Dot)
        {
            return None;
        }
        let (dir, facts) = self
            .go_import_facts
            .index
            .dirs
            .get_key_value(dir_of(file))?;
        let clause = &self.go_file_profiles.get(file)?.package_clause;
        match facts.import_path.as_deref() {
            Some(path) if !file.ends_with("_test.go") || !clause.ends_with("_test") => {
                Some(Package::Import(path))
            }
            _ => Some(Package::Local(dir, clause)),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Package<'a> {
    Import(&'a str),
    Local(&'a str, &'a str),
}

fn is_name(text: &str) -> bool {
    let mut chars = text.chars();
    chars
        .next()
        .is_some_and(|ch| ch == '_' || ch.is_alphabetic())
        && chars.all(|ch| ch == '_' || ch.is_alphanumeric())
}

pub(super) fn has_array_length(signature: &str) -> bool {
    signature.contains('[') && array_shape(signature).is_none_or(|(_, lengths)| !lengths.is_empty())
}

/// An array length outside the integer literal syntax. Only those literals are safe for the
/// field-local reader's signature comparison, which can read rune characters as package marks.
pub(super) fn has_named_array_length(signature: &str) -> bool {
    static INTEGER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"\A(?:0|[1-9](?:_?[0-9])*",
            r"|0[xX]_?[0-9a-fA-F](?:_?[0-9a-fA-F])*",
            r"|0[oO]?_?[0-7](?:_?[0-7])*",
            r"|0[bB]_?[01](?:_?[01])*)\z",
        ))
        .expect("Go integer literal pattern")
    });
    signature.contains('[')
        && array_shape(signature)
            .is_none_or(|(_, lengths)| lengths.into_iter().any(|length| !INTEGER.is_match(length)))
}

pub(crate) fn is_length_literal(text: &str) -> bool {
    // Go permits integer-valued floating-point and rune constants as array lengths too.
    static LITERAL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"\A(?:",
            r"(?:[0-9][0-9_]*(?:\.[0-9_]*)?|\.[0-9][0-9_]*)(?:[eE][+-]?[0-9][0-9_]*)?",
            r"|0[xX](?:[0-9a-fA-F_]+(?:\.[0-9a-fA-F_]*)?|\.[0-9a-fA-F_]+)(?:[pP][+-]?[0-9][0-9_]*)?",
            r"|0[bBoO]_?[0-7][0-7_]*",
            r"|'(?:[^'\\\n]|\\(?:[abfnrtv\\']|[0-7]{3}|x[0-9a-fA-F]{2}|u[0-9a-fA-F]{4}|U[0-9a-fA-F]{8}))'",
            r")\z",
        )).expect("Go length literal pattern")
    });
    LITERAL.is_match(text)
}

/// Split array dimensions from the existing canonical type text. A bracket immediately after a
/// name opens a map key or type argument list. A slice has an empty dimension.
fn array_shape(signature: &str) -> Option<(String, Vec<&str>)> {
    let mut shape = String::with_capacity(signature.len());
    let mut lengths = Vec::new();
    let mut rest = signature;
    while let Some(start) = rest.find('[') {
        let prefix = &rest[..start];
        shape.push_str(prefix);
        rest = &rest[start + 1..];
        if prefix.ends_with(|ch: char| ch == '_' || ch.is_alphanumeric()) {
            shape.push('[');
            continue;
        }
        let end = dimension_end(rest)?;
        let length = rest[..end].trim();
        if length.is_empty() {
            shape.push_str("[]");
        } else {
            shape.push_str("[0]");
            lengths.push(length);
        }
        rest = &rest[end + 1..];
    }
    shape.push_str(rest);
    Some((shape, lengths))
}

fn dimension_end(text: &str) -> Option<usize> {
    let mut depth = 0;
    let mut quote = None;
    let mut escaped = false;
    for (index, ch) in text.char_indices() {
        if let Some(delimiter) = quote {
            if escaped {
                escaped = false;
            } else if delimiter != '`' && ch == '\\' {
                escaped = true;
            } else if ch == delimiter {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' | '`' => quote = Some(ch),
            '[' => depth += 1,
            ']' if depth == 0 => return Some(index),
            ']' => depth -= 1,
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{array_shape, is_length_literal};

    #[test]
    fn patch_1177_length_literals_and_expressions() {
        for literal in [
            "4", "0x4", "0X_4", "04", "0o4", "0b100", "2e1", "0x1p+2", "'a'", r"'\''", "']'",
            r"'\x5d'",
        ] {
            assert!(is_length_literal(literal), "{literal}");
        }
        for expression in [
            "Size",
            "pkg.Size",
            "2 + 2",
            "1.0 + 3",
            "len(\"xx\")",
            "'a' + 1",
        ] {
            assert!(!is_length_literal(expression), "{expression}");
        }
    }

    #[test]
    fn patch_1177_array_shapes_keep_map_keys_type_arguments_and_slice_dimensions() {
        assert_eq!(
            array_shape(
                r#"func(map[[0x4]byte]Box[[0o5]byte], [][2e1]byte) (['\'']byte, [']']byte)"#
            ),
            Some((
                "func(map[[0]byte]Box[[0]byte], [][0]byte) ([0]byte, [0]byte)".into(),
                vec!["0x4", "0o5", "2e1", r"'\''", "']'"],
            ))
        );
        assert_eq!(
            array_shape("func(map[string]Box[int], []byte)"),
            Some(("func(map[string]Box[int], []byte)".into(), vec![]))
        );
    }

    #[test]
    fn patch_1177_array_shapes_keep_nested_and_quoted_brackets_inside_the_length() {
        let complete = r#"func([len([2]byte{})]byte, [len("]")]byte, [len(`]`)]byte)"#;
        assert_eq!(
            array_shape(complete),
            Some((
                "func([0]byte, [0]byte, [0]byte)".into(),
                vec!["len([2]byte{})", r#"len("]")"#, "len(`]`)"],
            ))
        );
        assert_eq!(array_shape(r#"func([len("]")byte)"#), None);
        assert_eq!(array_shape("func([len([2]byte{})byte)"), None);
    }
}
