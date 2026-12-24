//! The control-flow scope of a callable's own parameter (#1122).
//!
//! A parameter is defined on the callable's first line. The CFG statement of that line, if there
//! is one, belongs to the code around the callable or to another callable, so
//! [`CodePropertyGraph::cfg_reachable_lines`] of the line says nothing about the parameter.
//! Control enters its scope where the callable's own body starts.

use crate::ast::ParsedFile;
use crate::data_flow::{VarAccessKind, VarLocation};
use std::collections::BTreeSet;
use std::ops::Range;
use tree_sitter::Node;

use super::{CodePropertyGraph, ExitWalk};

type Lines = BTreeSet<(String, usize)>;

impl CodePropertyGraph {
    /// The lines control can reach from the entry of `func`, for a seed that is its parameter
    /// `formal` on its first line (decorators included), and the bytes of the parameter. `None`
    /// for any other seed, which keeps the scope of its own line. `walk` adds the steps
    /// of [`Self::review_reachable_lines`].
    pub fn parameter_entry_scope(
        &self,
        parsed: &ParsedFile,
        func: &Node<'_>,
        line: usize,
        formal: &str,
        walk: Option<ExitWalk>,
    ) -> Option<(Lines, Range<usize>)> {
        if line != func.start_position().row + 1 {
            return None;
        }
        let (_, name) = parsed
            .entry_formals(func)
            .find(|(name, _)| name == formal)?;
        Some((self.entry_scope(parsed, func, line, walk), name))
    }

    /// The same scope for a graph variable that is the entry definition of a parameter, found
    /// by the bytes of its name.
    pub(super) fn entry_def_scope(
        &self,
        parsed: &ParsedFile,
        def: &VarLocation,
        walk: Option<ExitWalk>,
    ) -> Option<Lines> {
        if def.kind != VarAccessKind::Def {
            return None;
        }
        let func = parsed.callable_of_formal(def.start_byte..def.end_byte)?;
        Some(self.entry_scope(parsed, &func, def.line, walk))
    }

    /// The rows that run on entry and all that control reaches from them. The scope of the seed's
    /// own line stays in: the callable's first statement can stand there.
    fn entry_scope(
        &self,
        parsed: &ParsedFile,
        func: &Node<'_>,
        line: usize,
        walk: Option<ExitWalk>,
    ) -> Lines {
        let file = &parsed.path;
        let mut scope = match walk {
            Some(walk) => self.review_reachable_lines(parsed, walk, line),
            None => self.cfg_reachable_lines(file, line),
        };
        if func.kind() == "func_literal" {
            let rows = crate::cfg::go_literal_reachable_rows(parsed, *func);
            scope.extend(rows.into_iter().map(|row| (file.clone(), row)));
            return scope;
        }
        let entry = parsed.callable_entry(func);
        if let Some(first) = entry.first {
            scope.extend(match walk {
                Some(walk) => self.review_reachable_from(parsed, walk, first),
                None => self.cfg_reachable_lines(file, first),
            });
        }
        let rows = entry.rows.into_iter().chain(entry.first);
        scope.extend(rows.map(|row| (file.clone(), row)));
        scope
    }
}
