//! SURVEY-ONLY (branch survey/818-refarm, never merged): the #818 reference arm. See README-XREAD-SURVEY.md.
//!
//! One seam: the lvalue span set `assignment_lvalue_spans_on_lines` returns for a C/C++/Java owner in
//! `file.rs`. With none of the env vars below set this module does nothing (one `OnceLock` read).
//!   PRISM_XREAD_SURVEY_SPANS=<jsonl>  replace (default) or drop spans, see MODE
//!   PRISM_XREAD_SURVEY_MODE=drop      the JSONL lists spans to REMOVE from main's set, by (file, start, end)
//!   PRISM_XREAD_SURVEY_DUMP=<jsonl>   write main's set for every C/C++/Java owner (truncates the file)
//!   PRISM_XREAD_SURVEY_GLOBAL_FALLBACK=1 opt Go/Rust into S0h intervention tooling
use crate::access_path::AccessPath;
use crate::ast::PathSpan;
use crate::languages::Language;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufReader, BufWriter, Read, Write};
use std::sync::{Mutex, OnceLock};

struct Rec {
    span: PathSpan,
    /// Byte range of the owner the record was dumped for, when present (dump output carries it).
    owner: Option<(usize, usize)>,
}

type OwnerSpans = BTreeMap<(usize, usize), Vec<PathSpan>>;
type Replacements = BTreeMap<String, OwnerSpans>;

struct Survey {
    files: Option<String>,
    prepared: Mutex<Replacements>,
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
                path: AccessPath {
                    base: path.get("base")?.as_str()?.to_string(),
                    fields,
                },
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
        let files = env("PRISM_XREAD_SURVEY_FILES");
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
        let mut s = Survey { files, prepared: Mutex::new(BTreeMap::new()), files_dump, replace: BTreeMap::new(), drop: BTreeMap::new(), dump: None };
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

// S0h global-fallback is an explicit acceptance-tooling intervention. Default
// inventories and all existing C/Cpp/Java records keep their original bytes.
fn intervention_family(language: Language) -> bool {
    matches!(language, Language::C | Language::Cpp | Language::Java)
        || (matches!(language, Language::Go | Language::Rust)
            && std::env::var("PRISM_XREAD_SURVEY_GLOBAL_FALLBACK").as_deref() == Ok("1"))
}

/// Called right after main's span set for one owner. `owner_bytes` is the owner node's byte range,
/// `lines` its inclusive line range. Go/Rust require the global-fallback opt-in.
pub(super) fn apply(
    file: &str,
    language: Language,
    owner_bytes: (usize, usize),
    lines: (usize, usize),
    spans: &mut Vec<PathSpan>,
) {
    let Some(s) = survey() else { return };
    if !intervention_family(language) {
        return;
    }
    if s.files.is_some() {
        replace(
            &s.prepared.lock().expect("survey state lock"),
            file,
            owner_bytes,
            spans,
        );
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
// Hash the identical v1 JSON bytes without copying census source texts or all input rows.
struct HashWriter(sha2::Sha256);
impl Write for HashWriter {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        use sha2::Digest;
        self.0.update(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
fn hash_json(value: &impl serde::Serialize) -> String {
    use sha2::Digest;
    let mut out = HashWriter(sha2::Sha256::new());
    serde_json::to_writer(&mut out, value).unwrap();
    format!("{:x}", out.0.finalize())
}
fn input_digest(
    files: &BTreeMap<String, &crate::ast::ParsedFile>,
    census: &crate::call_graph::c::macro_census::CMacroCensus,
) -> String {
    use sha2::Digest;
    let mut shared = BTreeMap::new();
    let mut out = HashWriter(sha2::Sha256::new());
    out.write_all(b"[\"dfg-build-inputs-v1\",[").unwrap();
    for (i, (f, p)) in files.iter().enumerate() {
        if i > 0 {
            out.write_all(b",").unwrap();
        }
        let key = (
            p.c_census_texts()
                .map(|t| std::sync::Arc::as_ptr(t) as usize),
            p.c_census_lost()
                .map(|t| std::sync::Arc::as_ptr(t) as usize),
        );
        let extra = shared.entry(key).or_insert_with(|| {
            hash_json(&(
                p.c_census_texts().map(|t| &**t),
                p.c_census_lost().map(|t| &**t),
            ))
        });
        serde_json::to_writer(
            &mut out,
            &json!([f, hash(p.source.as_bytes()), p.language, extra]),
        )
        .unwrap();
    }
    out.write_all(b"],").unwrap();
    serde_json::to_writer(&mut out, &census.digest()).unwrap();
    out.write_all(b"]").unwrap();
    format!("{:x}", out.0.finalize())
}
fn file_inventory(f: &str, p: &crate::ast::ParsedFile, census: &str) -> Value {
    let mut nodes = vec![p.tree.root_node()];
    let mut candidates = Vec::new();
    while let Some(n) = nodes.pop() {
        nodes.extend(n.named_children(&mut n.walk()));
        if matches!(
            n.kind(),
            "identifier"
                | "field_identifier"
                | "field_expression"
                | "subscript_expression"
                | "field_access"
                | "array_access"
        ) {
            for path in p.recorded_write_paths(n) {
                candidates.push(span_value(
                    p,
                    &PathSpan {
                        path,
                        line: n.start_position().row + 1,
                        start_byte: n.start_byte(),
                        end_byte: n.end_byte(),
                    },
                ));
            }
        }
    }
    candidates.sort_by_key(|s| s["start_byte"].as_u64().unwrap());
    // Same producer pass set as file.rs: all_functions + dfg_owner_name, including
    // both template passes, local/anonymous-class methods and empty-span owners.
    // Never collapse by (name,line); the replacement seam addresses owner bytes.
    let owners: Vec<_> = p
        .all_functions()
        .into_iter()
        .filter_map(|n| {
            let name = p.dfg_owner_name(&n)?;
            let (a, b) = p.node_line_range(&n);
            let spans: Vec<_> = p
                .assignment_lvalue_spans_on_lines(&n, &(a..=b).collect())
                .iter()
                .map(|s| span_value(p, s))
                .collect();
            let lo = candidates
                .partition_point(|s| s["start_byte"].as_u64().unwrap() < n.start_byte() as u64);
            let hi = candidates
                .partition_point(|s| s["start_byte"].as_u64().unwrap() <= n.end_byte() as u64);
            let mut allowed: Vec<_> = candidates[lo..hi]
                .iter()
                .filter(|s| s["end_byte"].as_u64().unwrap() <= n.end_byte() as u64)
                .cloned()
                // The DFG seam's raw multiset is authoritative: retain keyword
                // text and same-line ancestor spans even outside owner bytes.
                // Only candidate gains above are kind/byte constrained.
                .chain(spans.iter().cloned())
                .collect();
            allowed.sort_by_key(Value::to_string);
            allowed.dedup();
            Some(
                json!({"owner":[n.start_byte(),n.end_byte(),name],"allowed":allowed,"spans":spans}),
            )
        })
        .collect();
    json!({"file":f,"source_sha256":hash(p.source.as_bytes()),"language":p.language,
            "grammar":env!("GRAMMAR_FINGERPRINT"),"census":census,"owners":owners})
}
fn write_inventory(
    out: &mut impl Write,
    files: &BTreeMap<String, &crate::ast::ParsedFile>,
    census: &str,
) {
    let selected: Vec<_> = files
        .iter()
        .filter(|(_, p)| intervention_family(p.language))
        .map(|(f, _)| f)
        .collect();
    out.write_all(b"{\"schema\":1,\"mode\":\"replace-files\",\"selected\":")
        .unwrap();
    serde_json::to_writer(&mut *out, &selected).unwrap();
    out.write_all(b",\"files\":[").unwrap();
    for (i, f) in selected.iter().enumerate() {
        if i > 0 {
            out.write_all(b",").unwrap();
        }
        serde_json::to_writer(&mut *out, &file_inventory(f, files[*f], census)).unwrap();
    }
    out.write_all(b"]}").unwrap();
}
fn validate_file(r: &Value, mut expected: Value) -> OwnerSpans {
    let owners = r["owners"].as_array().expect("complete owners required");
    assert_eq!(
        owners
            .iter()
            .map(|o| o["owner"].to_string())
            .collect::<BTreeSet<_>>()
            .len(),
        owners.len(),
        "duplicate owner"
    );
    let canonical = expected["owners"].as_array_mut().unwrap();
    assert_eq!(owners.len(), canonical.len(), "missing/extra owner");
    let mut decoded = BTreeMap::new();
    for (owner, b) in owners.iter().zip(canonical) {
        let allowed: BTreeSet<_> = b["allowed"]
            .as_array()
            .unwrap()
            .iter()
            .map(Value::to_string)
            .collect();
        for span in owner["spans"].as_array().expect("explicit ordered spans") {
            assert!(
                allowed.contains(&span.to_string()),
                "unknown owner/range/path/bytes"
            );
        }
        b["spans"] = owner["spans"].clone();
        let key = (
            b["owner"][0].as_u64().unwrap() as usize,
            b["owner"][1].as_u64().unwrap() as usize,
        );
        assert!(
            decoded.insert(key, decode_spans(&owner["spans"])).is_none(),
            "duplicate owner range"
        );
    }
    assert_eq!(
        r, &expected,
        "stale identity or duplicate/conflicting/unknown owner"
    );
    decoded
}
fn decode_spans(spans: &Value) -> Vec<PathSpan> {
    spans
        .as_array()
        .unwrap()
        .iter()
        .map(|s| PathSpan {
            path: serde_json::from_value(s["path"].clone()).expect("validated path"),
            line: s["line"].as_u64().unwrap() as usize,
            start_byte: s["start_byte"].as_u64().unwrap() as usize,
            end_byte: s["end_byte"].as_u64().unwrap() as usize,
        })
        .collect()
}
fn replace(decoded: &Replacements, file: &str, owner: (usize, usize), spans: &mut Vec<PathSpan>) {
    if let Some(owners) = decoded.get(file) {
        *spans = owners.get(&owner).expect("unknown owner").clone();
    }
}

// A serde seed consumes one array element before requesting the next. Only path strings and
// decoded replacement spans survive a file; no whole intervention/catalogue Value is retained.
struct FileRecords<'a, F> {
    expected: &'a mut F,
    decoded: &'a mut Replacements,
    names: &'a mut Vec<String>,
}
impl<'de, F: FnMut(&str) -> Value> serde::de::DeserializeSeed<'de> for FileRecords<'_, F> {
    type Value = ();
    fn deserialize<D: serde::Deserializer<'de>>(self, d: D) -> Result<(), D::Error> {
        d.deserialize_seq(self)
    }
}
impl<'de, F: FnMut(&str) -> Value> serde::de::Visitor<'de> for FileRecords<'_, F> {
    type Value = ();
    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("file array")
    }
    fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        while let Some(record) = seq.next_element::<Value>()? {
            let name = record["file"].as_str().expect("file path");
            assert!(!self.decoded.contains_key(name), "duplicate file");
            let spans = validate_file(&record, (self.expected)(name));
            self.names.push(name.to_string());
            self.decoded.insert(name.to_string(), spans);
        }
        Ok(())
    }
}
struct Document<F>(F);
impl<'de, F: FnMut(&str) -> Value> serde::de::Visitor<'de> for Document<F> {
    type Value = Replacements;
    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("v1 intervention object")
    }
    fn visit_map<A: serde::de::MapAccess<'de>>(
        mut self,
        mut map: A,
    ) -> Result<Replacements, A::Error> {
        let mut seen = BTreeSet::new();
        let mut decoded = BTreeMap::new();
        let mut names = Vec::new();
        let mut selected = None;
        while let Some(key) = map.next_key::<String>()? {
            assert!(seen.insert(key.clone()), "duplicate top-level field");
            match key.as_str() {
                "schema" => assert_eq!(map.next_value::<u64>()?, 1, "schema"),
                "mode" => assert_eq!(map.next_value::<String>()?, "replace-files", "mode"),
                "selected" => selected = Some(map.next_value::<Vec<String>>()?),
                "files" => map.next_value_seed(FileRecords {
                    expected: &mut self.0,
                    decoded: &mut decoded,
                    names: &mut names,
                })?,
                _ => panic!("unknown top-level field"),
            }
        }
        assert_eq!(seen.len(), 4, "missing top-level field");
        assert_eq!(
            selected.expect("selected required"),
            names,
            "schema/mode/selection"
        );
        Ok(decoded)
    }
}
fn read_intervention(input: impl Read, expected: impl FnMut(&str) -> Value) -> Replacements {
    use serde::Deserializer;
    let mut de = serde_json::Deserializer::from_reader(input);
    let decoded = (&mut de)
        .deserialize_map(Document(expected))
        .expect("survey JSON/UTF8");
    de.end().expect("trailing survey JSON");
    decoded
}

struct Phase(&'static str, std::time::Instant);
impl Phase {
    fn new(name: &'static str) -> Self {
        let phase = Self(name, std::time::Instant::now());
        phase.log("begin");
        phase
    }
    fn log(&self, event: &str) {
        if std::env::var_os("XREAD_TIMING").is_some() {
            eprintln!(
                "xread-survey-phase {} {event} {:.3}s peak_rss_bytes={:?}",
                self.0,
                self.1.elapsed().as_secs_f64(),
                crate::process_usage::ru_maxrss_bytes()
            );
        }
    }
}
impl Drop for Phase {
    fn drop(&mut self) {
        self.log("end");
    }
}

pub(super) fn prepare(
    files: &BTreeMap<String, &crate::ast::ParsedFile>,
    census: &crate::call_graph::c::macro_census::CMacroCensus,
) {
    let Some(s) = survey() else { return };
    if s.files.is_none() && s.files_dump.is_none() {
        return;
    }
    // Inventory is the outer workflow; dump/validate include their per-file construction.
    let _inventory = Phase::new("inventory");
    let digest = input_digest(files, census);
    if let Some(path) = &s.files {
        let _phase = Phase::new("validate");
        let decoded = read_intervention(
            BufReader::new(std::fs::File::open(path).expect("survey file read")),
            |name| {
                let p = files.get(name).expect("unknown file");
                assert!(
                    intervention_family(p.language),
                    "unknown file family"
                );
                file_inventory(name, p, &digest)
            },
        );
        *s.prepared.lock().expect("survey state lock") = decoded;
    }
    if let Some(path) = &s.files_dump {
        let _phase = Phase::new("dump");
        let mut out = BufWriter::new(std::fs::File::create(path).expect("survey dump create"));
        write_inventory(&mut out, files, &digest);
        out.flush().expect("survey dump flush");
    }
}
#[cfg(test)]
#[path = "../../../tests/xread_tools/arm_tests.rs"]
mod tests;
