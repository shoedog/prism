//! `+++` headers: what a quoted path decodes to, and where the deleted lines of a header without a
//! path go (#1165 point 1).

use super::*;

#[test]
fn escapes_of_a_quoted_path() {
    let rows: [(&str, Option<&str>); 24] = [
        // Every escape git writes.
        (r#""b/a\\b.py""#, Some("a\\b.py")),
        (r#""b/a\"b.py""#, Some("a\"b.py")),
        (r#""b/a\tb.py""#, Some("a\tb.py")),
        (r#""b/a\nb.py""#, Some("a\nb.py")),
        (r#""b/a\rb.py""#, Some("a\rb.py")),
        (r#""b/a\ab.py""#, Some("a\u{7}b.py")),
        (r#""b/a\bb.py""#, Some("a\u{8}b.py")),
        (r#""b/a\fb.py""#, Some("a\u{c}b.py")),
        (r#""b/a\vb.py""#, Some("a\u{b}b.py")),
        (r#""b/caf\303\251.py""#, Some("café.py")),
        // An octal escape ends after three digits, or at the first byte that is no octal digit.
        (r#""b/a\0011.py""#, Some("a\u{1}1.py")),
        (r#""b/a\18.py""#, Some("a\u{1}8.py")),
        (r#""b/a\1""#, Some("a\u{1}")),
        // Without the `b/` prefix, and with the timestamp of `diff -u`.
        (r#""a b.py""#, Some("a b.py")),
        ("\"b/a.py\"\t2026-12-23", Some("a.py")),
        // Refused: no path.
        (r#""b/a\400.py""#, None),
        (r#""b/a\351.py""#, None),
        (r#""b/a\q.py""#, None),
        (r#""b/a.py"#, None),
        (r#""b/a.py\"#, None),
        (r#""b/a.py" x"#, None),
        (r#""b/""#, None),
        (r#""/dev/null""#, None),
        ("/dev/null\t1970-01-01", None),
    ];
    for (raw, path) in rows {
        let got = resolve_plus_header_path(raw, &SectionMeta::default());
        assert_eq!(got.as_deref(), path, "{raw}");
    }
}

/// `prev.py`, a file with the header `plus`, and `next.py`.
fn patch(plus: &str) -> String {
    format!(
        "--- a/prev.py\n+++ b/prev.py\n@@ -1 +1,2 @@\n x = 1\n+y = 2\n\
         --- a/bad.py\n{plus}\n@@ -1,2 +0,0 @@\n-@guard\n-gone = 1\n\
         --- a/next.py\n+++ b/next.py\n@@ -5 +4,0 @@\n-old = 1\n"
    )
}

/// The lines deleted under a header without a path are kept under `/dev/null`: the taint review
/// reads the words of every deleted line. No file of the new tree gets a line from them.
#[test]
fn deleted_lines_of_a_header_without_a_path_are_kept() {
    for plus in [
        "+++ /dev/null",
        "+++ /dev/null\t1970-01-01 00:00:00.000000000 +0000",
        "+++ \"/dev/null\"",
        "+++ \"b/unterminated.py",
        "+++ \"b/non_utf8_\\351.py\"",
    ] {
        let anchors = deletion_anchors(&patch(plus));
        let files: Vec<&str> = anchors.keys().map(String::as_str).collect();
        assert_eq!(files, ["/dev/null", "next.py"], "{plus}");
        assert_eq!(anchors["/dev/null"].deleted, "@guard\ngone = 1\n", "{plus}");
        assert_eq!(anchors["next.py"].deleted, "old = 1\n", "{plus}");
        assert_eq!(anchors["next.py"].lines, BTreeSet::from([4, 5]), "{plus}");
        let files = DiffInput::parse_unified_diff(&patch(plus)).files;
        let files: Vec<&str> = files.iter().map(|f| f.file_path.as_str()).collect();
        assert_eq!(files, ["prev.py"], "{plus}");
    }
}

#[test]
fn two_deleted_files_keep_the_lines_of_both() {
    let one = |name: &str| format!("--- a/{name}.py\n+++ /dev/null\n@@ -1 +0,0 @@\n-{name} = 1\n");
    let anchors = deletion_anchors(&format!("{}{}", one("first"), one("second")));
    assert_eq!(anchors["/dev/null"].deleted, "first = 1\nsecond = 1\n");
}
