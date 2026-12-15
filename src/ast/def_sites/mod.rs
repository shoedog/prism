//! Def-site dispatch and contribution custody. Parser-specific arms settle declaration contributions.
mod builtin_declarators;
mod context;
mod cpp;
mod declarations;
mod evaluation;
mod java;
mod java_spelling;
#[cfg(test)]
mod java_tests;
mod legacy;
mod targets;
#[cfg(test)]
mod targets_tests;
#[cfg(test)]
mod tests;
mod updates;
mod values;

use super::{ParsedFile, PathSpan};
use crate::call_graph::c::macro_census::CMacroCensus;
use crate::languages::Language;
use std::collections::BTreeSet;
use tree_sitter::Node;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssignmentSpanRoute {
    /// Use the assignment query when available, otherwise the legacy manual route.
    Query,
    Manual,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DefSiteDispatch {
    C,
    Cpp,
    Java,
    Legacy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LegacyMacroStatus {
    KnownOpaque,
    PoisonedOpaque,
    /// Includes absent callees in an incomplete census: not an Unresolved verdict.
    UnknownFunctionModel,
    CertifiedPure,
}

/// Identity within the file/parser/census/route observation key. Never deduplicate spans.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct LegacyContributionId {
    pub owner: (usize, usize),
    pub emitter: &'static str,
    pub capture: (usize, usize),
    pub discovery: usize,
    pub emission: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssignmentSpanContribution {
    pub span: PathSpan,
    pub baseline_id: LegacyContributionId,
    pub dispatch: DefSiteDispatch,
    pub rule_id: &'static str,
    pub rule_version: u32,
    pub disposition: &'static str,
    /// Calls in the emitting construct, not binding/type evidence for an individual span.
    pub macro_calls: Vec<(String, LegacyMacroStatus)>,
}

/// Emitted spans iterate as before; removed records retain their original contribution IDs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AssignmentSpanObservation {
    pub emitted: Vec<AssignmentSpanContribution>,
    pub removed: Vec<AssignmentSpanContribution>,
}

impl std::ops::Deref for AssignmentSpanObservation {
    type Target = [AssignmentSpanContribution];
    fn deref(&self) -> &Self::Target {
        &self.emitted
    }
}

impl IntoIterator for AssignmentSpanObservation {
    type Item = AssignmentSpanContribution;
    type IntoIter = std::vec::IntoIter<Self::Item>;
    fn into_iter(self) -> Self::IntoIter {
        self.emitted.into_iter()
    }
}

struct Request<'file, 'tree> {
    file: &'file ParsedFile,
    owner: Node<'tree>,
    lines: &'file BTreeSet<usize>,
    route: AssignmentSpanRoute,
    census: &'file CMacroCensus,
}

impl Request<'_, '_> {
    fn missing_binding(&self, name: Node<'_>, sorted: &[PathSpan]) -> Option<PathSpan> {
        let spelling = self.file.node_text(&name);
        let range = (
            name.start_position().row + 1,
            name.start_byte(),
            name.end_byte(),
        );
        let order = |s: &PathSpan| (s.line, s.start_byte, s.end_byte);
        let first = sorted.partition_point(|s| order(s) < range);
        if sorted[first..]
            .iter()
            .take_while(|s| order(s) == range)
            .any(|s| s.path.is_simple() && s.path.base == spelling)
        {
            return None;
        }
        Some(PathSpan {
            path: crate::access_path::AccessPath::simple(spelling),
            line: range.0,
            start_byte: range.1,
            end_byte: range.2,
        })
    }

    fn binding_write(
        &self,
        span: &PathSpan,
        capture: Node<'_>,
        dispatch: DefSiteDispatch,
        emitter: &'static str,
        rule_id: &'static str,
    ) -> AssignmentSpanContribution {
        AssignmentSpanContribution {
            span: span.clone(),
            dispatch,
            rule_id,
            rule_version: 1,
            disposition: "binding-write",
            macro_calls: Vec::new(),
            baseline_id: LegacyContributionId {
                owner: (self.owner.start_byte(), self.owner.end_byte()),
                emitter,
                capture: (capture.start_byte(), capture.end_byte()),
                discovery: 0,
                emission: 0,
            },
        }
    }
}

fn collect(request: Request<'_, '_>, observe: bool) -> (Vec<PathSpan>, AssignmentSpanObservation) {
    // Exhaustive parser-language dispatch. Later slices replace only their own arm.
    let dispatch = match request.file.language {
        Language::C => DefSiteDispatch::C,
        Language::Cpp => DefSiteDispatch::Cpp,
        Language::Java => DefSiteDispatch::Java,
        Language::Python
        | Language::JavaScript
        | Language::TypeScript
        | Language::Tsx
        | Language::Go
        | Language::Rust
        | Language::Lua
        | Language::Bash
        | Language::Terraform => DefSiteDispatch::Legacy,
    };
    let settled = if dispatch == DefSiteDispatch::C {
        evaluation::finish(&request, declarations::collect(&request, observe), observe)
    } else if dispatch == DefSiteDispatch::Cpp {
        let settled = evaluation::finish(&request, cpp::collect(&request, observe), observe);
        targets::collect(&request, observe, settled)
    } else if dispatch == DefSiteDispatch::Java {
        java::collect(&request, observe)
    } else {
        let (spans, emitted) = legacy::collect(&request, dispatch, observe);
        return (
            spans,
            AssignmentSpanObservation {
                emitted,
                removed: Vec::new(),
            },
        );
    };
    let settled = updates::collect(&request, dispatch, observe, settled);
    if dispatch == DefSiteDispatch::Cpp {
        builtin_declarators::collect(&request, observe, settled)
    } else {
        settled
    }
}

impl ParsedFile {
    pub(crate) fn assignment_lvalue_spans_with_census(
        &self,
        owner: &Node<'_>,
        lines: &BTreeSet<usize>,
        census: &CMacroCensus,
    ) -> Vec<PathSpan> {
        collect(
            Request {
                file: self,
                owner: *owner,
                lines,
                route: AssignmentSpanRoute::Query,
                census,
            },
            false,
        )
        .0
    }

    /// Observe the production collector with explicit parser, owner, route and census inputs.
    /// Root is the file tree node; owner is the actual DFG pass node. Ordering and duplicates
    /// are preserved. Removed baseline contributions are available separately from emissions.
    #[doc(hidden)]
    pub fn observe_assignment_lvalue_spans(
        &self,
        owner: &Node<'_>,
        lines: &BTreeSet<usize>,
        route: AssignmentSpanRoute,
        census: &CMacroCensus,
    ) -> AssignmentSpanObservation {
        collect(
            Request {
                file: self,
                owner: *owner,
                lines,
                route,
                census,
            },
            true,
        )
        .1
    }

    pub(crate) fn assignment_local_census(&self) -> &CMacroCensus {
        self.assignment_census
            .get_or_init(|| CMacroCensus::of_file(self))
    }
}
