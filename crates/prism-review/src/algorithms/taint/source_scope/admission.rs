//! Source-file admission and the crate-private scoped taint outcome (#602 S3a.1s).
//!
//! A scoped run lets context files stay loaded (they still hold reachable sinks and
//! keep their source-recognition facts) while only original files start roots or
//! independent inline source=sink findings. Nothing here is public.
use super::loading::project_loading_trace;
use crate::algorithms::taint::attribution::EmissionAttribution;
use crate::algorithms::taint::{TaintConfig, TaintTrace};
use anyhow::Result;
use prism::cpg::{CpgContext, TaintCrossingPolicy};
use prism::diff::DiffInput;
use prism::slice::SliceResult;
use std::collections::{BTreeMap, BTreeSet};

/// Per-run scope, passed as ONE parameter so a later slice adds a field, not an
/// argument. `source: None` is the legacy run: every loaded file may start roots.
/// `crossing: None` is the legacy walk: no edge into a context file is refused.
/// `united`: the run takes no walk with the steps of `switch`, `match`, `if` and jumps.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct RunScope<'a> {
    source: Option<&'a BTreeSet<String>>,
    crossing: Option<&'a TaintCrossingPolicy<'a>>,
    united: bool,
    #[cfg(test)]
    pub(crate) py_go_sink_collections: Option<&'a std::cell::Cell<usize>>,
    #[cfg(test)]
    pub(crate) js_sink_collections: Option<&'a std::cell::Cell<usize>>,
}

impl<'a> RunScope<'a> {
    pub(crate) fn original(original_files: &'a BTreeSet<String>) -> Self {
        Self {
            source: Some(original_files),
            crossing: None,
            united: false,
            #[cfg(test)]
            py_go_sink_collections: None,
            #[cfg(test)]
            js_sink_collections: None,
        }
    }

    /// The legacy run as the first of two whose findings are united (`result_union`).
    pub(crate) fn first_of_two() -> Self {
        Self {
            united: true,
            ..Self::default()
        }
    }

    /// Source admission plus a crossing ceiling for every route that walks the graph (#602 S3b-R):
    /// the second of two united runs.
    pub(crate) fn in_context(
        original_files: &'a BTreeSet<String>,
        crossing: &'a TaintCrossingPolicy<'a>,
    ) -> Self {
        Self {
            source: Some(original_files),
            crossing: Some(crossing),
            united: true,
            #[cfg(test)]
            py_go_sink_collections: None,
            #[cfg(test)]
            js_sink_collections: None,
        }
    }

    /// Whether the findings of this run are united with those of another one.
    pub(crate) fn is_united(&self) -> bool {
        self.united
    }

    /// The crossing policy of the ordinary, return-flow and target-seed routes, if any.
    pub(crate) fn crossing(&self) -> Option<&'a TaintCrossingPolicy<'a>> {
        self.crossing
    }

    /// The ONE admission predicate: may `file` start a root or an inline finding?
    /// File identity only: no line validation, canonicalization or name matching.
    pub(crate) fn admits_source_file<V>(&self, loaded: &BTreeMap<String, V>, file: &str) -> bool {
        match self.source {
            None => true,
            Some(original) => loaded.contains_key(file) && original.contains(file),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExclusionReason {
    NotLoaded,
    OutsideOriginalFiles,
}

/// An explicit source request the scope refused, in request order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ExcludedExplicit {
    pub(crate) file: String,
    pub(crate) line: usize,
    pub(crate) reason: ExclusionReason,
}

#[derive(Debug)]
pub(crate) struct ScopedTaintOutcome {
    pub(crate) result: SliceResult,
    /// The full trace of the scoped run (admitted roots only, every origin).
    pub(crate) trace: TaintTrace,
    /// The roots allowed to cause loading, projected from the COMPLETED `trace`.
    pub(crate) loading: TaintTrace,
    pub(crate) excluded_explicit: Vec<ExcludedExplicit>,
    /// What the run emitted, sink by sink and source by source (#602 S4d1). Review-private.
    pub(crate) emission: EmissionAttribution,
}

/// Explicit requests the scope refuses: loaded is checked first, repeats are kept.
fn excluded_explicit(
    ctx: &CpgContext,
    config: &TaintConfig,
    original_files: &BTreeSet<String>,
) -> Vec<ExcludedExplicit> {
    let mut excluded = Vec::new();
    for (file, line) in &config.sources {
        let reason = if !ctx.files.contains_key(file) {
            ExclusionReason::NotLoaded
        } else if !original_files.contains(file) {
            ExclusionReason::OutsideOriginalFiles
        } else {
            continue;
        };
        excluded.push(ExcludedExplicit {
            file: file.clone(),
            line: *line,
            reason,
        });
    }
    excluded
}

pub(crate) fn slice_scoped(
    ctx: &CpgContext,
    diff: &DiffInput,
    config: &TaintConfig,
    original_files: &BTreeSet<String>,
) -> Result<ScopedTaintOutcome> {
    let scope = RunScope::original(original_files);
    run_scoped(ctx, diff, config, original_files, scope)
}

/// `slice_scoped` with a crossing ceiling applied to the ordinary route, the return-flow route
/// and the target-seed synthesis route, traced or not (#602 S3b-R). The caller states the
/// ceiling; there is no default. A `NameOnly` ceiling is `slice_scoped`.
pub(crate) fn slice_in_context(
    ctx: &CpgContext,
    diff: &DiffInput,
    config: &TaintConfig,
    original_files: &BTreeSet<String>,
    crossing: &TaintCrossingPolicy<'_>,
) -> Result<ScopedTaintOutcome> {
    let scope = RunScope::in_context(original_files, crossing);
    run_scoped(ctx, diff, config, original_files, scope)
}

pub(crate) fn slice_context_round(
    ctx: &CpgContext,
    diff: &DiffInput,
    config: &TaintConfig,
    original_files: &BTreeSet<String>,
    crossing: &TaintCrossingPolicy<'_>,
) -> Result<ScopedTaintOutcome> {
    let mut outcome = slice_in_context(ctx, diff, config, original_files, crossing)?;
    outcome.trace.keep_constructor_marks();
    outcome.loading.keep_constructor_marks();
    Ok(outcome)
}

fn run_scoped(
    ctx: &CpgContext,
    diff: &DiffInput,
    config: &TaintConfig,
    original_files: &BTreeSet<String>,
    scope: RunScope<'_>,
) -> Result<ScopedTaintOutcome> {
    let excluded_explicit = excluded_explicit(ctx, config, original_files);
    let mut trace = TaintTrace::default();
    let mut emission = EmissionAttribution::default();
    let result = crate::algorithms::taint::run::slice_attributed_impl(
        ctx,
        diff,
        config,
        Some(&mut trace),
        scope,
        Some(&mut emission),
    )?;
    // Project only from the completed full trace, never from findings or a capped list.
    let loading = project_loading_trace(&trace, original_files, ctx.files);
    Ok(ScopedTaintOutcome {
        result,
        trace,
        loading,
        excluded_explicit,
        emission,
    })
}
