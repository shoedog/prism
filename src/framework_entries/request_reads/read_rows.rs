//! Read rows as the reader prints them (one JSON object per line, keys in sorted order so a row
//! compares byte for byte with the oracle script's `json.dumps(sort_keys=True)`; lane 6 port, S2).
use super::reads::Read;
use super::rows::{CallbackRow, SpanRow};

/// One read of a request parameter as the reader prints it (`kind: read`); every field but
/// `candidate` is what the oracle copy prints for the same read.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ReadRow {
    pub callback: CallbackRow,
    /// The cited registration's listing `candidate` flag (prism's; the copy has no such field).
    pub candidate: bool,
    pub chain: ChainRow,
    pub channel: &'static str,
    /// The root token's column, a UTF-8 byte offset in its line.
    pub column: usize,
    pub definition_line: usize,
    /// `[kind, line, column, stripped line]` entries, from the formal's declaration to the cited
    /// registration (the receiver proof is the registration row's, not repeated here).
    pub evidence: Vec<(String, usize, usize, String)>,
    pub file: String,
    pub formal: FormalRow,
    pub kind: &'static str,
    pub library: &'static str,
    pub line: usize,
    pub registration: RegistrationRef,
    pub root: SpanRow,
    pub site: SpanRow,
    pub token: String,
}

/// The outermost read chain: its bytes and where it ends (line, UTF-8 byte column).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ChainRow {
    pub end_byte: usize,
    pub end_column: usize,
    pub end_line: usize,
    pub start_byte: usize,
}

/// The parameter's declaration, as `ast.arg` spans it: the name through its annotation.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct FormalRow {
    pub column: usize,
    pub end_byte: usize,
    pub line: usize,
    pub name: String,
    pub start_byte: usize,
}

/// The cited registration's position (script site position) and its rank in the handler.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct RegistrationRef {
    pub column: usize,
    pub line: usize,
    pub order: usize,
}

pub fn read_row(read: &Read) -> ReadRow {
    ReadRow {
        callback: CallbackRow {
            end_byte: read.callback.end_byte,
            name: read.callback.name.clone(),
            start_byte: read.callback.start_byte,
        },
        candidate: read.candidate,
        chain: read.chain.clone(),
        channel: read.channel.name(),
        column: read.column,
        definition_line: read.formal.line,
        evidence: read.evidence.clone(),
        file: read.file.clone(),
        formal: read.formal.clone(),
        kind: "read",
        library: "fastapi",
        line: read.line,
        registration: read.registration.clone(),
        root: SpanRow {
            end_byte: read.root.1,
            start_byte: read.root.0,
        },
        site: SpanRow {
            end_byte: read.site.1,
            start_byte: read.site.0,
        },
        token: read.token.clone(),
    }
}
