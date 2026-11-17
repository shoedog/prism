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
    files: Option<Value>,
    files_dump: Option<String>,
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
        let env = |key| std::env::var_os(key).map(|s| s.into_string().expect("non-UTF8 survey variable"));
        let files = env("PRISM_XREAD_SURVEY_FILES").map(|p| serde_json::from_slice(&std::fs::read(p).expect("survey file read")).expect("survey JSON/UTF8"));
        let files_dump = env("PRISM_XREAD_SURVEY_FILES_DUMP");
        if files.is_some() || files_dump.is_some() {
            assert!(spans.is_none() && dump.is_none() && std::env::var_os("PRISM_XREAD_SURVEY_MODE").is_none(), "v1 and legacy survey variables cannot mix");
        }
        if spans.is_none() && dump.is_none() && files.is_none() && files_dump.is_none() {
            return None;
        }
        let drop_mode = match std::env::var("PRISM_XREAD_SURVEY_MODE").ok().as_deref() {
            None | Some("") | Some("replace") => false,
            Some("drop") => true,
            Some(other) => panic!("PRISM_XREAD_SURVEY_MODE must be replace or drop, got {other:?}"),
        };
        let mut s = Survey { files, files_dump, replace: BTreeMap::new(), drop: BTreeMap::new(), dump: None };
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
    if let Some(doc) = &s.files {
        replace(doc, file, owner_bytes, spans);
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

fn hash(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(bytes))
}
fn span_value(p: &crate::ast::ParsedFile, s: &PathSpan) -> Value {
    json!({"line":s.line,"start_byte":s.start_byte,"end_byte":s.end_byte,"path":s.path,
           "text":p.source.get(s.start_byte..s.end_byte).expect("invalid survey span bytes")})
}
fn inventory(files: &BTreeMap<String, &crate::ast::ParsedFile>, census: &crate::call_graph::c::macro_census::CMacroCensus) -> Value {
    let mut shared = BTreeMap::new();
    let inputs: Vec<_> = files.iter().map(|(f,p)| {
        let key = (p.c_census_texts().map(|t| std::sync::Arc::as_ptr(t) as usize),
                   p.c_census_lost().map(|t| std::sync::Arc::as_ptr(t) as usize));
        let extra = shared.entry(key).or_insert_with(|| hash(&serde_json::to_vec(&json!([p.c_census_texts().map(|t| &**t),p.c_census_lost().map(|t| &**t)])).unwrap()));
        json!([f,hash(p.source.as_bytes()),p.language,extra])
    }).collect();
    let census = hash(&serde_json::to_vec(&json!(["dfg-build-inputs-v1",inputs,census.digest()])).unwrap());
    let records: Vec<_> = files.iter().filter(|(_,p)| matches!(p.language,Language::C|Language::Cpp|Language::Java)).map(|(f,p)| {
        let mut nodes = vec![p.tree.root_node()];
        let mut candidates = Vec::new();
        while let Some(n) = nodes.pop() {
            nodes.extend(n.named_children(&mut n.walk()));
            if matches!(n.kind(),"identifier"|"field_identifier"|"field_expression"|"subscript_expression"|"field_access"|"array_access") {
                for path in p.recorded_write_paths(n) { candidates.push(span_value(p,&PathSpan {
                    path,line:n.start_position().row+1,start_byte:n.start_byte(),end_byte:n.end_byte()})); }
            }
        }
        let owners: Vec<_> = p.all_functions().into_iter().filter_map(|n| {
            let name = p.dfg_owner_name(&n)?;
            let (a,b) = p.node_line_range(&n);
            let spans: Vec<_> = p.assignment_lvalue_spans_on_lines(&n,&(a..=b).collect()).iter().map(|s| span_value(p,s)).collect();
            let mut allowed: Vec<_> = candidates.iter().filter(|s| s["start_byte"].as_u64().unwrap() >= n.start_byte() as u64 && s["end_byte"].as_u64().unwrap() <= n.end_byte() as u64).cloned().chain(spans.iter().cloned()).collect();
            allowed.sort_by_key(Value::to_string); allowed.dedup();
            Some(json!({"owner":[n.start_byte(),n.end_byte(),name],"allowed":allowed,"spans":spans}))
        }).collect();
        json!({"file":f,"source_sha256":hash(p.source.as_bytes()),"language":p.language,
            "grammar":env!("GRAMMAR_FINGERPRINT"),"census":census,"owners":owners})
    }).collect();
    json!({"schema":1,"mode":"replace-files","selected":records.iter().map(|r| &r["file"]).collect::<Vec<_>>(),"files":records})
}
fn validate(doc: &Value, base: &Value) {
    let records = doc["files"].as_array().expect("files must be explicit");
    let selected: Vec<_> = records.iter().map(|r| r["file"].as_str().expect("file path")).collect();
    assert_eq!(selected.iter().collect::<BTreeSet<_>>().len(),selected.len(),"duplicate file");
    assert_eq!(doc,&json!({"schema":1,"mode":"replace-files","selected":selected,"files":records}),"schema/mode/selection");
    for r in records {
        let mut expected = base["files"].as_array().unwrap().iter().find(|b| b["file"]==r["file"]).expect("unknown file").clone();
        let owners = r["owners"].as_array().expect("complete owners required");
        assert_eq!(owners.iter().map(|o| o["owner"].to_string()).collect::<BTreeSet<_>>().len(),owners.len(),"duplicate owner");
        let canonical = expected["owners"].as_array_mut().unwrap();
        assert_eq!(owners.len(),canonical.len(),"missing/extra owner");
        for (owner,b) in owners.iter().zip(canonical) {
            for span in owner["spans"].as_array().expect("explicit ordered spans") {
                assert!(b["allowed"].as_array().unwrap().contains(span),"unknown owner/range/path/bytes");
            }
            b["spans"] = owner["spans"].clone();
        }
        assert_eq!(r,&expected,"stale identity or duplicate/conflicting/unknown owner");
    }
}
fn decode_spans(spans: &Value) -> Vec<PathSpan> {
    spans.as_array().unwrap().iter().map(|s| {
        let mut rec = s.clone(); rec["file"] = json!("");
        parse_line(&rec.to_string()).expect("validated span").1.span
    }).collect()
}
fn replace(doc: &Value, file: &str, owner: (usize,usize), spans: &mut Vec<PathSpan>) {
    if let Some(f) = doc["files"].as_array().unwrap().iter().find(|f| f["file"]==file) {
        let o = f["owners"].as_array().unwrap().iter().find(|o| o["owner"][0]==owner.0 && o["owner"][1]==owner.1).expect("unknown owner");
        *spans = decode_spans(&o["spans"]);
    }
}
pub(super) fn prepare(files: &BTreeMap<String, &crate::ast::ParsedFile>, census: &crate::call_graph::c::macro_census::CMacroCensus) {
    let Some(s) = survey() else { return };
    if s.files.is_none() && s.files_dump.is_none() { return; }
    let base = inventory(files,census);
    if let Some(doc) = &s.files { validate(doc,&base); }
    if let Some(path) = &s.files_dump { std::fs::write(path,serde_json::to_vec(&base).unwrap()).expect("survey dump write"); }
}
#[cfg(test)]
#[path = "../../../tests/xread_tools/arm_tests.rs"]
mod tests;
