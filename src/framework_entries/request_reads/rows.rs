//! Census and registration rows as the reader prints them (one JSON object per line, keys in
//! sorted order so a row compares byte for byte with the oracle script's
//! `json.dumps(sort_keys=True)`).
use super::module::{Binding, ImportKind, ModuleCensus, StatementKind};
use super::registration::{Admission, Registration};
use crate::ast::ParsedFile;
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct CensusModuleRow {
    pub file: String,
    pub kind: &'static str,
    pub poison: Vec<String>,
    pub star: bool,
    pub syntax_error: bool,
    pub writes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct CensusNameRow {
    /// Start byte of `binding(name)` with no point (the only binding, unless poisoned).
    pub binding: Option<usize>,
    pub bindings: Vec<BindingRow>,
    pub file: String,
    pub kind: &'static str,
    pub name: String,
    pub single_def: Option<usize>,
    pub single_import: Option<(ImportKind, usize)>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
pub struct BindingRow {
    pub asname: Option<String>,
    pub assigned: Option<String>,
    pub byte: usize,
    pub column: usize,
    pub import_name: Option<String>,
    pub level: Option<usize>,
    pub line: usize,
    pub module: Option<String>,
    pub statement: StatementKind,
}

/// The module row and one row per bound or poisoned name of `file` at repository path `path`.
pub fn census_rows(path: &str, file: &ParsedFile) -> (CensusModuleRow, Vec<CensusNameRow>) {
    let Some(census) = ModuleCensus::build(file) else {
        let row = CensusModuleRow {
            file: path.to_owned(),
            kind: "census_module",
            poison: Vec::new(),
            star: false,
            syntax_error: true,
            writes: Vec::new(),
        };
        return (row, Vec::new());
    };
    let module = CensusModuleRow {
        file: path.to_owned(),
        kind: "census_module",
        poison: census.poison().iter().cloned().collect(),
        star: census.star(),
        syntax_error: false,
        writes: census.writes().iter().cloned().collect(),
    };
    let lines = PythonLines::new(&file.source);
    let mut names: Vec<&String> = census.bindings().keys().collect();
    names.extend(census.poison());
    names.sort();
    names.dedup();
    let rows = names
        .into_iter()
        .map(|name| {
            let mut bindings: Vec<BindingRow> = census
                .bindings()
                .get(name)
                .into_iter()
                .flatten()
                .map(|binding| binding_row(&lines, binding))
                .collect();
            bindings.sort();
            CensusNameRow {
                binding: census.binding(name, None).map(|b| b.start_byte),
                bindings,
                file: path.to_owned(),
                kind: "census_name",
                name: name.clone(),
                single_def: census.single_def(name).map(|b| b.start_byte),
                single_import: census
                    .single_import(name)
                    .map(|(kind, binding)| (kind, binding.start_byte)),
            }
        })
        .collect();
    (module, rows)
}

fn binding_row(lines: &PythonLines, binding: &Binding) -> BindingRow {
    let (line, column) = lines.position(binding.start_byte);
    let import = binding.import.as_ref();
    BindingRow {
        asname: import.and_then(|i| i.asname.clone()),
        assigned: binding.assigned.clone(),
        byte: binding.start_byte,
        column,
        import_name: import.map(|i| i.name.clone()),
        level: import
            .filter(|_| binding.statement == StatementKind::From)
            .map(|i| i.level),
        line,
        module: import.and_then(|i| i.module.clone()),
        statement: binding.statement,
    }
}

/// Line starts as Python's tokenizer sees them (CRLF, CR and LF end a line; a UTF-8 BOM is
/// not part of line 1's columns).
pub struct PythonLines {
    starts: Vec<usize>,
}

impl PythonLines {
    pub fn new(source: &str) -> Self {
        let bytes = source.as_bytes();
        let mut starts = vec![if source.starts_with('\u{feff}') { 3 } else { 0 }];
        let mut i = 0;
        while i < bytes.len() {
            match bytes[i] {
                b'\r' if bytes.get(i + 1) == Some(&b'\n') => {
                    starts.push(i + 2);
                    i += 2;
                    continue;
                }
                b'\r' | b'\n' => starts.push(i + 1),
                _ => {}
            }
            i += 1;
        }
        Self { starts }
    }

    /// `(line, column)`, 1-based line and UTF-8 byte column, of byte offset `byte`.
    pub fn position(&self, byte: usize) -> (usize, usize) {
        let line = self.starts.partition_point(|&start| start <= byte).max(1);
        (line, byte.saturating_sub(self.starts[line - 1]))
    }
}

/// One certified registration as the reader prints it (`kind: registration`); every field but
/// `admission`, `candidate`, `option_keyword` and `option_ruling` is what the oracle copy prints
/// for the same registration. `option_ruling` is `ok` or `refused`; `option_keyword`, present
/// only when refused, names the keyword (or cause) that refuses the site's options.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct RegistrationRow {
    pub admission: Admission,
    pub allocation_byte: usize,
    pub callback: CallbackRow,
    pub candidate: bool,
    pub captures: Vec<(String, String)>,
    pub column: usize,
    pub exact: bool,
    pub file: String,
    /// Whether every formal of the site is classified (E5); a consumer reads only `true` rows.
    pub formals_classified: bool,
    pub kind: &'static str,
    pub line: usize,
    pub method: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub option_keyword: Option<String>,
    pub option_ruling: &'static str,
    pub order: usize,
    pub prefix: String,
    pub receiver: String,
    pub site: SpanRow,
    pub websocket: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct CallbackRow {
    pub end_byte: usize,
    pub name: String,
    pub start_byte: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct SpanRow {
    pub end_byte: usize,
    pub start_byte: usize,
}

pub fn registration_row(registration: &Registration) -> RegistrationRow {
    RegistrationRow {
        admission: registration.admission,
        allocation_byte: registration.allocation_byte,
        callback: CallbackRow {
            end_byte: registration.callback.end_byte,
            name: registration.callback.name.clone(),
            start_byte: registration.callback.start_byte,
        },
        candidate: registration.candidate,
        captures: registration.captures.clone(),
        column: registration.column,
        exact: registration.exact,
        file: registration.file.clone(),
        formals_classified: registration.formals_classified,
        kind: "registration",
        line: registration.line,
        method: registration.method.clone(),
        option_keyword: registration.option_ruling.keyword().map(str::to_owned),
        option_ruling: match registration.option_ruling.keyword() {
            None => "ok",
            Some(_) => "refused",
        },
        order: registration.order,
        prefix: registration.prefix.clone(),
        receiver: registration.receiver.clone(),
        site: SpanRow {
            end_byte: registration.site.1,
            start_byte: registration.site.0,
        },
        websocket: registration.websocket,
    }
}

/// The admitted registrations the option ruling flags, counted by refusing keyword: the
/// tripwire for a real unknown option, printed by the reader on every run.
pub fn flagged_by_keyword(registrations: &[Registration]) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for registration in registrations {
        if registration.admission != Admission::Admitted {
            continue;
        }
        if let Some(keyword) = registration.option_ruling.keyword() {
            *counts.entry(keyword.to_owned()).or_default() += 1;
        }
    }
    counts
}

/// The reader's one-line account of `flagged_by_keyword`, keywords in sorted order:
/// `option_ruling: flagged N admitted registrations[: keyword=count ...]`.
pub fn flagged_line(counts: &BTreeMap<String, usize>) -> String {
    let total: usize = counts.values().sum();
    let mut line = format!("option_ruling: flagged {total} admitted registrations");
    for (index, (keyword, count)) in counts.iter().enumerate() {
        line.push_str(if index == 0 { ": " } else { " " });
        line.push_str(&format!("{keyword}={count}"));
    }
    line
}
