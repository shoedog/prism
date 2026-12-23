//! What only the steps of a `try` bring into reach (#1131).
//!
//! The run walks the stored graph first, and what that walk visits, reports or silences is
//! final. A second walk takes the steps too ([`prism::cpg`]'s `review_reach`); of its paths the
//! run judges only the lines the first one never visited.

use crate::algorithms::taint::python::sinks::python_sink_with_inline_flask_source;
use prism::ast::ParsedFile;
use prism::data_flow::{FlowEdge, FlowPath};
use prism::languages::Language;
use std::collections::{BTreeMap, BTreeSet};

type Lines = BTreeSet<(String, usize)>;

#[derive(Default)]
pub(super) struct AddedPaths {
    /// Whole paths, for a sink asks which of its arguments a path taints.
    pub(super) paths: Vec<FlowPath>,
    /// The lines they alone come to.
    brought: Lines,
}

impl AddedPaths {
    /// Drop the paths that bring no line of their own. `paths` are those of the stored graph.
    pub(super) fn settle(
        &mut self,
        paths: &[FlowPath],
        sources: &[(String, usize)],
        files: &BTreeMap<String, ParsedFile>,
    ) {
        let lines = |path: &FlowPath| -> Vec<(String, usize)> {
            let to = path.edges.iter().map(|edge| &edge.to);
            to.map(|to| (to.file.clone(), to.line)).collect()
        };
        self.brought = self.paths.iter().flat_map(lines).collect();
        if self.brought.is_empty() {
            return;
        }
        for line in paths.iter().flat_map(lines) {
            self.brought.remove(&line);
        }
        // A sink that reads the request itself is judged at its source line.
        for source in sources {
            let parsed = files.get(&source.0);
            let python = parsed.filter(|parsed| parsed.language == Language::Python);
            if python.is_some_and(|p| python_sink_with_inline_flask_source(p, source.1).is_some()) {
                self.brought.remove(source);
            }
        }
        let brought = &self.brought;
        self.paths
            .retain(|path| lines(path).iter().any(|line| brought.contains(line)));
    }

    /// Whether `line` is left to these paths.
    pub(super) fn bring(&self, line: &(String, usize)) -> bool {
        self.brought.contains(line)
    }

    /// The edges to such lines.
    pub(super) fn edges(&self) -> impl Iterator<Item = &FlowEdge> {
        let edges = self.paths.iter().flat_map(|path| &path.edges);
        edges.filter(|edge| self.bring(&(edge.to.file.clone(), edge.to.line)))
    }
}
