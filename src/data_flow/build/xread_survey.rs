//! SURVEY-ONLY (branch survey/818-refarm, never merged): the #818 reference arm. See README-XREAD-SURVEY.md.
//!
//! One seam: the lvalue span set `assignment_lvalue_spans_on_lines` returns for a C/C++/Java owner in
//! `file.rs`. With none of the env vars below set this module does nothing (one `OnceLock` read).
//!   PRISM_XREAD_SURVEY_SPANS=<jsonl>  replace (default) or drop spans, see MODE
//!   PRISM_XREAD_SURVEY_MODE=drop      the JSONL lists spans to REMOVE from main's set, by (file, start, end)
//!   PRISM_XREAD_SURVEY_DUMP=<jsonl>   write main's set for every C/C++/Java owner (truncates the file)
use crate::access_path::AccessPath;
use crate::ast::PathSpan;
use crate::languages::Language;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::sync::{Mutex, OnceLock};

struct Rec {
    span: PathSpan,
    /// Byte range of the owner the record was dumped for, when present (dump output carries it).
    owner: Option<(usize, usize)>,
}

struct Survey {
    replace: BTreeMap<String, Vec<Rec>>,
    drop: BTreeMap<String, BTreeSet<(usize, usize)>>,
    dump: Option<Mutex<std::fs::File>>,
}

fn parse_line(line: &str) -> Option<(String, Rec)> {
    let v: Value = serde_json::from_str(line).ok()?;
    let num = |k: &str| v.get(k)?.as_u64().map(|n| n as usize);
    let path = v.get("path")?;
    let fields = path
        .get("fields")?
        .as_array()?
        .iter()
        .map(|f| f.as_str().map(str::to_string))
        .collect::<Option<Vec<_>>>()?;
    let owner = match (num("owner_start"), num("owner_end")) {
        (Some(a), Some(b)) => Some((a, b)),
        _ => None,
    };
    Some((
        v.get("file")?.as_str()?.to_string(),
        Rec {
            span: PathSpan {
                path: AccessPath { base: path.get("base")?.as_str()?.to_string(), fields },
                line: num("line")?,
                start_byte: num("start_byte")?,
                end_byte: num("end_byte")?,
            },
            owner,
        },
    ))
}

fn survey() -> Option<&'static Survey> {
    static S: OnceLock<Option<Survey>> = OnceLock::new();
    S.get_or_init(|| {
        let spans = std::env::var("PRISM_XREAD_SURVEY_SPANS").ok();
        let dump = std::env::var("PRISM_XREAD_SURVEY_DUMP").ok();
        if spans.is_none() && dump.is_none() {
            return None;
        }
        let drop_mode = match std::env::var("PRISM_XREAD_SURVEY_MODE").ok().as_deref() {
            None | Some("") | Some("replace") => false,
            Some("drop") => true,
            Some(other) => panic!("PRISM_XREAD_SURVEY_MODE must be replace or drop, got {other:?}"),
        };
        let mut s = Survey { replace: BTreeMap::new(), drop: BTreeMap::new(), dump: None };
        if let Some(p) = spans {
            let text = std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("PRISM_XREAD_SURVEY_SPANS {p}: {e}"));
            for (i, line) in text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()) {
                let (file, rec) = parse_line(line).unwrap_or_else(|| panic!("{p}:{}: unparsable record", i + 1));
                if drop_mode {
                    s.drop.entry(file).or_default().insert((rec.span.start_byte, rec.span.end_byte));
                } else {
                    s.replace.entry(file).or_default().push(rec);
                }
            }
        }
        if let Some(p) = dump {
            s.dump = Some(Mutex::new(std::fs::File::create(&p).unwrap_or_else(|e| panic!("PRISM_XREAD_SURVEY_DUMP {p}: {e}"))));
        }
        eprintln!("xread-survey: ACTIVE (survey-only build); run with `nav --no-cache`, cache is bypassed");
        Some(s)
    })
    .as_ref()
}

/// True when any survey env var is set: callers must bypass every CPG/nav cache.
pub(crate) fn active() -> bool {
    survey().is_some()
}

/// Called right after main's span set for one owner. `owner_bytes` is the owner node's byte range,
/// `lines` its inclusive line range. Identity (and a no-op) when the survey is off or the file is not C/C++/Java.
pub(super) fn apply(
    file: &str,
    language: Language,
    owner_bytes: (usize, usize),
    lines: (usize, usize),
    spans: &mut Vec<PathSpan>,
) {
    let Some(s) = survey() else { return };
    if !matches!(language, Language::C | Language::Cpp | Language::Java) {
        return;
    }
    if let Some(d) = &s.dump {
        let mut out = String::new();
        for sp in spans.iter() {
            out.push_str(
                &json!({
                    "file": file, "line": sp.line, "start_byte": sp.start_byte, "end_byte": sp.end_byte,
                    "path": {"base": sp.path.base, "fields": sp.path.fields},
                    "owner_start": owner_bytes.0, "owner_end": owner_bytes.1,
                })
                .to_string(),
            );
            out.push('\n');
        }
        if let Ok(mut f) = d.lock() {
            let _ = f.write_all(out.as_bytes());
        }
    }
    if let Some(gone) = s.drop.get(file) {
        spans.retain(|sp| !gone.contains(&(sp.start_byte, sp.end_byte)));
    }
    if let Some(recs) = s.replace.get(file) {
        let mut out: Vec<PathSpan> = recs
            .iter()
            .filter(|r| match r.owner {
                Some(o) => o == owner_bytes,
                None => (lines.0..=lines.1).contains(&r.span.line),
            })
            .map(|r| r.span.clone())
            .collect();
        out.sort_by_key(|sp| (sp.line, sp.start_byte, sp.end_byte));
        *spans = out;
    }
}
