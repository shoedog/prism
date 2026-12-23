//! Reads of builtin-scalar path and query parameters in certified FastAPI handlers (lane 6
//! port, S2; Refs #845): the pilot script's `_hp_certificates` and `_HPReads` for the one
//! family S2 claims, as reader rows with byte spans.
//!
//! A handler's registrations (every certified one, admitted or not) decide its claims: a
//! parameter is claimed when every registration gives it the same channel and some registration
//! has an exact path; the read cites the first such registration and is printed only when the
//! listing admits it ("select first, admit second"). A handler with a formal S2 cannot classify
//! and that could make the script refuse it yields nothing (`formal.rs`), and so does a handler
//! whose definition holds a type-parameter list (S2 fold 1, E2: `uses.rs` reads a declared type
//! parameter as a load, and the script's binding scan counts one under `match`).
use super::field::{fields, Channel, Field};
use super::formal::{classify, expression, formals, Class};
use super::inventory::Inventory;
use super::module::ModuleCensus;
use super::projection::chain;
use super::read_rows::{ChainRow, FormalRow, RegistrationRef};
use super::registration::{Admission, Handler, Registration};
use super::rows::PythonLines;
use super::syntax::{children, field, ungroup};
use super::uses::{type_parameters, visited, Tokens};
use crate::ast::ParsedFile;
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

/// One read of a claimed request parameter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Read {
    pub file: String,
    /// The parameter's name (NFKC-normalized, as Python spells it).
    pub token: String,
    /// The root token's line (1-based) and column (UTF-8 bytes).
    pub line: usize,
    pub column: usize,
    pub root: (usize, usize),
    pub chain: ChainRow,
    pub formal: FormalRow,
    pub channel: Channel,
    pub callback: Handler,
    /// The cited registration's site, as the listing spans it.
    pub site: (usize, usize),
    pub registration: RegistrationRef,
    /// The cited registration's listing `candidate` flag.
    pub candidate: bool,
    pub evidence: Vec<(String, usize, usize, String)>,
}

/// The reads of every certified handler of the inventory, in file and source order.
pub fn reads(inventory: &Inventory, registrations: &[Registration]) -> Vec<Read> {
    reads_with(|path| inventory.files().get(path), registrations)
}

/// `reads` over the files `lookup` answers for (a review's stage one reads its own parsed files).
pub(super) fn reads_with<'f>(
    lookup: impl Fn(&str) -> Option<&'f ParsedFile>,
    registrations: &[Registration],
) -> Vec<Read> {
    let mut handlers: BTreeMap<(&str, usize, usize), Vec<&Registration>> = BTreeMap::new();
    for registration in registrations {
        let key = (
            registration.file.as_str(),
            registration.callback.start_byte,
            registration.callback.end_byte,
        );
        handlers.entry(key).or_default().push(registration);
    }
    let mut censuses: BTreeMap<&str, Option<ModuleCensus>> = BTreeMap::new();
    let mut out = Vec::new();
    for ((path, start, _), mut group) in handlers {
        let Some(file) = lookup(path) else {
            continue;
        };
        let census = censuses
            .entry(path)
            .or_insert_with(|| ModuleCensus::build(file));
        let Some(census) = census.as_ref() else {
            continue;
        };
        let Some((statement, def)) = handler(file, start) else {
            continue;
        };
        group.sort_by_key(|registration| registration.order);
        out.extend(handler_reads(file, census, statement, def, &group));
    }
    out.sort_by(|a, b| (&a.file, a.line, a.column).cmp(&(&b.file, b.line, b.column)));
    out
}

/// The module-level statement starting at `start` and its `function_definition`.
fn handler(file: &ParsedFile, start: usize) -> Option<(Node<'_>, Node<'_>)> {
    let statement =
        (children(file.tree.root_node()).into_iter()).find(|s| s.start_byte() == start)?;
    let def = match statement.kind() {
        "decorated_definition" => field(statement, "definition")?,
        _ => statement,
    };
    (def.kind() == "function_definition").then_some((statement, def))
}

fn handler_reads(
    file: &ParsedFile,
    census: &ModuleCensus,
    statement: Node<'_>,
    def: Node<'_>,
    registrations: &[&Registration],
) -> Vec<Read> {
    if type_parameters(statement) {
        return Vec::new();
    }
    let captured: BTreeSet<String> = (registrations.iter())
        .flat_map(|registration| registration.captures.iter().map(|(name, _)| name.clone()))
        .collect();
    let formals = formals(file, def);
    let mut scalars = Vec::new();
    for formal in &formals {
        match classify(file, census, formal, &captured) {
            Class::Unknown => return Vec::new(),
            Class::Scalar(scalar) => scalars.push((formal, scalar)),
            Class::Inert => {}
        }
    }
    let claims = fields(&scalars, registrations);
    if claims.is_empty() {
        return Vec::new();
    }
    let tokens = Tokens::new(file, statement);
    let source = Source::new(file);
    let mut out = Vec::new();
    for claim in &claims {
        if claim.cited.admission != Admission::Admitted {
            continue;
        }
        for root in tokens.loads(&claim.formal.name, claim.formal.identifier, def) {
            let Some(top) = chain(file, root, claim.scalar).filter(|&top| visited(top, def)) else {
                continue;
            };
            out.push(read(&source, claim, root, top));
        }
    }
    out
}

fn read(source: &Source, claim: &Field<'_, '_>, root: Node<'_>, top: Node<'_>) -> Read {
    let (formal, cited) = (claim.formal, claim.cited);
    let (line, column) = source.positions.position(root.start_byte());
    let (end_line, end_column) = source.positions.position(top.end_byte());
    let (formal_start, formal_end) = formal.span();
    let (formal_line, formal_column) = source.positions.position(formal_start);
    let mut evidence = Vec::new();
    if let Some(default) = formal.default {
        evidence.push(source.entry("fallback", ungroup(default).start_byte()));
    }
    if let Some(annotation) = formal.annotation {
        evidence.push(source.entry("type", expression(annotation).start_byte()));
    }
    evidence.push(source.entry("formal", formal_start));
    evidence.push(source.entry("read", root.start_byte()));
    let registration = RegistrationRef {
        column: cited.column,
        line: cited.line,
        order: cited.order,
    };
    evidence.push((
        "registration".to_owned(),
        cited.line,
        cited.column,
        source.text(cited.line),
    ));
    Read {
        file: cited.file.clone(),
        token: formal.name.clone(),
        line,
        column,
        root: (root.start_byte(), root.end_byte()),
        chain: ChainRow {
            end_byte: top.end_byte(),
            end_column,
            end_line,
            start_byte: top.start_byte(),
        },
        formal: FormalRow {
            column: formal_column,
            end_byte: formal_end,
            line: formal_line,
            name: formal.name.clone(),
            start_byte: formal_start,
        },
        channel: claim.channel,
        callback: cited.callback.clone(),
        site: cited.site,
        registration,
        candidate: cited.candidate,
        evidence,
    }
}

/// A file's lines as the script's `_Mod.line` reads them (`str.splitlines`, stripped) and as
/// Python's tokenizer positions bytes in them.
struct Source {
    lines: Vec<String>,
    positions: PythonLines,
}

impl Source {
    fn new(file: &ParsedFile) -> Self {
        Self {
            lines: python_lines(&file.source),
            positions: PythonLines::new(&file.source),
        }
    }

    fn text(&self, line: usize) -> String {
        (self.lines.get(line.wrapping_sub(1)))
            .map_or_else(String::new, |text| py_strip(text).to_owned())
    }

    /// `_Mod.entry(kind, node)` of a node starting at `byte`.
    fn entry(&self, kind: &str, byte: usize) -> (String, usize, usize, String) {
        let (line, column) = self.positions.position(byte);
        (kind.to_owned(), line, column, self.text(line))
    }
}

/// The script's `_HPModule.lines` (`re.split(rb'\r\n|\r|\n', ..)`) of the source without a
/// leading byte order mark: a form feed, a vertical tab or a Unicode line separator splits no line.
pub(super) fn python_lines(source: &str) -> Vec<String> {
    let text = source.strip_prefix('\u{feff}').unwrap_or(source);
    let mut lines = Vec::new();
    let (mut start, bytes) = (0, text.as_bytes());
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'\r' | b'\n' => {
                lines.push(text[start..at].to_owned());
                let crlf = bytes[at] == b'\r' && bytes.get(at + 1) == Some(&b'\n');
                at += if crlf { 2 } else { 1 };
                start = at;
            }
            _ => at += 1,
        }
    }
    if start < text.len() {
        lines.push(text[start..].to_owned());
    }
    lines
}

/// Python's `str.strip()`: Rust's whitespace plus the information separators `\x1c`-`\x1f`.
fn py_strip(text: &str) -> &str {
    text.trim_matches(|c: char| c.is_whitespace() || ('\x1c'..='\x1f').contains(&c))
}
