//! Entry points around `assemble_graph_in`: the plain assembly and the
//! diff-scoped subset build (#639 S2 fold 2).
use super::*;
use crate::call_graph::go::import_sites::GoImportInputs;
use crate::call_graph::ScopeGraphBuildInputs;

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
    /// repository. `go_inputs` feed the Go import index alone (#1088: its module paths and
    /// the unloaded siblings). Python constructor and C/C++ arity proofs use all files.
    /// Other rungs read `scope_inputs` (none for a true subset).
    pub(crate) fn build_scoped_subset(
        subset: &BTreeMap<String, ParsedFile>,
        all_files: &BTreeMap<String, ParsedFile>,
        type_db: Option<&TypeDatabase>,
        scope_inputs: Option<&ScopeGraphBuildInputs>,
        go_inputs: Option<&ScopeGraphBuildInputs>,
        python_inputs: Option<&ScopeGraphBuildInputs>,
    ) -> Self {
        let type_db = type_db.cloned();
        crate::build_pool::install(|| {
            let dfg = DataFlowGraph::build_with_census_files(subset, all_files);
            let go_inputs = GoImportInputs {
                all_files: go_inputs.map(|_| all_files),
                scope_inputs: go_inputs,
            };
            let mut cg = CallGraph::build_scoped(subset, all_files, scope_inputs, go_inputs);
            if subset.len() != all_files.len() || python_inputs.is_some() {
                cg.apply_python_constructor_calls(all_files, python_inputs);
            }
            Self::assemble_graph_in(cg, dfg, subset, type_db, Some(all_files))
        })
    }
}
