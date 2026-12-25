//! `PRISM_PY_CFG_TRACE=1` (Refs #1085): the owner and pair certificates of Python functions and the
//! solver inputs built from them, compared line by line with a second implementation's dump of the same
//! fixtures (`tests/fixtures/py_cfg/expected.dump.jsonl`), and the labels the certificates give
//! (`expected.labels.jsonl`). The rows of `s43_*.py` are in files of their own (`expected.*.s43.jsonl`). stdout is the same with the variable set.
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/py_cfg")
}

/// `expected.<name>.jsonl` and `expected.<name>.s43.jsonl`, as one text.
fn expected(name: &str) -> String {
    let read = |end| std::fs::read_to_string(fixtures().join(format!("expected.{name}{end}")));
    read(".jsonl").unwrap() + &read(".s43.jsonl").unwrap()
}

/// Owner and endpoints of the backward CFG-incomplete pairs removed after labeling.
fn order_pruned_pairs() -> BTreeSet<String> {
    std::fs::read_to_string(fixtures().join("expected.order-pruned.jsonl"))
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap().to_string())
        .collect()
}

/// stdout and stderr of `nav dfg-stats --edges` on the fixtures.
fn run(trace: Option<&str>) -> (String, String) {
    run_on(&fixtures(), trace)
}

fn run_on(repo: &Path, trace: Option<&str>) -> (String, String) {
    let mut command = crate::prism_bin().unwrap();
    command
        .args(["nav", "--no-cache", "dfg-stats", "--edges", "--repo"])
        .arg(repo)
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
    let certificates = |line: &&str| line.starts_with('{') && !line.contains("\"moved\"");
    for line in text.lines().filter(certificates) {
        let mut row: Value = serde_json::from_str(line).unwrap();
        let fields = row.as_object_mut().unwrap();
        let mut key = String::new();
        for field in ["file", "owner", "first"] {
            key += &format!("{} ", fields.remove(field).unwrap());
        }
        if let Some(pair) = fields.get_mut("pair") {
            let mut failed = pair.as_array_mut().unwrap().pop().unwrap();
            failed.as_array_mut().unwrap().sort_by_key(Value::to_string);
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

/// The three places where the two implementations are known to differ, put as prism has them. Everything else
/// in the file is the second implementation's own output.
fn as_prism_has_it(want: &mut Dump) {
    let row = |want: &Dump, file: &str, name: &str| {
        let start = format!("\"{file}\" \"{name}\" ");
        let mut keys = want.keys().filter(|key| key.starts_with(&start));
        keys.find(|key| key.ends_with(' ')).unwrap().clone()
    };
    // The solver never kills a definition made for an alias; the other side lists it as killed.
    let et12 = row(want, "s4_transfer.py", "et12");
    let kills = want.get_mut(&et12).unwrap()["kill"].as_array_mut().unwrap();
    assert_eq!(kills.pop(), Some(json!(["97-97", "o", 1403])));
    // `for _, _ in ..`: the other side reads its records from a graph that keeps one per name and line.
    let pa04 = row(want, "s4_pair.py", "pa04");
    let gen = want.get_mut(&pa04).unwrap()["gen"].as_array_mut().unwrap();
    gen.push(json!(["_", 378, "bind:27", "real"]));
    gen.sort_by_key(Value::to_string);
    // The Kelvin sign as a formal: `ast` gives the NFKC form `K`, the records have the file's spelling, so the
    // other side misses the formal's record. The name is refused by `spelling` on both sides.
    let pd01 = row(want, "s4_pair.py", "pd01");
    want.retain(|key, _| !key.starts_with(&pd01));
}

#[test]
fn the_dump_equals_the_second_implementations() {
    let mut want = read(&expected("dump"));
    as_prism_has_it(&mut want);
    let mut got = dump().clone();
    got.retain(|key, _| !key.starts_with("\"s4_pair.py\" \"pd01\" "));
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

/// The coverage the guides state, counted per owner: when every function around both lines of an edge between
/// bare names is certified, each edge has one row, of the function whose solve made it. (An edge between two
/// functions has none.)
#[test]
fn every_edge_of_a_certified_owner_has_a_row() {
    let mut rows = BTreeMap::<String, usize>::new();
    let mut owners = Vec::new();
    let mut pruned = order_pruned_pairs();
    for line in run(Some("1")).1.lines().filter(|l| l.starts_with("{\"")) {
        let row: Value = serde_json::from_str(line).unwrap();
        let owner = json!([row["file"], row["owner"], row["first"]]);
        if let Some(pair) = row["pair"].as_array() {
            // The trace describes the solver's candidates, before rule O.
            let identity = json!([owner[0], owner[1], owner[2], pair[0], pair[1], pair[2]]);
            if pruned.remove(&identity.to_string()) {
                continue;
            }
            let key = json!([owner, pair[0], pair[1], pair[2]]);
            *rows.entry(key.to_string()).or_default() += 1;
        } else if row["refused"].is_array() {
            let line = |field: &str| row[field].as_u64().unwrap();
            let lines = line("first")..=line("last");
            owners.push((owner, lines, row["refused"] == json!([])));
        }
    }
    let mut edges = BTreeMap::<String, (Value, usize)>::new();
    for line in run(None).0.lines() {
        let edge: Value = serde_json::from_str(line).unwrap();
        let (from, to) = (&edge["from"], &edge["to"]);
        let bare = from["path"]["fields"] == json!([]);
        if from["path"] == to["path"] && bare && from["file"] == to["file"] {
            let (name, byte) = (&from["path"]["base"], &from["start_byte"]);
            let key = json!([from["file"], name, byte, from["line"], to["line"]]);
            edges.entry(key.to_string()).or_insert((key, 0)).1 += 1;
        }
    }
    let (mut checked, mut nested) = (0, 0);
    for (key, count) in edges.values() {
        let holds = |lines: &RangeInclusive<u64>| {
            let ends = [&key[3], &key[4]].map(|line| lines.contains(&line.as_u64().unwrap()));
            ends == [true, true]
        };
        let around: Vec<_> = owners
            .iter()
            .filter(|(owner, lines, _)| owner[0] == key[0] && holds(lines))
            .collect();
        if around.is_empty() || !around.iter().all(|(_, _, certified)| *certified) {
            continue;
        }
        let row = |owner: &Value| json!([owner, key[1], key[2], key[4]]).to_string();
        let found = around
            .iter()
            .filter_map(|(owner, ..)| rows.get(&row(owner)));
        assert_eq!(found.sum::<usize>(), *count, "{key}");
        checked += 1;
        nested += usize::from(around.len() > 1);
    }
    assert!(
        checked > 1100 && nested > 20,
        "control: {checked}, {nested}"
    );
}

/// P8, the review's two transfer witnesses and their controls.
#[test]
fn a_record_that_is_no_store_and_a_store_without_a_record_refuse_the_name() {
    let names = |name: &str| owner(name)["names"].to_string();
    let et01 = r#"[["factory","transfer_fabricated"],["key","transfer_fabricated"]]"#;
    assert_eq!(names("et01"), et01);
    // `obj` is a formal without a bare read, which gets no record.
    let et02 = r#"[["key","transfer_missing"],["obj","transfer_formal"]]"#;
    assert_eq!(names("et02"), et02);
    for control in ["et03", "et04", "et05", "et07", "et12"] {
        let names = names(control);
        let wrong = names.contains("fabricated") || names.contains("missing");
        assert!(!wrong, "{control} {names}");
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

/// A name outside ASCII refuses every pair of its owner, in the file's own spelling.
#[test]
fn the_kelvin_sign_is_refused_by_its_spelling() {
    let row = owner("pd01");
    let all = json!([
        ["K", "spelling"],
        ["flag", "spelling"],
        ["\u{212a}", "spelling"]
    ]);
    assert_eq!(row["names"], all);
}

/// Every edge of the fixtures from a definition to a read, and no other, with its label (the few edges from a read
/// back to a definition carry none). A certified pair has the label of the second implementation's graph
/// (`expected.labels.jsonl`, column `why`: `graph`); every other label is the line graph's, also in a function
/// the solver refuses (`refused`).
#[test]
fn a_certified_pair_takes_the_graphs_label() {
    let rows: Vec<Value> = expected("labels")
        .lines()
        .filter(|line| line.starts_with('['))
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let mut got = BTreeMap::<String, Vec<String>>::new();
    for line in run(None).0.lines() {
        let edge: Value = serde_json::from_str(line).unwrap();
        let (from, to) = (&edge["from"], &edge["to"]);
        if from["access"] != "def" || to["access"] != "use" {
            continue;
        }
        let path = |end: &Value| {
            let fields = end["path"]["fields"].as_array().unwrap();
            let parts = std::iter::once(&end["path"]["base"]).chain(fields);
            let parts: Vec<_> = parts.map(|part| part.as_str().unwrap()).collect();
            parts.join(".")
        };
        let ends = (path(from), path(to));
        let key = json!([from["file"], ends, from["start_byte"], to["line"]]);
        let doubt = edge["doubt"].as_str().unwrap_or("exact");
        let label = doubt.replace("cfg_incomplete", "cfg");
        got.entry(key.to_string()).or_default().push(label);
    }
    let mut want = BTreeMap::<String, Vec<String>>::new();
    let mut kinds = BTreeMap::<String, usize>::new();
    let mut pruned = order_pruned_pairs();
    for row in &rows {
        let key = json!([row[0], [row[3], row[4]], row[7], row[6]]);
        let label = row[9].as_str().unwrap().to_owned();
        let identity = json!([row[0], row[1], row[2], row[3], row[7], row[6]]);
        if pruned.remove(&identity.to_string()) {
            assert_eq!(row[3], row[4]);
            assert!(row[5].as_u64().unwrap() > row[6].as_u64().unwrap());
            assert_eq!(label, "cfg");
        } else {
            want.entry(key.to_string()).or_default().push(label);
        }
        if row[8] != row[9] {
            assert_eq!(row[10], "graph");
            let kind = format!("{} to {}", row[8], row[9]);
            *kinds.entry(kind).or_default() += 1;
        }
    }
    assert!(pruned.is_empty(), "unknown rule O rows: {pruned:?}");
    for labels in want.values_mut().chain(got.values_mut()) {
        labels.sort();
    }
    let keys: BTreeSet<_> = want.keys().chain(got.keys()).collect();
    let differ = keys.iter().filter(|key| want.get(**key) != got.get(**key));
    let wrong: Vec<_> = differ
        .map(|key| format!("{key}: want {:?}, got {:?}", want.get(*key), got.get(*key)))
        .collect();
    // The trace names the owner of each stored label that changed, a kill line alone included.
    let changed = rows.iter().filter(|row| row[8] != row[9]);
    let want: BTreeSet<_> = changed
        .map(|row| json!([row[0], row[1], row[2], row[3], row[7], row[6], row[8], row[9]]))
        .map(|row| row.to_string())
        .collect();
    let traced = run(Some("1")).1.replace("cfg_incomplete", "cfg");
    let (mut moved, mut lines) = (BTreeSet::new(), BTreeSet::new());
    for line in traced.lines().filter(|line| line.contains("\"moved\"")) {
        let row: Value = serde_json::from_str(line).unwrap();
        let edge = row["moved"].as_array().unwrap();
        let text = |at: usize| edge[at].as_str().unwrap();
        let kind = |at: usize| text(at).split('@').next().unwrap();
        let (file, owner, first) = (&row["file"], &row["owner"], &row["first"]);
        let ends = (&edge[0], &edge[1], &edge[2]);
        if kind(3) == kind(4) {
            lines.insert(format!(
                "{} {} to {}",
                owner.as_str().unwrap(),
                text(3),
                text(4)
            ));
        } else {
            let row = json!([file, owner, first, ends.0, ends.1, ends.2, kind(3), kind(4)]);
            moved.insert(row.to_string());
        }
    }
    let list = wrong.join("\n");
    assert!(wrong.is_empty(), "{} labels\n{list}", wrong.len());
    assert_eq!(kinds.len(), 8, "control: every kind of move, {kinds:?}");
    assert_eq!(moved, want);
    let another_line = [
        "fj04 killed@233 to killed@231",
        "ke01 killed@409 to killed@414",
        "ke02 killed@422 to killed@425",
        "ke04 killed@440 to killed@445",
        "ma02 killed@23 to killed@21",
        "na16 killed@165 to killed@162",
        "pg03 killed@280 to killed@278",
        "rb01 killed@140 to killed@137",
    ];
    assert_eq!(lines, another_line.map(str::to_owned).into());
}

/// A `moved` row says what is stored. The import's own pair with the `return` is `exact` on the graph, but the
/// alias twin of `hexdigits` has the same ends and is not certified; the worse label is stored, as before.
#[test]
fn a_moved_row_has_the_stored_label() {
    let repo = tempfile::tempdir().unwrap();
    let source = "def f(c):\n    digits = 1\n    hexdigits = digits\n    if c:\n        from string import digits, hexdigits\n    return digits\n";
    std::fs::write(repo.path().join("twin.py"), source).unwrap();
    let (out, err) = run_on(repo.path(), Some("1"));
    let edges = out
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap());
    let line = |end: &Value| end["line"].as_u64().unwrap();
    let stored: Vec<_> = edges
        .filter(|e| (line(&e["from"]), line(&e["to"])) == (5, 6))
        .map(|e| e["doubt"].clone())
        .collect();
    assert_eq!(stored, ["sameline"]);
    let pair = |line: &&str| line.contains("\"pair\"") && line.contains(",6,[]]");
    assert!(
        err.lines().any(|line| pair(&line)),
        "control: a certified pair, {err}"
    );
    assert!(!err.contains("\"moved\""), "{err}");
}

/// A `killed` label names the lowest line on which a statement that overwrites the value starts, of those that
/// lead to the read. A store that runs only after the read is none.
#[test]
fn a_killed_label_names_the_line_of_the_store() {
    let (out, _) = run(None);
    let killed = |file: &str| -> BTreeSet<[u64; 3]> {
        let edges = out
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap());
        let killed = edges.filter(|e| e["doubt"] == "killed" && e["from"]["file"] == file);
        let lines = killed
            .map(|e| [&e["from"]["line"], &e["to"]["line"], &e["kill_line"]].map(Value::as_u64));
        lines.map(|row| row.map(Option::unwrap)).collect()
    };
    // The first is the refused `ha07`'s, the second `ha08`'s, which was `cfg_incomplete`.
    let without_a_loop = BTreeSet::from([[50, 56, 55], [60, 62, 61], [87, 89, 88]]);
    assert_eq!(killed("s42_hidden.py"), without_a_loop);
    // A `for` target stores on the line of its header (20, 52), also in a later turn (`hb06`).
    let loops = BTreeSet::from([[19, 21, 20], [19, 25, 20], [29, 32, 31], [55, 53, 52]]);
    assert_eq!(killed("s43_hidden.py"), loops);
    // The value is overwritten at 414 and 425, before a turn comes back to the read's own store (409, 422) or to
    // the arms (411, 413). In `ke04` it reaches two stores, and the lower one (443) is on an arm that returns.
    // `ke03` has no certificate and keeps the line graph's search, which names the read's own store (430).
    let own = [409, 422, 430, 440];
    let mut rows = killed("s43_rows.py");
    rows.retain(|[_, read, _]| own.contains(read));
    let after = [
        [411, 409, 414],
        [413, 409, 414],
        [424, 422, 425],
        [432, 430, 430],
        [441, 440, 445],
    ];
    assert_eq!(rows, BTreeSet::from(after));
}

/// `dfg_label_loop_carried` counts what is `exact` and read above its definition, by the final label.
#[test]
fn the_loop_counter_follows_the_graphs_label() {
    let (out, _) = run(None);
    let edges = out
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap());
    // A definition and a read of one path: not an argument and its parameter.
    let above = |e: &Value| {
        let (from, to) = (&e["from"], &e["to"]);
        let read = from["access"] == "def" && to["access"] == "use" && from["path"] == to["path"];
        read && to["line"].as_u64() < from["line"].as_u64()
    };
    let counted = edges
        .filter(|e| e["confidence"] == "exact" && above(e))
        .count();
    let stats = crate::prism_bin()
        .unwrap()
        .args(["nav", "--no-cache", "dfg-stats", "--repo"])
        .arg(fixtures())
        .output()
        .unwrap();
    let stats: Value = serde_json::from_slice(&stats.stdout).unwrap();
    assert_eq!(stats["dfg_label_loop_carried"], json!(counted));
    // 42 with the line graph's labels.
    assert_eq!(counted, 48);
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
    assert_eq!(seen, 7);
}

/// A file that names a hidden reader counts every spelling as a read (`hidden_readers.rs`): the labels of
/// a fixture must not depend on it.
#[test]
fn only_the_fixtures_for_it_name_a_hidden_reader() {
    let mut files = 0;
    for entry in std::fs::read_dir(fixtures()).unwrap() {
        let path = entry.unwrap().path();
        // The rows of the files that do name them.
        let hidden = path.ends_with("s42_hidden.py") || path.ends_with("s43_hidden.py");
        if path.extension().is_some_and(|e| e == "py") {
            let text = std::fs::read_to_string(&path).unwrap();
            let words = text.split(|c: char| !c.is_alphanumeric() && c != '_');
            let named = words.filter(|w| ["eval", "exec", "locals"].contains(w));
            let named: BTreeSet<_> = named.collect();
            assert_eq!(named.len(), if hidden { 3 } else { 0 }, "{path:?}");
            files += 1;
        }
    }
    assert_eq!(files, 18);
}
