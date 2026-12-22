//! Which `taint_sink` findings the diff has a part in (#622).
//!
//! Framework request reads seed every loaded file, whatever the diff touched, so a review also
//! finds flows that were there before. A finding is diff-dependent when a diff line is one of its
//! path sources, its sink line is a diff line, or a diff line lies in a function holding the sink
//! line or a path-source line (an edited or deleted guard). Otherwise it is pre-existing.
//!
//! The certificate is positive: a finding is demoted only when its path sources are known, every
//! one is an automatic seed, and the function around each site is known. Anything else stays.
use prism::ast::ParsedFile;
use prism::diff::{DeletionAnchors, DiffInput};
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

pub(super) const CATEGORY: &str = "taint_sink_preexisting";
pub(super) const SEVERITY: &str = "suggestion";
pub(super) const SUFFIX: &str = " (pre-existing: no diff line on the route)";

/// A source or a sink: file and 1-indexed line.
pub(super) type Site = (String, usize);

/// First and last line of a function, its decorators included.
type Extent = (usize, usize);

pub(super) struct DiffTouch<'a> {
    files: &'a BTreeMap<String, ParsedFile>,
    added: BTreeSet<(&'a str, usize)>,
    /// Added lines and deletion anchors, per file.
    touched: BTreeMap<&'a str, BTreeSet<usize>>,
    explicit: &'a [Site],
}

impl<'a> DiffTouch<'a> {
    pub(super) fn new(
        files: &'a BTreeMap<String, ParsedFile>,
        diff: &'a DiffInput,
        anchors: &'a DeletionAnchors,
        explicit: &'a [Site],
    ) -> Self {
        let mut added = BTreeSet::new();
        let mut touched: BTreeMap<&str, BTreeSet<usize>> = BTreeMap::new();
        for info in &diff.files {
            let file = info.file_path.as_str();
            added.extend(info.diff_lines.iter().map(|line| (file, *line)));
            touched.entry(file).or_default().extend(&info.diff_lines);
        }
        for (file, lines) in anchors {
            touched.entry(file).or_default().extend(lines);
        }
        Self {
            files,
            added,
            touched,
            explicit,
        }
    }

    /// Whether the diff provably has no part in the flow from `sources` to `sink`.
    pub(super) fn is_preexisting(&self, sink: &Site, sources: &BTreeSet<Site>) -> bool {
        !sources.is_empty()
            && sources
                .iter()
                .all(|source| !self.is_added(source) && !self.explicit.contains(source))
            && !self.is_added(sink)
            && std::iter::once(sink)
                .chain(sources)
                .all(|site| self.function_is_untouched(site))
    }

    /// Whether the diff touches a function that holds one of `sites`. For a pre-existing finding
    /// that function is neither the source's nor the sink's: the known limit of the certificate.
    pub(super) fn touches_function_of<'s>(
        &self,
        sites: impl IntoIterator<Item = (&'s str, usize)>,
    ) -> bool {
        let sites: BTreeSet<_> = sites.into_iter().collect();
        self.touched.iter().any(|(file, lines)| {
            let Some(parsed) = self.files.get(*file) else {
                return false;
            };
            let extents: BTreeSet<Extent> = lines
                .iter()
                .flat_map(|line| holding_functions(parsed, *line))
                .map(|function| extent(&function))
                .collect();
            sites.iter().any(|(site_file, line)| {
                site_file == file && extents.iter().any(|(a, b)| (*a..=*b).contains(line))
            })
        })
    }

    fn is_added(&self, (file, line): &Site) -> bool {
        self.added.contains(&(file.as_str(), *line))
    }

    /// False when a touched line lies in a function holding `site`, and when the functions around
    /// `site` cannot be trusted (an unloaded file, a parse error). A module-level site is held by
    /// no function.
    fn function_is_untouched(&self, (file, line): &Site) -> bool {
        let Some(parsed) = self.files.get(file) else {
            return false;
        };
        let holding = holding_functions(parsed, *line);
        if holding.is_empty() {
            return !parsed.tree.root_node().has_error();
        }
        let touched = self.touched.get(file.as_str());
        holding.iter().all(|function| {
            let (first, last) = extent(function);
            !function.has_error()
                && touched.is_none_or(|lines| lines.range(first..=last).next().is_none())
        })
    }
}

/// The innermost functions on `line`: one, or several when siblings share the line. Handlers are
/// often callbacks inside one long setup function, so an outer function is not counted.
fn holding_functions(parsed: &ParsedFile, line: usize) -> Vec<Node<'_>> {
    fn collect<'t>(node: Node<'t>, row: usize, kinds: &[&str], found: &mut Vec<Node<'t>>) {
        if !(node.start_position().row..=node.end_position().row).contains(&row) {
            return;
        }
        let before = found.len();
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            collect(child, row, kinds, found);
        }
        if found.len() == before && kinds.contains(&node.kind()) {
            found.push(node);
        }
    }
    let mut found = Vec::new();
    let kinds = parsed.language.function_node_types();
    collect(
        parsed.tree.root_node(),
        line.saturating_sub(1),
        &kinds,
        &mut found,
    );
    found
}

fn extent(function: &Node<'_>) -> Extent {
    let mut first = function
        .parent()
        .filter(|parent| parent.kind() == "decorated_definition")
        .unwrap_or(*function);
    let last = first.end_position().row + 1;
    // TypeScript keeps the decorators of a method as the siblings before it.
    while let Some(decorator) = first.prev_sibling().filter(|n| n.kind() == "decorator") {
        first = decorator;
    }
    (first.start_position().row + 1, last)
}

#[cfg(test)]
mod tests;
