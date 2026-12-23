//! `PRISM_PY_CFG_TRACE=1` (Refs #1085): the owner and pair certificates of Python functions and the
//! solver inputs built from them, compared line by line with a second implementation's dump of the same
//! fixtures (`tests/fixtures/py_cfg/expected.dump.jsonl`). Nothing reads the certificates yet: stdout is
//! the same with the variable set.
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::OnceLock;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/py_cfg")
}

/// stdout and stderr of `nav dfg-stats --edges` on the fixtures.
fn run(trace: Option<&str>) -> (String, String) {
    let mut command = crate::prism_bin().unwrap();
    command
        .args(["nav", "--no-cache", "dfg-stats", "--edges", "--repo"])
        .arg(fixtures())
        .env("PRISM_EDGES_BYTES", "1")
        .env_remove("PRISM_PY_CFG_TRACE");
    if let Some(value) = trace {
        command.env("PRISM_PY_CFG_TRACE", value);
    }
    let out = command.output().unwrap();
    assert!(out.status.success());
    (
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    )
}

/// What a dump says, order-free: per owner its facts (each list sorted), per pair its failed conditions.
type Dump = BTreeMap<String, Value>;

fn read(text: &str) -> Dump {
    let mut out = Dump::new();
    for line in text.lines().filter(|line| line.starts_with('{')) {
        let mut row: Value = serde_json::from_str(line).unwrap();
        let fields = row.as_object_mut().unwrap();
        let mut key = String::new();
        for field in ["file", "owner", "first"] {
            key += &format!("{} ", fields.remove(field).unwrap());
        }
        if let Some(pair) = fields.get_mut("pair") {
            let failed = pair.as_array_mut().unwrap().pop().unwrap();
            key += &pair.to_string();
            row = failed;
        } else {
            for list in fields.values_mut().filter_map(Value::as_array_mut) {
                list.sort_by_key(Value::to_string);
            }
        }
        if let Some(old) = out.insert(key.clone(), row.clone()) {
            assert_eq!(old, row, "two rows for {key}");
        }
    }
    out
}

fn dump() -> &'static Dump {
    static DUMP: OnceLock<Dump> = OnceLock::new();
    DUMP.get_or_init(|| read(&run(Some("1")).1))
}

fn owner(name: &str) -> &'static Value {
    let row = dump()
        .iter()
        .find(|(key, row)| key.contains(&format!(" \"{name}\" ")) && row.is_object());
    row.unwrap_or_else(|| panic!("no owner row for {name}")).1
}

#[test]
fn the_dump_equals_the_second_implementations() {
    let expected = std::fs::read_to_string(fixtures().join("expected.dump.jsonl")).unwrap();
    let (want, got) = (read(&expected), dump());
    let mut wrong = Vec::new();
    for key in want
        .keys()
        .chain(got.keys().filter(|k| !want.contains_key(*k)))
    {
        if want.get(key) != got.get(key) {
            wrong.push(format!(
                "{key}\n   want {:?}\n   got  {:?}",
                want.get(key).map(Value::to_string),
                got.get(key).map(Value::to_string)
            ));
        }
    }
    assert!(want.len() > 1000, "control: the expected dump is read");
    let first = wrong
        .iter()
        .take(12)
        .cloned()
        .collect::<Vec<_>>()
        .join("\n");
    assert!(wrong.is_empty(), "{} rows differ\n{first}", wrong.len());
}

/// P8, the review's two transfer witnesses and their controls.
#[test]
fn a_record_that_is_no_store_and_a_store_without_a_record_refuse_the_name() {
    let names = |name: &str| owner(name)["names"].to_string();
    assert_eq!(names("et01"), r#"[["key","transfer_fabricated"]]"#);
    assert_eq!(names("et02"), r#"[["key","transfer_missing"]]"#);
    for control in ["et03", "et04", "et05", "et07", "et12"] {
        assert_eq!(names(control), "[]", "{control}");
    }
}

#[test]
fn the_variable_changes_no_output_and_is_needed_for_the_dump() {
    let (plain, quiet) = run(None);
    let (traced, _) = run(Some("1"));
    assert!(!plain.is_empty() && plain == traced);
    for err in [quiet, run(Some("0")).1] {
        assert!(!err.contains("\"refused\""), "{err}");
    }
    assert!(!dump().is_empty(), "control: `1` writes it");
}

/// Labels that are wrong today, pinned with what CPython does; the slice that changes each is in the file.
#[test]
fn the_rows_of_the_later_slices_have_todays_labels() {
    let rows = std::fs::read_to_string(fixtures().join("s41_rows.expected.json")).unwrap();
    let rows: Vec<Value> = serde_json::from_str(&rows).unwrap();
    let edges: Vec<Value> = run(None)
        .0
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let mut seen = 0;
    for row in rows.iter().filter(|row| row.get("name").is_some()) {
        let edge = edges.iter().find(|edge| {
            edge["from"]["file"] == "s41_rows.py"
                && edge["from"]["path"]["base"] == row["name"]
                && edge["from"]["line"] == row["def"]
                && edge["to"]["line"] == row["use"]
        });
        let edge = edge.unwrap_or_else(|| panic!("no edge for {row}"));
        let label = if edge["confidence"] == "exact" {
            &edge["confidence"]
        } else {
            &edge["doubt"]
        };
        assert_eq!(*label, row["today"], "{row}");
        seen += 1;
    }
    assert_eq!(seen, 10);
}

/// A file that names a hidden reader counts every spelling as a read (`hidden_readers.rs`): the labels of
/// a fixture must not depend on it.
#[test]
fn no_fixture_names_a_hidden_reader() {
    let mut files = 0;
    for entry in std::fs::read_dir(fixtures()).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "py") {
            let text = std::fs::read_to_string(&path).unwrap();
            let words = text.split(|c: char| !c.is_alphanumeric() && c != '_');
            assert!(
                !words
                    .clone()
                    .any(|w| ["eval", "exec", "locals"].contains(&w)),
                "{path:?}"
            );
            files += 1;
        }
    }
    assert_eq!(files, 14);
}
