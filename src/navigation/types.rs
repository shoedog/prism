use serde::Serialize;
use std::collections::BTreeMap;

pub use crate::cpg::OrderingUnavailableReason;
pub use crate::reasoning::types::{
    Reachability, ReasoningReason, ReasoningSummary, ReasoningWarning, SanitizerSite,
    ScopeHonestyUnavailableReason, SinkResult, SinkSourceResult,
};

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Location {
    pub file: String,
    pub start_line: usize,
    pub end_line: usize,
    pub start_byte: usize,
    pub end_byte: usize,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub enum SymbolRef {
    Function {
        file: String,
        name: String,
        start_line: usize,
        end_line: usize,
        start_byte: usize,
        end_byte: usize,
        ordinal: usize,
    },
    Statement {
        file: String,
        line: usize,
        kind: String,
        start_byte: usize,
        end_byte: usize,
        ordinal: usize,
    },
    Variable {
        file: String,
        function: String,
        line: usize,
        path: String,
        access: String,
        start_byte: usize,
        end_byte: usize,
        ordinal: usize,
    },
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub enum Source {
    PrismCpg,
    HeuristicImport,
    ExternalIndex { name: String },
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub enum Reason {
    Calls {
        callee: String,
        call_site_line: usize,
        qualifier: Option<String>,
    },
    CalledBy {
        caller: String,
        call_site_line: usize,
    },
    Resolution {
        kind: String,
        /// The struct field that a registered function is handed to (`callback_registration`).
        #[serde(skip_serializing_if = "Option::is_none")]
        field: Option<String>,
    },
    EnclosingFunction {
        function: SymbolRef,
    },
    Containment {
        parent: SymbolRef,
    },
    ResolvedImport {
        module: String,
        target_file: String,
    },
    UnresolvedImport {
        module: String,
    },
    Reasoning(ReasoningReason),
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct EvidenceItem {
    pub symbol: Option<SymbolRef>,
    pub location: Location,
    pub score: f32,
    pub source: Source,
    pub fallback: bool,
    pub why: Vec<Reason>,
    pub snippet: Option<String>,
    #[serde(skip)]
    pub resolution_confidence: Option<crate::resolution::ResolutionConfidence>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub enum WarningKind {
    ParseQuality,
    AmbiguousSymbol,
    IndirectCallApprox,
    UnresolvedModule,
    Collision,
    SkippedPath,
    ResultTruncated,
    StaleIndex,
    Reasoning(ReasoningWarning),
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Warning {
    pub kind: WarningKind,
    pub message: String,
    pub location: Option<Location>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct InsertionAnchor {
    pub file: String,
    pub line: usize,
    pub byte: usize,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct IndentationContext {
    pub symbol: Option<String>,
    pub body: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SymbolSpans {
    pub schema_version: &'static str,
    pub query: String,
    pub symbol: SymbolRef,
    pub symbol_span: Location,
    pub name_span: Option<Location>,
    pub body_span: Option<Location>,
    pub insert_before: InsertionAnchor,
    pub insert_after: InsertionAnchor,
    pub indentation: IndentationContext,
    pub unavailable: BTreeMap<String, String>,
    pub warnings: Vec<Warning>,
}

/// A node in a graph-shaped result (`ego`, `repo-map`).
/// `symbol` is `None` for file-level nodes (repo-map); `Some` for symbol nodes (ego).
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct GraphNode {
    pub symbol: Option<SymbolRef>,
    pub location: Location,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct GraphEdge {
    pub from: usize,
    pub to: usize,
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct GraphPayload {
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Evidence {
    pub query: String,
    pub items: Vec<EvidenceItem>,
    pub truncated: bool,
    pub warnings: Vec<Warning>,
    /// Present only for graph-shaped queries (`ego`, `repo-map`); omitted otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub graph: Option<GraphPayload>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reasoning: Option<ReasoningSummary>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub enum QueryError {
    AmbiguousSymbol { candidates: Vec<SymbolRef> },
    SymbolNotFound { seed: String },
    LocationOutOfRange { file: String, line: usize },
    NoEnclosingCallable { file: String, line: usize },
    NoNamedEnclosingCallable { file: String, line: usize },
    UnsupportedFile { file: String },
    UnknownEdge { edge: String },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_evidence_reasoning_omitted_when_none() {
        let e = Evidence {
            query: "q".into(),
            items: vec![],
            truncated: false,
            warnings: vec![],
            graph: None,
            reasoning: None,
        };
        assert!(!serde_json::to_string(&e).unwrap().contains("reasoning"));
    }
}
