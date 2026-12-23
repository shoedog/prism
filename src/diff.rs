use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Type of modification to a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModifyType {
    /// File was added
    Added,
    /// File was modified
    Modified,
    /// File was deleted
    Deleted,
    /// File was renamed
    Renamed,
}

impl ModifyType {
    pub fn code(&self) -> &str {
        match self {
            Self::Added => "A",
            Self::Modified => "M",
            Self::Deleted => "D",
            Self::Renamed => "R",
        }
    }

    pub fn from_code(code: &str) -> Self {
        match code {
            "A" => Self::Added,
            "D" => Self::Deleted,
            "R" => Self::Renamed,
            _ => Self::Modified,
        }
    }
}

/// Diff information for a single file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffInfo {
    pub file_path: String,
    pub modify_type: ModifyType,
    /// Set of 1-indexed line numbers that were changed.
    pub diff_lines: BTreeSet<usize>,
}

/// Parsed unified diff input containing all changed files.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffInput {
    pub files: Vec<DiffInfo>,
}

/// Per file, where a diff deleted text (see [`deletion_anchors`]).
pub type DeletionAnchors = BTreeMap<String, FileAnchors>;

/// Where a diff deleted text of one file, as lines of the new file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileAnchors {
    /// Lines that stand for text the diff only deleted.
    pub lines: BTreeSet<usize>,
    /// The deleted text ended in a decorator or an attribute: the first definition that starts at
    /// or after the line lost it.
    pub next_definition: BTreeSet<usize>,
}

/// A hunk from a unified diff.
#[derive(Debug)]
struct Hunk {
    new_start: usize,
    new_count: usize,
}

impl DiffInput {
    /// Retain only files whose paths are in `filter`. No-op if `filter` is `None`.
    pub fn filter_files(&mut self, filter: Option<&std::collections::HashSet<String>>) {
        if let Some(f) = filter {
            self.files.retain(|info| f.contains(&info.file_path));
        }
    }

    /// Parse a unified diff string into a `DiffInput`.
    pub fn parse_unified_diff(diff_text: &str) -> Self {
        let mut files = Vec::new();
        let mut current: Option<DiffInfo> = None;
        walk_hunks(diff_text, |event| match event {
            HunkEvent::File(path) => {
                files.extend(current.take());
                current = Some(DiffInfo {
                    file_path: path.to_string(),
                    modify_type: ModifyType::Modified,
                    diff_lines: BTreeSet::new(),
                });
            }
            HunkEvent::Added { line } => {
                if let Some(info) = &mut current {
                    info.diff_lines.insert(line);
                }
            }
            _ => {}
        });
        files.extend(current);
        files.retain(|info| !info.diff_lines.is_empty());
        DiffInput { files }
    }

    /// Create a `DiffInput` from a JSON structure.
    ///
    /// Expected format:
    /// ```json
    /// {
    ///   "files": [
    ///     {
    ///       "file_path": "src/main.py",
    ///       "modify_type": "Modified",
    ///       "diff_lines": [10, 11, 12, 25]
    ///     }
    ///   ]
    /// }
    /// ```
    pub fn from_json(json: &str) -> anyhow::Result<Self> {
        Ok(serde_json::from_str(json)?)
    }

    /// Serialize to JSON.
    pub fn to_json(&self) -> anyhow::Result<String> {
        Ok(serde_json::to_string_pretty(self)?)
    }
}

/// One step of [`walk_hunks`].
enum HunkEvent<'a> {
    /// The hunks of this file follow.
    File(&'a str),
    /// An added line, by its number in the new file.
    Added { line: usize },
    /// The text of a deleted line.
    Deleted(&'a str),
    /// A run of changed lines, if there is one, ends before this line of the new file.
    Unchanged { next: usize },
}

/// Walk the hunk lines of a unified diff: the one reader of its line numbers.
///
/// The counts of the hunk header tell a deleted `-- x` or an added `++ x` from the header of the
/// next file. Git's `\ No newline at end of file` marker is a line of neither version.
fn walk_hunks<'a>(diff_text: &'a str, mut visit: impl FnMut(HunkEvent<'a>)) {
    let mut lines = diff_text.lines().peekable();
    // The current hunk, its lines still to come, and the new-file line that comes next.
    let mut hunk: Option<Hunk> = None;
    let (mut old_left, mut new_left, mut next) = (0usize, 0usize, 0usize);
    while let Some(line) = lines.next() {
        let counted = old_left > 0 || new_left > 0;
        // Counts can be wrong in a diff written by hand: a hunk header that follows shows that
        // the line heads a file all the same.
        let heads_file = line.strip_prefix("+++ ").filter(|_| {
            !counted
                || lines
                    .peek()
                    .is_some_and(|following| following.starts_with("@@ "))
        });
        if let Some(path) = heads_file {
            visit(HunkEvent::Unchanged { next });
            visit(HunkEvent::File(path.strip_prefix("b/").unwrap_or(path)));
            (hunk, old_left, new_left) = (None, 0, 0);
            continue;
        }
        if line.starts_with("@@ ") {
            if let Some(header) = parse_hunk_header(line) {
                visit(HunkEvent::Unchanged { next });
                (old_left, new_left) = (parse_old_count(line).unwrap_or(0), header.new_count);
                // A hunk with no new line names the line before the deletion.
                next = header.new_start + usize::from(header.new_count == 0);
                hunk = Some(header);
            }
            continue;
        }
        let Some(header) = &hunk else { continue };
        match line.as_bytes().first() {
            Some(b'+') => {
                if next <= header.new_start + header.new_count {
                    visit(HunkEvent::Added { line: next });
                }
                next += 1;
                new_left = new_left.saturating_sub(1);
            }
            // Past the counts this is a file header or a mail signature.
            Some(b'-') => {
                if counted {
                    visit(HunkEvent::Deleted(&line[1..]));
                }
                old_left = old_left.saturating_sub(1);
            }
            Some(b'\\') => {}
            _ => {
                visit(HunkEvent::Unchanged { next });
                next += 1;
                old_left = old_left.saturating_sub(1);
                new_left = new_left.saturating_sub(1);
            }
        }
    }
    visit(HunkEvent::Unchanged { next });
}

/// Where a unified diff deleted text, as lines of the new file.
///
/// Each maximal run of `-` lines without a `+` line gives the line before the deleted text, and
/// the line after it when the last deleted line is not blank: a guard deleted directly above a
/// function belongs to that function, a whole function deleted with its trailing blank line does
/// not. A run whose deleted text ends in a decorator or an attribute, blank and comment lines
/// after it aside, also names the definition that follows, whether or not the run adds lines. A
/// [`DiffInput`] holds added lines only, so callers that need deletions read them from the diff
/// text; a JSON diff spec has none.
pub fn deletion_anchors(diff_text: &str) -> DeletionAnchors {
    let mut anchors = DeletionAnchors::new();
    let mut file = "";
    let mut run = DeletionRun::default();
    walk_hunks(diff_text, |event| match event {
        HunkEvent::File(path) => file = path,
        HunkEvent::Added { .. } => run.added = true,
        HunkEvent::Deleted(text) => run.delete(text),
        HunkEvent::Unchanged { next } => std::mem::take(&mut run).finish(file, next, &mut anchors),
    });
    anchors
}

/// A maximal run of changed lines.
#[derive(Default)]
struct DeletionRun {
    /// `Some(blank)` once a line was deleted: whether the last deleted line is blank.
    deleted_last_blank: Option<bool>,
    added: bool,
    /// Whether the deleted text so far ends in a decorator, and its brackets still open.
    decorator: bool,
    open: i32,
}

impl DeletionRun {
    fn delete(&mut self, line: &str) {
        let text = line.trim();
        self.deleted_last_blank = Some(text.is_empty());
        let comment = ["//", "/*", "*"].iter().any(|mark| text.starts_with(mark))
            || (text.starts_with('#') && !text.starts_with("#["));
        if self.open <= 0 {
            if text.is_empty() || comment {
                return;
            }
            self.open = 0;
            self.decorator = ["@", "#[", "[["].iter().any(|mark| text.starts_with(mark));
        }
        if self.decorator {
            // Brackets in a string count too: an unbalanced one only keeps the run open.
            self.open += text.matches(['(', '[', '{']).count() as i32;
            self.open -= text.matches([')', ']', '}']).count() as i32;
        }
    }

    /// `next` is the new-file line that follows the run.
    fn finish(self, file: &str, next: usize, anchors: &mut DeletionAnchors) {
        let Some(last_blank) = self.deleted_last_blank else {
            return;
        };
        if self.added && !self.decorator {
            return;
        }
        let at = anchors.entry(file.to_string()).or_default();
        if self.decorator {
            at.next_definition.insert(next);
        }
        if self.added {
            return;
        }
        if next > 1 {
            at.lines.insert(next - 1);
        }
        if !last_blank {
            at.lines.insert(next);
        }
    }
}

fn parse_old_count(line: &str) -> Option<usize> {
    let old = line.strip_prefix("@@ -")?.split(' ').next()?;
    match old.split_once(',') {
        Some((_, count)) => count.parse().ok(),
        None => old.parse::<usize>().ok().map(|_| 1),
    }
}

fn parse_hunk_header(line: &str) -> Option<Hunk> {
    // @@ -old_start,old_count +new_start,new_count @@
    let after_at = line.strip_prefix("@@ ")?;
    let plus_idx = after_at.find('+')?;
    let new_part = &after_at[plus_idx + 1..];
    let end = new_part.find(" @@").unwrap_or(new_part.len());
    let new_part = &new_part[..end];

    let (start, count) = if let Some((s, c)) = new_part.split_once(',') {
        (s.parse::<usize>().ok()?, c.parse::<usize>().ok()?)
    } else {
        (new_part.parse::<usize>().ok()?, 1)
    };

    Some(Hunk {
        new_start: start,
        new_count: count,
    })
}

/// A single block of sliced output.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffBlock {
    pub block_id: usize,
    pub file: String,
    pub modify_type: ModifyType,
    pub diff_lines: BTreeSet<usize>,
    /// Maps filename -> (line_number -> is_diff_line).
    /// `true` means the line is a changed diff line, `false` means context.
    pub file_line_map: BTreeMap<String, BTreeMap<usize, bool>>,
}

impl DiffBlock {
    pub fn new(block_id: usize, file: String, modify_type: ModifyType) -> Self {
        Self {
            block_id,
            file,
            modify_type,
            diff_lines: BTreeSet::new(),
            file_line_map: BTreeMap::new(),
        }
    }

    /// Add a line to the slice. `is_diff` indicates whether it's a changed line.
    pub fn add_line(&mut self, file: &str, line: usize, is_diff: bool) {
        self.file_line_map
            .entry(file.to_string())
            .or_default()
            .insert(line, is_diff);
        if is_diff {
            self.diff_lines.insert(line);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_unified_diff() {
        let diff = r#"diff --git a/src/main.py b/src/main.py
--- a/src/main.py
+++ b/src/main.py
@@ -10,6 +10,8 @@ def foo():
     x = 1
     y = 2
+    z = x + y
+    print(z)
     return x
"#;
        let input = DiffInput::parse_unified_diff(diff);
        assert_eq!(input.files.len(), 1);
        assert_eq!(input.files[0].file_path, "src/main.py");
        assert!(input.files[0].diff_lines.contains(&12));
        assert!(input.files[0].diff_lines.contains(&13));
    }

    fn anchors(diff: &str) -> Vec<(String, Vec<usize>)> {
        deletion_anchors(diff)
            .into_iter()
            .map(|(file, at)| (file, at.lines.into_iter().collect()))
            .collect()
    }

    /// The lines after which a definition lost a decorator.
    fn definitions(hunk: &str) -> Vec<usize> {
        deletion_anchors(&format!("--- a/a.py\n+++ b/a.py\n{hunk}"))
            .remove("a.py")
            .map(|at| at.next_definition.into_iter().collect())
            .unwrap_or_default()
    }

    #[test]
    fn test_deletion_anchors_of_a_decorator() {
        let one = definitions;
        assert_eq!(one("@@ -11,2 +10,0 @@\n-@guard\n-\n"), [11]);
        assert_eq!(one("@@ -11 +11 @@\n-@guard\n+# open\n"), [12]);
        assert_eq!(
            one("@@ -11,4 +10,0 @@\n-@guard(\n-    'a',\n-)\n-# b\n"),
            [11]
        );
        assert_eq!(one("@@ -11 +10,0 @@\n-  #[guard]\n"), [11]);
        // Whose decorator it was is not asked, and no bracket is counted.
        assert_eq!(
            one("@@ -11,3 +10,0 @@\n-@guard\n-def f():\n-    pass\n"),
            [11]
        );
        assert_eq!(
            one("@@ -11,3 +11 @@\n-@guard(\n-    \"write)\",\n-)\n+# open\n"),
            [12]
        );
        assert!(one("@@ -11,2 +10,0 @@\n-# @guard\n-x = 1\n").is_empty());
        assert!(one("@@ -11 +11 @@\n-x = 1\n+x = 2\n").is_empty());
    }

    #[test]
    fn test_deletion_anchors_with_and_without_context() {
        let head = "--- a/a.py\n+++ b/a.py\n";
        let one = |hunk: &str| anchors(&format!("{head}{hunk}"));
        let at = |lines: &[usize]| vec![("a.py".to_string(), lines.to_vec())];
        // New lines 10 and 11 surround the deleted text, however the hunk is written.
        assert_eq!(one("@@ -10,3 +10,2 @@\n a\n-gone\n b\n"), at(&[10, 11]));
        assert_eq!(one("@@ -11 +10,0 @@\n-gone\n"), at(&[10, 11]));
        // The last deleted line is blank: the text below is not touched.
        assert_eq!(one("@@ -11,2 +10,0 @@\n-gone\n-\n"), at(&[10]));
        // Deleted at the top of the file: there is no line before.
        assert_eq!(one("@@ -1 +0,0 @@\n-gone\n"), at(&[1]));
        // Two runs of one hunk, the first replaced and the second only deleted.
        assert_eq!(
            one("@@ -1,5 +1,4 @@\n a\n-old\n+new\n b\n-gone\n c\n"),
            at(&[3, 4])
        );
    }

    #[test]
    fn test_deletion_anchors_ignore_additions_and_headers() {
        let replaced =
            "--- a/a.py\n+++ b/a.py\n@@ -3 +3 @@\n-old\n\\ No newline at end of file\n+new\n";
        assert!(anchors(replaced).is_empty());
        // The next file's `---` header follows an exhausted hunk: it is no deletion.
        let two = "--- a/a.py\n+++ b/a.py\n@@ -3,0 +4 @@\n+new\ndiff --git a/b.py b/b.py\n--- a/b.py\n+++ b/b.py\n@@ -5 +4,0 @@\n-gone\n";
        assert_eq!(anchors(two), [("b.py".to_string(), vec![4, 5])]);
        assert!(anchors("{\"files\": []}").is_empty());
    }

    fn added(diff: &str) -> Vec<usize> {
        let files = DiffInput::parse_unified_diff(diff).files;
        files.into_iter().flat_map(|f| f.diff_lines).collect()
    }

    #[test]
    fn test_no_newline_marker_is_no_line_of_the_new_file() {
        // `git diff` of a file whose last line changed, without a newline before or after.
        let marker = "\\ No newline at end of file\n";
        let hunk = format!("@@ -1,2 +1,3 @@\n a\n-old\n{marker}+new\n+last\n{marker}");
        let diff = format!("--- a/a.py\n+++ b/a.py\n{hunk}");
        assert_eq!(added(&diff), [2, 3]);
    }

    #[test]
    fn test_added_line_that_looks_like_a_file_header() {
        // The added text is `++ i;`, not the header of a file named `i;`.
        let diff = "--- a/a.c\n+++ b/a.c\n@@ -1,2 +1,4 @@\n a\n+++ i;\n+b\n c\n";
        assert_eq!(added(diff), [2, 3]);
    }

    /// While a hunk owes rows, a row that looks like a header is a row.
    #[test]
    fn test_hunk_counts_decide_what_is_a_row() {
        let head = "--- a/a.js\n+++ b/a.js\n";
        let next = "@@ -9 +10 @@\n-old\n+new\n";
        let one = |hunk: &str| added(&format!("{head}{hunk}{next}"));
        assert_eq!(one("@@ -1,0 +2 @@\n+++ i;\n"), [2, 10]);
        assert_eq!(one("@@ -2 +2 @@\n--- i;\n+++ i;\n"), [2, 10]);
        assert_eq!(one("@@ -2 +1,0 @@\n--- i;\n"), [10]);
        // Counts written by hand that promise more rows: the header of a file ends the hunk.
        for header in ["", "diff --git a/b.js b/b.js\n"] {
            let text = format!(
                "{head}@@ -1,9 +1,9 @@\n x\n+y\n{header}--- a/b.js\n+++ b/b.js\n@@ -3,0 +4 @@\n+z\n"
            );
            let parsed = DiffInput::parse_unified_diff(&text);
            let of = |f: &DiffInfo| (f.file_path.clone(), Vec::from_iter(f.diff_lines.clone()));
            assert_eq!(
                parsed.files.iter().map(of).collect::<Vec<_>>(),
                [("a.js".to_string(), vec![2]), ("b.js".to_string(), vec![4])]
            );
        }
    }

    #[test]
    fn test_parse_hunk_header() {
        let hunk = parse_hunk_header("@@ -10,6 +10,8 @@ def foo():").unwrap();
        assert_eq!(hunk.new_start, 10);
        assert_eq!(hunk.new_count, 8);
    }

    #[test]
    fn test_filter_files() {
        let mut input = DiffInput {
            files: vec![
                DiffInfo {
                    file_path: "src/auth.py".to_string(),
                    modify_type: ModifyType::Modified,
                    diff_lines: BTreeSet::from([10, 11]),
                },
                DiffInfo {
                    file_path: "src/api/client.py".to_string(),
                    modify_type: ModifyType::Modified,
                    diff_lines: BTreeSet::from([5]),
                },
                DiffInfo {
                    file_path: "src/utils.py".to_string(),
                    modify_type: ModifyType::Modified,
                    diff_lines: BTreeSet::from([20]),
                },
            ],
        };

        let filter: std::collections::HashSet<String> = ["src/auth.py", "src/api/client.py"]
            .iter()
            .map(|s| s.to_string())
            .collect();

        input.filter_files(Some(&filter));

        assert_eq!(input.files.len(), 2);
        assert!(input.files.iter().any(|f| f.file_path == "src/auth.py"));
        assert!(input
            .files
            .iter()
            .any(|f| f.file_path == "src/api/client.py"));
        assert!(!input.files.iter().any(|f| f.file_path == "src/utils.py"));
    }

    #[test]
    fn test_filter_files_none_keeps_all() {
        let mut input = DiffInput {
            files: vec![
                DiffInfo {
                    file_path: "src/auth.py".to_string(),
                    modify_type: ModifyType::Modified,
                    diff_lines: BTreeSet::from([1]),
                },
                DiffInfo {
                    file_path: "src/utils.py".to_string(),
                    modify_type: ModifyType::Modified,
                    diff_lines: BTreeSet::from([2]),
                },
            ],
        };
        input.filter_files(None);
        assert_eq!(input.files.len(), 2);
    }
}
