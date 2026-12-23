//! The control-flow scope of a function's own parameter (#1122).
//!
//! A parameter is defined on the function's first line. That line normally holds no CFG
//! statement, so [`CodePropertyGraph::cfg_reachable_lines`] has nothing to start from there.
//! Control enters the parameter's scope at the first statement of the body.

use crate::ast::ParsedFile;
use crate::data_flow::{VarAccessKind, VarLocation};
use std::collections::BTreeSet;
use tree_sitter::Node;

use super::CodePropertyGraph;

impl CodePropertyGraph {
    /// The lines control can reach once `func` is entered: its first statement and all that
    /// follows it. `Some` only when `formal` is a parameter of `func` and `line` is the line its
    /// entry definition sits on (the function's first, decorators included), with no CFG statement
    /// there. Any other seed keeps [`Self::cfg_reachable_lines`] of its own line.
    pub fn parameter_entry_scope(
        &self,
        parsed: &ParsedFile,
        func: &Node<'_>,
        line: usize,
        formal: &str,
    ) -> Option<BTreeSet<(String, usize)>> {
        let is_formal = || {
            let formals = parsed.function_parameter_occurrences(func);
            formals.iter().any(|(name, _, _)| name == formal)
        };
        if line != func.start_position().row + 1
            || self.statement_at(&parsed.path, line).is_some()
            || !is_formal()
        {
            return None;
        }
        let entry = parsed.statements_in_function(func).first()?.0;
        let mut scope = self.cfg_reachable_lines(&parsed.path, entry);
        scope.insert((parsed.path.clone(), entry));
        Some(scope)
    }

    /// [`Self::parameter_entry_scope`] of a graph variable that is the entry definition of a
    /// parameter, found by the bytes of the parameter's name.
    pub(super) fn entry_def_scope(
        &self,
        parsed: &ParsedFile,
        def: &VarLocation,
    ) -> Option<BTreeSet<(String, usize)>> {
        if def.kind != VarAccessKind::Def || def.line != def.function_start_line {
            return None;
        }
        let func = parsed.all_functions().into_iter().find(|func| {
            func.start_position().row + 1 == def.line
                && parsed
                    .function_parameter_occurrences(func)
                    .iter()
                    .any(|(_, start, end)| (*start, *end) == (def.start_byte, def.end_byte))
        })?;
        self.parameter_entry_scope(parsed, &func, def.line, def.var_name())
    }
}
