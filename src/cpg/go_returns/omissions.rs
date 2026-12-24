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
    Walk,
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
    let mut groups: [BTreeMap<&GoCall, &GapKind>; 4] = Default::default();
    for gap in gaps {
        let index = match gap.kind {
            GapKind::TargetLimit(_) => 0,
            GapKind::Mixed(_) => 1,
            GapKind::Partial(..) => 2,
            GapKind::Walk => 3,
        };
        groups[index].entry(&gap.call).or_insert(&gap.kind);
    }
    groups.iter().filter_map(|calls| {
        let (call, kind) = calls.first_key_value()?;
        let n = calls.len();
        let calls = if n == 1 { "1 call".to_owned() } else { format!("{n} calls") };
        let (take, were) = if n == 1 { ("takes", "was") } else { ("take", "were") };
        let (file, line, name) = (&call.file, call.line, &call.name);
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
            GapKind::Walk => format!("Go: the returns of {calls} were left out"),
        })
    }).collect()
}

impl crate::cpg::Trace {
    pub(in crate::cpg) fn publish_go_return_limits(&mut self) {
        self.warnings
            .extend(omission_notes(self.go_return_gaps.values().flatten()));
    }
}
