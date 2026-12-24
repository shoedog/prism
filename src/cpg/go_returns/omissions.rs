use super::{GoCall, MAX_GO_INTERFACE_RETURN_TARGETS};

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub(in crate::cpg) enum PartialReason {
    MissingBody,
    NoReturn,
    NamedResult,
    Forwarded,
    Arity,
}

impl PartialReason {
    fn description(self) -> &'static str {
        match self {
            Self::MissingBody => "method body unavailable",
            Self::NoReturn => "no return statement found",
            Self::NamedResult => "returns a named result without an explicit value",
            Self::Forwarded => "result of another call",
            Self::Arity => "number of returned values could not be matched to the assignment",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub(in crate::cpg) enum GapKind {
    TargetLimit(usize),
    Mixed(usize),
    Partial(String, PartialReason),
    WalkDisabled,
    WalkRetried,
    ReturnUnmatched,
    CrossingLimit,
    UnsupportedAssignment,
    UnsupportedDestination,
    DiscardedResults,
    UnsupportedCall,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub struct GoReturnGap {
    call: GoCall,
    kind: GapKind,
}

impl GoReturnGap {
    pub(in crate::cpg) fn new(call: GoCall, kind: GapKind) -> Self {
        Self { call, kind }
    }
}

pub(crate) fn omission_notes<'a>(gaps: impl IntoIterator<Item = &'a GoReturnGap>) -> Vec<String> {
    use std::collections::BTreeMap;

    // Deduplicate physical calls per reason across roots, stages and bypass walks.
    let mut groups: [BTreeMap<&GoCall, &GapKind>; 11] = Default::default();
    for gap in gaps {
        let index = match gap.kind {
            GapKind::TargetLimit(_) => 0,
            GapKind::Mixed(_) => 1,
            GapKind::Partial(..) => 2,
            GapKind::WalkDisabled => 3,
            GapKind::WalkRetried => 4,
            GapKind::ReturnUnmatched => 5,
            GapKind::CrossingLimit => 6,
            GapKind::UnsupportedAssignment => 7,
            GapKind::UnsupportedDestination => 8,
            GapKind::DiscardedResults => 9,
            GapKind::UnsupportedCall => 10,
        };
        groups[index].entry(&gap.call).or_insert(&gap.kind);
    }
    groups.iter().filter_map(|calls| {
        let (call, kind) = calls.first_key_value()?;
        let n = calls.len();
        let calls = if n == 1 { "1 call".to_owned() } else { format!("{n} calls") };
        let (take, were) = if n == 1 { ("takes", "was") } else { ("take", "were") };
        let (file, line, name) = (&call.file, call.line, &call.name);
        let skipped = |reason| format!(
            "Go: returns from {calls} were left out because {reason}, first at {file}:{line} ({name})"
        );
        Some(match kind {
            GapKind::TargetLimit(count) => format!(
                "Go: {calls} {take} a result from one of more than {MAX_GO_INTERFACE_RETURN_TARGETS} possible methods and {were} not followed, first at {file}:{line} ({name}, {count} methods)"
            ),
            GapKind::Mixed(count) => format!(
                "Go: returns from {calls} were left out because the possible methods could not all be confirmed, first at {file}:{line} ({name}, {count} methods)"
            ),
            GapKind::Partial(method, reason) => format!(
                "Go: at {calls} some of the possible methods return their value in a form that prism does not follow, first at {file}:{line} ({method}: {})",
                reason.description()
            ),
            GapKind::WalkDisabled => skipped("the selected analysis does not follow these returns"),
            GapKind::WalkRetried => skipped("Prism retried with a simpler analysis after finding conflicting paths"),
            GapKind::ReturnUnmatched => skipped("Prism could not match the returned value to its call"),
            GapKind::CrossingLimit => skipped("Prism reached its limit on steps between functions"),
            GapKind::UnsupportedAssignment => skipped("the call does not supply an entire assigned value"),
            GapKind::UnsupportedDestination => skipped("Prism could not match the assigned value to a simple variable"),
            GapKind::DiscardedResults => skipped("the assignment discards every result"),
            GapKind::UnsupportedCall => skipped("Prism could not match the call to valid Go syntax"),
        })
    }).collect()
}

impl crate::cpg::Trace {
    pub(in crate::cpg) fn publish_go_return_limits(&mut self) {
        self.warnings
            .extend(omission_notes(self.go_return_gaps.values().flatten()));
    }
}
