use serde::{Deserialize, Serialize};
use std::borrow::Cow;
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
    /// The deleted text held a decorator or an attribute: the first definition that starts at or
    /// after the line may have lost it.
    pub next_definition: BTreeSet<usize>,
    /// Every deleted line, replaced ones included.
    pub deleted: String,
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
            HunkEvent::File { path, .. } => {
                files.extend(current.take());
                current = path.map(|file_path| DiffInfo {
                    file_path: file_path.into_owned(),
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

/// Destination file mode and blob OID recorded in a `diff --git` section header.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GitPatchTarget {
    /// Destination Git file mode (for example `"100644"`, `"100755"`, `"120000"`, `"160000"`).
    pub mode: Option<String>,
    /// Destination Git blob OID from `index <old>..<new>` (lowercase/uppercase hex).
    pub oid: Option<String>,
}

/// One step of [`walk_hunks`].
enum HunkEvent<'a> {
    /// The hunks of this file follow (`None` for `/dev/null` or a malformed/non-UTF-8 header).
    File {
        path: Option<Cow<'a, str>>,
        git_section: bool,
        target_mode: Option<&'a str>,
        target_oid: Option<&'a str>,
    },
    /// Combined merge diff header (`diff --cc`, `diff --combined`, or `@@@ -`).
    CombinedDiff,
    /// An added line, by its number in the new file.
    Added { line: usize },
    /// The text of a deleted line.
    Deleted(&'a str),
    /// A run of changed lines, if there is one, ends before this line of the new file.
    Unchanged { next: usize },
}

#[derive(Default)]
struct SectionMeta<'a> {
    in_git_section: bool,
    git_has_ab_prefix: bool,
    seen_plus: bool,
    rename_or_copy_to: Option<Cow<'a, str>>,
    minus_header: Option<(Cow<'a, str>, bool)>,
    target_mode: Option<&'a str>,
    target_oid: Option<&'a str>,
}

/// Decode a raw `--- ` or `+++ ` header payload into `(path, had_timestamp)`.
///
/// Decodes C-quoted paths (`"b/dir\twith\ttab/foo.py"`, including standard backslash and 3-digit
/// octal UTF-8 byte escapes) and strips any trailing tab-separated POSIX `diff -u` timestamp.
/// Does NOT strip `a/` or `b/` prefixes; prefix stripping is decided jointly from the section's
/// `diff --git`, `--- `, and `+++ ` headers in [`resolve_plus_header_path`].
fn decode_header_raw(raw: &str) -> Option<(Cow<'_, str>, bool)> {
    if let Some(rest) = raw.strip_prefix('"') {
        let mut bytes = Vec::with_capacity(rest.len());
        let src = rest.as_bytes();
        let mut i = 0;
        let mut closed_at = None;
        while i < src.len() {
            match src[i] {
                b'"' => {
                    closed_at = Some(i);
                    break;
                }
                b'\\' => {
                    i += 1;
                    if i >= src.len() {
                        return None;
                    }
                    match src[i] {
                        b'\\' => bytes.push(b'\\'),
                        b'"' => bytes.push(b'"'),
                        b't' => bytes.push(b'\t'),
                        b'n' => bytes.push(b'\n'),
                        b'r' => bytes.push(b'\r'),
                        b'a' => bytes.push(0x07),
                        b'b' => bytes.push(0x08),
                        b'f' => bytes.push(0x0c),
                        b'v' => bytes.push(0x0b),
                        d @ b'0'..=b'7' => {
                            let mut val = u32::from(d - b'0');
                            for _ in 0..2 {
                                if i + 1 < src.len() && (b'0'..=b'7').contains(&src[i + 1]) {
                                    i += 1;
                                    val = (val << 3) | u32::from(src[i] - b'0');
                                } else {
                                    break;
                                }
                            }
                            if val > 0xff {
                                return None;
                            }
                            bytes.push(val as u8);
                        }
                        _ => return None,
                    }
                    i += 1;
                }
                b => {
                    bytes.push(b);
                    i += 1;
                }
            }
        }
        let close_idx = closed_at?;
        let suffix = &rest[close_idx + 1..];
        if !suffix.is_empty() && !suffix.starts_with('\t') {
            return None;
        }
        let decoded = String::from_utf8(bytes).ok()?;
        (!decoded.is_empty()).then_some((Cow::Owned(decoded), suffix.starts_with('\t')))
    } else {
        let (path, had_ts) = match raw.split_once('\t') {
            Some((p, _)) => (p, true),
            None => (raw, false),
        };
        (!path.is_empty()).then_some((Cow::Borrowed(path), had_ts))
    }
}

/// Resolve the repository-relative destination path from a `+++ ` header payload using the
/// surrounding section metadata so synthetic Git `b/` prefixes are stripped while real `b/`
/// directories in plain POSIX `diff -u` or `git diff --no-prefix` patches are preserved.
///
/// Returns `None` for `/dev/null` (deleted file) and for malformed or non-UTF-8 quoted headers, so
/// that no line is given to a wrong file: `parse_unified_diff` drops the lines below such a header,
/// [`deletion_anchors`] keeps the deleted ones under [`NO_FILE`].
fn resolve_plus_header_path<'a>(raw_plus: &'a str, meta: &SectionMeta<'a>) -> Option<Cow<'a, str>> {
    let (decoded, plus_had_ts) = decode_header_raw(raw_plus)?;
    if decoded.as_ref() == "/dev/null" {
        return None;
    }
    if let Some(dest) = &meta.rename_or_copy_to {
        return Some(dest.clone());
    }
    let strip_b = match &meta.minus_header {
        Some((minus_path, minus_had_ts)) => {
            if meta.in_git_section {
                meta.git_has_ab_prefix
                    && (minus_path.starts_with("a/") || minus_path.as_ref() == "/dev/null")
                    && decoded.starts_with("b/")
            } else {
                // Timestamped headers can still use paired a/ and b/ labels, and `hg diff` puts
                // b/ on a new file. Only an old path that is no a/ twin shows that b/ is a real
                // directory, as in b/module.py.orig to b/module.py.
                match (minus_path.strip_prefix("a/"), decoded.strip_prefix("b/")) {
                    (Some(old), Some(new)) => old == new || !minus_had_ts && !plus_had_ts,
                    _ => minus_path.as_ref() == "/dev/null",
                }
            }
        }
        None => !meta.in_git_section || meta.git_has_ab_prefix,
    };
    if strip_b {
        match decoded {
            Cow::Borrowed(s) => {
                let stripped = s.strip_prefix("b/").unwrap_or(s);
                (!stripped.is_empty()).then_some(Cow::Borrowed(stripped))
            }
            Cow::Owned(mut s) => {
                if let Some(stripped) = s.strip_prefix("b/") {
                    s = stripped.to_owned();
                }
                (!s.is_empty()).then_some(Cow::Owned(s))
            }
        }
    } else {
        Some(decoded)
    }
}

/// Whether `diff_text` contains a Git combined merge diff (`diff --cc`, `diff --combined`, or
/// top-level `@@@ -` hunk headers), which unified-diff hunk parsing does not support.
pub fn contains_combined_merge_diff(diff_text: &str) -> bool {
    if diff_text.trim_start().starts_with('{') {
        return false;
    }
    let mut found = false;
    walk_hunks(diff_text, |event| {
        if matches!(event, HunkEvent::CombinedDiff) {
            found = true;
        }
    });
    found
}

/// Extract destination file modes and blob OIDs for each `diff --git` file section with a
/// non-`/dev/null` `+++ ` target path, using the same header decoder and hunk row counter as
/// [`DiffInput::parse_unified_diff`] and [`deletion_anchors`].
pub fn git_patch_targets(diff_text: &str) -> BTreeMap<String, GitPatchTarget> {
    let mut targets: BTreeMap<String, GitPatchTarget> = BTreeMap::new();
    walk_hunks(diff_text, |event| {
        if let HunkEvent::File {
            path: Some(path),
            git_section: true,
            target_mode,
            target_oid,
        } = event
        {
            let next = GitPatchTarget {
                mode: target_mode.map(str::to_owned),
                oid: target_oid.map(str::to_owned),
            };
            match targets.entry(path.into_owned()) {
                std::collections::btree_map::Entry::Vacant(slot) => {
                    slot.insert(next);
                }
                std::collections::btree_map::Entry::Occupied(mut slot) => {
                    if *slot.get() != next {
                        // Conflicting duplicate target sections fail closed during snapshot verification.
                        slot.insert(GitPatchTarget {
                            mode: next.mode.or_else(|| slot.get().mode.clone()),
                            oid: None,
                        });
                    }
                }
            }
        }
    });
    targets
}

/// Walk the hunk lines of a unified diff: the one reader of its line numbers.
///
/// While the counts of the hunk header owe rows, a line is a row, a deleted `-- x` and an added
/// `++ x` included. Git's `\ No newline at end of file` marker is a line of neither version.
fn walk_hunks<'a>(diff_text: &'a str, mut visit: impl FnMut(HunkEvent<'a>)) {
    let lines: Vec<&str> = diff_text.lines().collect();
    // The current hunk, its lines still to come, and the new-file line that comes next.
    let mut hunk: Option<Hunk> = None;
    let mut meta = SectionMeta::default();
    let (mut old_left, mut new_left, mut next) = (0usize, 0usize, 0usize);
    for (at, &line) in lines.iter().enumerate() {
        if ends_early(&lines[at..], (old_left, new_left)) {
            visit(HunkEvent::Unchanged { next });
            (hunk, old_left, new_left) = (None, 0, 0);
            meta = SectionMeta::default();
        }
        let counted = old_left > 0 || new_left > 0;
        if !counted {
            if let Some(rest) = line.strip_prefix("diff --git ") {
                visit(HunkEvent::Unchanged { next });
                hunk = None;
                meta = SectionMeta {
                    in_git_section: true,
                    git_has_ab_prefix: rest.starts_with("a/") || rest.starts_with("\"a/"),
                    ..SectionMeta::default()
                };
                continue;
            }
            if line.starts_with("diff --cc ")
                || line.starts_with("diff --combined ")
                || line.starts_with("@@@ -")
            {
                visit(HunkEvent::Unchanged { next });
                visit(HunkEvent::CombinedDiff);
                hunk = None;
                meta = SectionMeta::default();
                continue;
            }
            if meta.in_git_section && hunk.is_none() && !meta.seen_plus {
                if line.starts_with("Binary files ") {
                    meta = SectionMeta::default();
                    continue;
                }
                if let Some(raw_dest) = line
                    .strip_prefix("rename to ")
                    .or_else(|| line.strip_prefix("copy to "))
                {
                    meta.rename_or_copy_to = decode_header_raw(raw_dest).map(|(p, _)| p);
                    continue;
                }
                if let Some(mode) = line
                    .strip_prefix("new file mode ")
                    .or_else(|| line.strip_prefix("new mode "))
                {
                    meta.target_mode = Some(mode.trim());
                    continue;
                }
                if let Some(rest) = line.strip_prefix("index ") {
                    let mut parts = rest.split_whitespace();
                    if let Some(oids) = parts.next() {
                        if let Some((_, new_oid)) = oids.split_once("..") {
                            if !new_oid.is_empty() && new_oid.bytes().all(|b| b.is_ascii_hexdigit())
                            {
                                meta.target_oid = Some(new_oid);
                            }
                        }
                    }
                    if let Some(mode) = parts.next() {
                        if meta.target_mode.is_none() {
                            meta.target_mode = Some(mode);
                        }
                    }
                    continue;
                }
            }
            if let Some(raw_minus) = line.strip_prefix("--- ") {
                visit(HunkEvent::Unchanged { next });
                if hunk.is_some() || meta.seen_plus {
                    // Starting a new non-`diff --git` file section after an earlier section.
                    meta = SectionMeta::default();
                }
                hunk = None;
                meta.minus_header = decode_header_raw(raw_minus);
                continue;
            }
            if let Some(raw_plus) = line.strip_prefix("+++ ") {
                visit(HunkEvent::Unchanged { next });
                let path = resolve_plus_header_path(raw_plus, &meta);
                meta.seen_plus = true;
                visit(HunkEvent::File {
                    path,
                    git_section: meta.in_git_section,
                    target_mode: meta.target_mode,
                    target_oid: meta.target_oid,
                });
                hunk = None;
                continue;
            }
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

/// Whether the header of the next file starts at `lines[0]` although rows are owed: the counts of a
/// diff written by hand can be wrong. The three lines `--- x`, `+++ y`, `@@ ..` are two rows and a
/// hunk header when exactly those two rows are owed.
fn ends_early(lines: &[&str], owed: (usize, usize)) -> bool {
    let starts = |at: usize, mark: &str| lines.get(at).is_some_and(|line| line.starts_with(mark));
    let header = starts(0, "--- ") && starts(1, "+++ ") && starts(2, "@@ ");
    owed != (0, 0)
        && (starts(0, "diff --git ")
            || starts(0, "diff --cc ")
            || starts(0, "diff --combined ")
            || header && owed != (1, 1))
}

/// The key of [`DeletionAnchors`] for lines deleted under a header that names no file of the new
/// tree: a deleted file, or a header that cannot be read as a path.
pub const NO_FILE: &str = "/dev/null";

/// Where a unified diff deleted text, as lines of the new file.
///
/// Each maximal run of `-` lines without a `+` line gives the line before the deleted text, and
/// the line after it when the last deleted line is not blank: a guard deleted directly above a
/// function belongs to that function, a whole function deleted with its trailing blank line does
/// not. A run that deletes a line starting with `@` or `#[` also names the definition that follows,
/// whether or not the run adds lines and whoever the decorator belonged to. The deleted text is
/// kept too, also that of a deleted file, under the key `/dev/null`: the taint review looks for the
/// name of a function in every deleted line. A [`DiffInput`] holds added lines only, so callers that
/// need deletions read them from the diff text; a JSON diff spec has none.
pub fn deletion_anchors(diff_text: &str) -> DeletionAnchors {
    let mut anchors = DeletionAnchors::new();
    let mut file: Option<Cow<'_, str>> = None;
    let mut run = DeletionRun::default();
    walk_hunks(diff_text, |event| match event {
        HunkEvent::File { path, .. } => file = path,
        HunkEvent::CombinedDiff => file = None,
        HunkEvent::Added { .. } => run.added = true,
        HunkEvent::Deleted(text) => run.deleted.push(text),
        HunkEvent::Unchanged { next } => {
            let file = file.as_deref().unwrap_or(NO_FILE);
            std::mem::take(&mut run).finish(file, next, &mut anchors);
        }
    });
    anchors
}

/// A maximal run of changed lines.
#[derive(Default)]
struct DeletionRun<'a> {
    deleted: Vec<&'a str>,
    added: bool,
}

impl DeletionRun<'_> {
    /// `next` is the new-file line that follows the run.
    fn finish(self, file: &str, next: usize, anchors: &mut DeletionAnchors) {
        let Some(last) = self.deleted.last() else {
            return;
        };
        let at = anchors.entry(file.to_string()).or_default();
        for line in &self.deleted {
            at.deleted.push_str(line);
            at.deleted.push('\n');
            if line.trim_start().starts_with('@') || line.trim_start().starts_with("#[") {
                at.next_definition.insert(next);
            }
        }
        if self.added {
            return;
        }
        if next > 1 {
            at.lines.insert(next - 1);
        }
        if !last.trim().is_empty() {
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
mod plus_header_tests;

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

    #[test]
    fn conflicting_patch_targets_discard_the_oid_but_keep_the_known_mode() {
        let section = |metadata| {
            format!("diff --git a/a.py b/a.py\n{metadata}\n--- a/a.py\n+++ b/a.py\n@@ -1 +1 @@\n-x = 0\n+x = 1\n")
        };
        let first = section("index 1111111..2222222 100644");
        let identical = git_patch_targets(&format!("{first}{first}"));
        assert_eq!(identical["a.py"].oid.as_deref(), Some("2222222"));

        let second = section("index 1111111..3333333");
        let conflicting = git_patch_targets(&format!("{first}{second}"));
        assert_eq!(conflicting["a.py"].mode.as_deref(), Some("100644"));
        assert_eq!(conflicting["a.py"].oid, None);
    }

    #[test]
    fn binary_section_does_not_supply_metadata_to_following_text_patch() {
        let patch = "\
diff --git a/a.bin b/a.bin
index 1111111..2222222 100644
Binary files a/a.bin and b/a.bin differ
--- b/next.py.orig
+++ b/next.py
@@ -1 +1 @@
-x = 0
+x = 1
";
        let parsed = DiffInput::parse_unified_diff(patch);
        assert_eq!(parsed.files.len(), 1);
        assert_eq!(parsed.files[0].file_path, "b/next.py");
        assert!(git_patch_targets(patch).is_empty());
    }

    #[test]
    fn explicit_new_mode_takes_precedence_over_the_index_mode() {
        let patch = "\
diff --git a/a.py b/a.py
new mode 100755
index 1111111..2222222 100644
--- a/a.py
+++ b/a.py
@@ -1 +1 @@
-x = 0
+x = 1
";
        let targets = git_patch_targets(patch);
        assert_eq!(targets["a.py"].mode.as_deref(), Some("100755"));
        assert_eq!(targets["a.py"].oid.as_deref(), Some("2222222"));
    }

    #[test]
    fn combined_boundary_drops_the_previous_deletion_anchor_path() {
        let patch = "\
--- a/prev.py
+++ b/prev.py
@@ -1,2 +1 @@
-old = 1
 still_here = 2
diff --cc merged.py
@@ -4,2 +4 @@
-orphan = 3
 also_here = 4
";
        let deletions = deletion_anchors(patch);
        assert_eq!(deletions["prev.py"].deleted, "old = 1\n");
        assert_eq!(deletions[NO_FILE].deleted, "orphan = 3\n");
    }

    fn anchors(diff: &str) -> Vec<(String, Vec<usize>)> {
        deletion_anchors(diff)
            .into_iter()
            .filter(|(_, at)| !at.lines.is_empty())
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

    #[test]
    fn test_posix_timestamped_b_directory_preserved_while_git_prefix_stripped() {
        // Plain `diff -u` on a real `b/module.py` directory with timestamps must NOT strip `b/`.
        let posix = "\
--- b/module.py.orig\t2026-12-23 03:01:00.000000000 -0700
+++ b/module.py\t2026-12-23 03:02:00.000000000 -0700
@@ -1,3 +1,3 @@
 def f():
-@guard
+    x = 1
     return 0
@@ -5,2 +5,1 @@
-    gone()
     return 1
";
        let parsed = DiffInput::parse_unified_diff(posix);
        assert_eq!(parsed.files.len(), 1);
        assert_eq!(parsed.files[0].file_path, "b/module.py");
        let del = deletion_anchors(posix);
        assert!(
            del.contains_key("b/module.py") && !del.contains_key("module.py"),
            "POSIX diff -u deletion anchors must bind to b/module.py, got {del:?}"
        );

        // Git diff on a real `b/module.py` directory emits `+++ b/b/module.py` and strips one `b/`.
        let git_b = "\
diff --git a/b/module.py b/b/module.py
index 1111111..2222222 100644
--- a/b/module.py
+++ b/b/module.py
@@ -1 +1 @@
-old = 1
+new = 2
";
        let git_parsed = DiffInput::parse_unified_diff(git_b);
        assert_eq!(git_parsed.files[0].file_path, "b/module.py");
        let targets = git_patch_targets(git_b);
        assert_eq!(
            targets.get("b/module.py"),
            Some(&GitPatchTarget {
                mode: Some("100644".into()),
                oid: Some("2222222".into()),
            })
        );

        // C-quoted path with tab + backslash + combined-diff detection ignoring hunk bodies.
        let quoted = "\
diff --git \"a/dir\\ttab/q\\\\file.py\" \"b/dir\\ttab/q\\\\file.py\"
new file mode 100755
index 0000000..abcdef0123456789
--- /dev/null
+++ \"b/dir\\ttab/q\\\\file.py\"
@@ -0,0 +1,2 @@
+@@@ MACRO_CHAOS @@@
+x = 1
";
        assert!(!contains_combined_merge_diff(quoted));
        let q_parsed = DiffInput::parse_unified_diff(quoted);
        assert_eq!(q_parsed.files[0].file_path, "dir\ttab/q\\file.py");
        let q_targets = git_patch_targets(quoted);
        assert_eq!(
            q_targets.get("dir\ttab/q\\file.py"),
            Some(&GitPatchTarget {
                mode: Some("100755".into()),
                oid: Some("abcdef0123456789".into()),
            })
        );

        let combined = "diff --cc a.py\nindex 11,22..33\n--- a/a.py\n+++ b/a.py\n@@@ -1,1 -1,1 +1,1 @@@\n++x = 1\n";
        assert!(contains_combined_merge_diff(combined));

        // Bare `@@@ -` combined hunk appended after a completed ordinary hunk is still detected.
        let appended_combined =
            "--- a/a.py\n+++ b/a.py\n@@ -1 +1 @@\n-x = 0\n+x = 1\n@@@ -2,1 -2,1 +2,1 @@@\n++y = 2\n";
        assert!(contains_combined_merge_diff(appended_combined));

        // `git diff --no-prefix` content-changing rename from `a/service.py` to `b/service.py`
        // preserves the real `b/service.py` destination directory via `rename to`.
        let no_prefix_rename = "\
diff --git a/service.py b/service.py
similarity index 63%
rename from a/service.py
rename to b/service.py
index 59d6fb5..eb83b90 100644
--- a/service.py
+++ b/service.py
@@ -1,2 +1,2 @@
 x = 1
-y = 2
+y = 99
";
        let np_parsed = DiffInput::parse_unified_diff(no_prefix_rename);
        assert_eq!(np_parsed.files[0].file_path, "b/service.py");
    }

    /// Headers of tools that write `b/` without a `diff --git` line. Nothing in them points to a
    /// real `b/` directory, and with the prefix kept the review ends with "Failed to read source".
    #[test]
    fn a_b_label_without_an_a_label_loses_its_prefix() {
        for (tool, header) in [
            (
                "a new file of `hg diff`",
                "--- /dev/null\tThu Jan 01 00:00:00 1970 +0000\n+++ b/new.py\tWed Dec 23 10:00:00 2026 -0700\n",
            ),
            ("no old header", "+++ b/new.py\n"),
        ] {
            let patch = format!("{header}@@ -0,0 +1 @@\n+x = 1\n");
            let parsed = DiffInput::parse_unified_diff(&patch);
            assert_eq!(parsed.files[0].file_path, "new.py", "{tool}");
        }
        let unprefixed = "+++ new.py\n@@ -0,0 +1 @@\n+x = 1\n";
        let parsed = DiffInput::parse_unified_diff(unprefixed);
        assert_eq!(parsed.files[0].file_path, "new.py");
    }

    #[test]
    fn test_parse_unified_diff_strips_posix_timestamp_and_unquotes_git_paths() {
        let posix_diff = "--- a/src/utils.py\t2026-12-23 03:00:00.000000000 -0700\n\
                          +++ b/src/utils.py\t2026-12-23 03:01:00.000000000 -0700\n\
                          @@ -1,2 +1,2 @@\n\
                           def helper(x):\n\
                          -    return str(x)\n\
                          +    return str(x).strip()\n";
        let parsed = DiffInput::parse_unified_diff(posix_diff);
        assert_eq!(parsed.files.len(), 1);
        assert_eq!(parsed.files[0].file_path, "src/utils.py");
        assert!(parsed.files[0].diff_lines.contains(&2));

        let quoted_diff = "diff --git \"a/dir with spaces/caf\\303\\251.py\" \"b/dir with spaces/caf\\303\\251.py\"\n\
                           --- \"a/dir with spaces/caf\\303\\251.py\"\n\
                           +++ \"b/dir with spaces/caf\\303\\251.py\"\t2026-12-23 03:01:00 -0700\n\
                           @@ -1,1 +1,2 @@\n\
                            x = 1\n\
                           +y = 2\n";
        let quoted = DiffInput::parse_unified_diff(quoted_diff);
        assert_eq!(quoted.files.len(), 1);
        assert_eq!(quoted.files[0].file_path, "dir with spaces/café.py");
        assert!(quoted.files[0].diff_lines.contains(&2));

        // Quoted path containing a literal `\t` plus a trailing `\t<timestamp>` metadata field,
        // verified across both `parse_unified_diff` and `deletion_anchors`.
        let quoted_tab_diff = "--- \"a/dir\\twith\\ttab/mod.py\"\n\
                               +++ \"b/dir\\twith\\ttab/mod.py\"\t2026-12-23 03:01:00 -0700\n\
                               @@ -1,3 +1,3 @@\n\
                                a = 1\n\
                               -old = 2\n\
                                b = 3\n\
                               +c = 4\n";
        let tab_parsed = DiffInput::parse_unified_diff(quoted_tab_diff);
        assert_eq!(tab_parsed.files.len(), 1);
        assert_eq!(tab_parsed.files[0].file_path, "dir\twith\ttab/mod.py");
        assert_eq!(
            anchors(quoted_tab_diff),
            [("dir\twith\ttab/mod.py".to_string(), vec![1, 2])]
        );
    }

    #[test]
    fn test_malformed_non_utf8_and_dev_null_headers_do_not_pollute_neighbors() {
        // Preceded by `prev.py` and followed by `next.py`: every rejected header in between must
        // flush `prev.py`, load neither a lookalike nor `/dev/null`, and let `next.py` parse.
        for bad_plus in [
            "+++ \"b/unterminated.py",
            "+++ \"b/trailing_junk.py\" extra",
            "+++ \"b/unknown_escape\\q.py\"",
            "+++ \"b/octal_overflow\\400.py\"",
            "+++ \"b/non_utf8_caf\\351.py\"",
            "+++ /dev/null",
            "+++ /dev/null\t1970-01-01 00:00:00.000000000 +0000",
            "+++ \"/dev/null\"",
        ] {
            let patch = format!(
                "--- a/prev.py\n\
                 +++ b/prev.py\n\
                 @@ -1,1 +1,2 @@\n\
                  x = 1\n\
                 +y = 2\n\
                 --- a/bad.py\n\
                 {bad_plus}\n\
                 @@ -1,2 +1,2 @@\n\
                 -gone = 1\n\
                 +added_in_bad = 2\n\
                  keep = 3\n\
                 --- a/next.py\n\
                 +++ b/next.py\n\
                 @@ -1,2 +1,2 @@\n\
                 -old_next = 1\n\
                  stay = 2\n\
                 +new_next = 3\n"
            );
            let parsed = DiffInput::parse_unified_diff(&patch);
            let names: Vec<&str> = parsed.files.iter().map(|f| f.file_path.as_str()).collect();
            assert_eq!(names, ["prev.py", "next.py"], "bad header: {bad_plus}");
            assert_eq!(
                parsed.files[0].diff_lines,
                BTreeSet::from([2]),
                "prev.py must not absorb hunks from {bad_plus}"
            );
            assert_eq!(
                parsed.files[1].diff_lines,
                BTreeSet::from([2]),
                "next.py must still load after {bad_plus}"
            );
            assert_eq!(
                anchors(&patch),
                [("next.py".to_string(), vec![1])],
                "no line of a file of the new tree comes from {bad_plus}"
            );
            assert_eq!(
                deletion_anchors(&patch)["/dev/null"].deleted,
                "gone = 1\n",
                "deletion_anchors must keep the lines deleted under {bad_plus}"
            );
        }
    }
}
