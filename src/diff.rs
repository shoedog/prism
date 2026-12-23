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

/// Per file, the new-file lines that stand for text a diff only deleted (see
/// [`deletion_anchors`]).
pub type DeletionAnchors = BTreeMap<String, BTreeSet<usize>>;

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
        let mut current_file: Option<String> = None;
        let mut current_lines: BTreeSet<usize> = BTreeSet::new();
        let mut current_hunk: Option<Hunk> = None;
        let mut line_offset: usize = 0;

        for line in diff_text.lines() {
            if line.starts_with("+++ b/") || line.starts_with("+++ ") {
                // Flush previous file
                if let Some(file) = current_file.take() {
                    if !current_lines.is_empty() {
                        files.push(DiffInfo {
                            file_path: file,
                            modify_type: ModifyType::Modified,
                            diff_lines: std::mem::take(&mut current_lines),
                        });
                    }
                }
                let path = line
                    .strip_prefix("+++ b/")
                    .or_else(|| line.strip_prefix("+++ "))
                    .unwrap_or(line)
                    .to_string();
                current_file = Some(path);
                current_hunk = None;
            } else if line.starts_with("@@ ") {
                // Parse hunk header: @@ -old_start,old_count +new_start,new_count @@
                if let Some(hunk) = parse_hunk_header(line) {
                    line_offset = 0;
                    current_hunk = Some(hunk);
                }
            } else if current_hunk.is_some() {
                let hunk = current_hunk.as_ref().unwrap();
                if line.starts_with('+') {
                    let line_num = hunk.new_start + line_offset;
                    if line_num <= hunk.new_start + hunk.new_count {
                        current_lines.insert(line_num);
                    }
                    line_offset += 1;
                } else if line.starts_with('-') {
                    // Deleted line: don't increment new-file offset
                } else {
                    // Context line
                    line_offset += 1;
                }
            }
        }

        // Flush last file
        if let Some(file) = current_file {
            if !current_lines.is_empty() {
                files.push(DiffInfo {
                    file_path: file,
                    modify_type: ModifyType::Modified,
                    diff_lines: current_lines,
                });
            }
        }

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

/// Where a unified diff deleted lines and added none in their place, as lines of the new file.
///
/// Each maximal run of `-` lines without a `+` line gives the line before the deleted text, and
/// the line after it when the last deleted line is not blank: a decorator or a guard deleted
/// directly above a function belongs to that function, a whole function deleted with its
/// trailing blank line does not. A [`DiffInput`] holds added lines only, so callers that need
/// deletions read them from the diff text; a JSON diff spec has none.
pub fn deletion_anchors(diff_text: &str) -> DeletionAnchors {
    let mut anchors = DeletionAnchors::new();
    let mut file: Option<&str> = None;
    // Lines of the current hunk still to come, so a file header is never read as a deletion.
    let (mut old_left, mut new_left) = (0usize, 0usize);
    let mut next_new = 0usize;
    let mut run = DeletionRun::default();
    for line in diff_text.lines() {
        if old_left == 0 && new_left == 0 {
            run.finish(file, next_new, &mut anchors);
            if let Some(path) = line.strip_prefix("+++ ") {
                file = Some(path.strip_prefix("b/").unwrap_or(path));
            } else if let Some((old, hunk)) = parse_old_count(line).zip(parse_hunk_header(line)) {
                (old_left, new_left) = (old, hunk.new_count);
                // A hunk with no new line names the line before the deletion.
                next_new = hunk.new_start + usize::from(hunk.new_count == 0);
            }
            continue;
        }
        match line.as_bytes().first() {
            Some(b'-') => {
                old_left = old_left.saturating_sub(1);
                run.deleted_last_blank = Some(line[1..].trim().is_empty());
            }
            Some(b'+') => {
                new_left = new_left.saturating_sub(1);
                next_new += 1;
                run.added = true;
            }
            Some(b'\\') => {} // "\ No newline at end of file"
            _ => {
                run.finish(file, next_new, &mut anchors);
                old_left = old_left.saturating_sub(1);
                new_left = new_left.saturating_sub(1);
                next_new += 1;
            }
        }
    }
    run.finish(file, next_new, &mut anchors);
    anchors
}

/// A maximal run of changed lines.
#[derive(Default)]
struct DeletionRun {
    /// `Some(blank)` once a line was deleted: whether the last deleted line is blank.
    deleted_last_blank: Option<bool>,
    added: bool,
}

impl DeletionRun {
    /// `next_new` is the new-file line that follows the run.
    fn finish(&mut self, file: Option<&str>, next_new: usize, anchors: &mut DeletionAnchors) {
        let run = std::mem::take(self);
        let (Some(last_blank), false, Some(file)) = (run.deleted_last_blank, run.added, file)
        else {
            return;
        };
        let lines = anchors.entry(file.to_string()).or_default();
        if next_new > 1 {
            lines.insert(next_new - 1);
        }
        if !last_blank {
            lines.insert(next_new);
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
            .map(|(file, lines)| (file, lines.into_iter().collect()))
            .collect()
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
