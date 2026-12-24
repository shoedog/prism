//! #1165 point 5: what the text format says when no file is reviewed.

use std::fs;
use tempfile::TempDir;

const HEAD: &str = "diff --git a/app.py b/app.py\n--- a/app.py\n+++ b/app.py\n";
const NOTHING_ADDED: &str = "Note: the diff adds no lines in supported files.";
const ONLY_DELETED: &str =
    "Note: the diff adds no lines in supported files; deleted lines alone are not reviewed.";
const FILTERED: &str = "Note: --files selects no supported file that the diff adds lines to.";
/// A JSON diff spec selects lines; whether they were added is not known.
const NOTHING_SELECTED: &str = "Note: the diff spec selects no lines in supported files.";
const SPEC_FILTERED: &str =
    "Note: --files selects no supported file that the diff spec selects lines in.";

/// The `Note:` lines on stderr, after checking that the run succeeds and prints nothing else.
fn notes(diff: &str, extra: &[&str]) -> Vec<String> {
    let tmp = TempDir::new().unwrap();
    fs::write(tmp.path().join("app.py"), "a = 1\nb = 2\n").unwrap();
    let path = tmp.path().join("change.diff");
    fs::write(&path, diff).unwrap();
    let mut cmd = crate::prism_bin().unwrap();
    cmd.arg("--repo").arg(tmp.path()).arg("--diff").arg(&path);
    cmd.args(["--algorithm", "thin"]).args(extra);
    let out = cmd.output().unwrap();
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(out.status.success(), "{stderr}");
    let notes: Vec<String> = stderr
        .lines()
        .filter(|line| line.starts_with("Note:"))
        .map(str::to_string)
        .collect();
    assert_eq!(notes.is_empty(), !out.stdout.is_empty(), "{stderr}");
    notes
}

#[test]
fn the_note_says_why_nothing_is_reviewed() {
    let added = format!("{HEAD}@@ -1 +1,2 @@\n a = 1\n+b = 2\n");
    let deleted = format!("{HEAD}@@ -1,3 +1,2 @@\n a = 1\n-gone = 1\n b = 2\n");
    let mode = "diff --git a/app.py b/app.py\nold mode 100644\nnew mode 100755\n";
    let renamed = "diff --git a/old.py b/app.py\nsimilarity index 100%\nrename from old.py\nrename to app.py\n";
    let removed = "--- a/old.py\n+++ /dev/null\n@@ -1 +0,0 @@\n-gone = 1\n";
    let unsupported = "--- a/notes.txt\n+++ b/notes.txt\n@@ -0,0 +1 @@\n+hello\n";
    let both = format!("{unsupported}{deleted}");
    let json = r#"{"files":[{"file_path":"app.py","modify_type":"Modified","diff_lines":[2]}]}"#;
    let json_lineless =
        r#"{"files":[{"file_path":"app.py","modify_type":"Modified","diff_lines":[]}]}"#;
    let other: &[&str] = &["--files", "other.py"];
    let rows: [(&str, &str, &[&str], &str); 13] = [
        ("empty", "", &[], NOTHING_ADDED),
        ("mode only", mode, &[], NOTHING_ADDED),
        ("rename only", renamed, &[], NOTHING_ADDED),
        ("unsupported only", unsupported, &[], NOTHING_ADDED),
        (
            "json without files",
            r#"{"files":[]}"#,
            &[],
            NOTHING_SELECTED,
        ),
        ("lines deleted", &deleted, &[], ONLY_DELETED),
        ("file deleted", removed, &[], ONLY_DELETED),
        (
            "unsupported added, supported deleted",
            &both,
            &[],
            ONLY_DELETED,
        ),
        ("filtered out", &added, other, FILTERED),
        ("json filtered out", json, other, SPEC_FILTERED),
        // Without the filter there would be nothing to review either: the filter is not the reason.
        ("lines deleted, filtered", &deleted, other, ONLY_DELETED),
        ("unsupported, filtered", unsupported, other, NOTHING_ADDED),
        (
            "json without lines, filtered",
            json_lineless,
            other,
            NOTHING_SELECTED,
        ),
    ];
    for (row, diff, extra, note) in rows {
        assert_eq!(notes(diff, extra), [note], "{row}");
    }
    assert!(notes(&added, &[]).is_empty());
    assert!(notes(&added, &["--files", "app.py"]).is_empty());
}
