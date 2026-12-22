//! Entry points around `assemble_graph_in`: the plain assembly and the
//! diff-scoped subset build (#639 S2 fold 2).
use super::*;

impl CodePropertyGraph {
    /// Assemble from a complete file set (every package fact is in `files`).
    pub(in crate::cpg) fn assemble_graph(
        cg: CallGraph,
        dfg: DataFlowGraph,
        files: &BTreeMap<String, ParsedFile>,
        type_db: Option<TypeDatabase>,
    ) -> Self {
        Self::assemble_graph_in(cg, dfg, files, type_db, None)
    }

    /// A CPG over a diff-scoped subset whose Go package facts (func-typed
    /// fields declared in out-of-scope siblings) come from the whole
    /// repository.
    #[cfg_attr(not(test), allow(dead_code))] // production goes through the index-inputs form
    pub(crate) fn build_scoped_subset(
        subset: &BTreeMap<String, ParsedFile>,
        all_files: &BTreeMap<String, ParsedFile>,
        type_db: Option<&TypeDatabase>,
    ) -> Self {
        Self::build_scoped_subset_with_index_inputs(subset, all_files, type_db, None)
    }

    /// `build_scoped_subset`, with the review's scope inputs handed to the Go import index
    /// only (#1088): its manifest snapshot gives the directories their import paths. The index
    /// covers `all_files` and marks the files outside the subset, whose functions the graph
    /// does not hold. The call graph itself is built with no scope inputs, as before.
    pub(crate) fn build_scoped_subset_with_index_inputs(
        subset: &BTreeMap<String, ParsedFile>,
        all_files: &BTreeMap<String, ParsedFile>,
        type_db: Option<&TypeDatabase>,
        index_inputs: Option<&crate::call_graph::ScopeGraphBuildInputs>,
    ) -> Self {
        let type_db = type_db.cloned();
        crate::build_pool::install(|| {
            let dfg = DataFlowGraph::build_with_census_files(subset, all_files);
            let mut cg = CallGraph::build_with_scope_graph_inputs(subset, None);
            cg.go_import_facts = crate::call_graph::go::import_sites::GoImportFacts::compute_subset(
                subset,
                all_files,
                index_inputs,
                &cg.calls,
            );
            Self::assemble_graph_in(cg, dfg, subset, type_db, Some(all_files))
        })
    }
}
