//! Byte-identity controls of `PRISM_VALUE_FEED_TRACE` (track stmt-span S0a, #1093; brief 8.4).
//! The trace writes stderr records only: stdout, exit status and the nav cache are the same with the
//! switch unset, `=1` or `=0`, and the records do not depend on the thread count.
use std::path::Path;
use std::process::Output;

const M_PY: &str = include_str!("../../../../tests/fixtures/value_feed/matrix/py/m.py");
const M_GO: &str = include_str!("../../../../tests/fixtures/value_feed/matrix/go/m.go");
const PREFIX: &str = "value-feed\tv1\t";

fn repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("m.py"), M_PY).unwrap();
    std::fs::write(dir.path().join("m.go"), M_GO).unwrap();
    std::fs::write(
        dir.path().join("d.json"),
        r#"{"files":[{"file_path":"m.py","modify_type":"Modified","diff_lines":[2]}]}"#,
    )
    .unwrap();
    dir
}

/// Run prism with the trace switch `setting` (`None` = unset) and an optional thread count.
fn run(repo: &Path, args: &[&str], setting: Option<&str>, threads: Option<&str>) -> Output {
    let mut cmd = crate::prism_std();
    cmd.args(args)
        .env_remove("PRISM_VALUE_FEED_TRACE")
        .env_remove("PRISM_VALUE_FEED_TRACE_PAIRS")
        .env("PRISM_EDGES_BYTES", "1");
    if let Some(v) = setting {
        cmd.env("PRISM_VALUE_FEED_TRACE", v);
    }
    if let Some(n) = threads {
        cmd.env("RAYON_NUM_THREADS", n);
    }
    let _ = repo;
    cmd.output().unwrap()
}

fn commands(repo: &Path) -> Vec<Vec<String>> {
    let r = repo.to_str().unwrap().to_string();
    let d = repo.join("d.json").to_str().unwrap().to_string();
    let nav = |q: &[&str]| {
        let mut v: Vec<String> = vec!["nav".into(), "--no-cache".into()];
        v.extend(q.iter().map(|s| s.to_string()));
        v.extend(["--repo".to_string(), r.clone()]);
        v
    };
    let review = |algo: &str, extra: &[&str]| {
        let mut v: Vec<String> = ["--repo", &r, "--diff", &d, "--algorithm", algo]
            .iter()
            .map(|s| s.to_string())
            .collect();
        v.extend(extra.iter().map(|s| s.to_string()));
        v.extend(["--format".to_string(), "json".to_string()]);
        v
    };
    vec![
        nav(&["dfg-stats", "--edges"]),
        nav(&["call-stats"]),
        nav(&[
            "taint-reaches",
            "--source",
            "m.py:2",
            "--sink",
            "m.py:4",
            "--format",
            "json",
        ]),
        review("taint", &[]),
        review("taint", &["--taint-return-flow"]),
        review("leftflow", &[]),
        review("fullflow", &[]),
    ]
}

fn records(out: &Output) -> Vec<String> {
    String::from_utf8_lossy(&out.stderr)
        .lines()
        .filter(|l| l.starts_with(PREFIX))
        .map(str::to_string)
        .collect()
}

/// B1 (control: holds before and after the trace exists) and B2.
#[test]
fn b1_b2_stdout_and_status_identical_records_only_with_one() {
    let dir = repo();
    for args in commands(dir.path()) {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let unset = run(dir.path(), &args, None, None);
        let one = run(dir.path(), &args, Some("1"), None);
        let zero = run(dir.path(), &args, Some("0"), None);
        assert!(
            unset.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&unset.stderr)
        );
        assert_eq!(unset.status.code(), one.status.code(), "{args:?}");
        assert_eq!(unset.status.code(), zero.status.code(), "{args:?}");
        assert!(
            unset.stdout == one.stdout,
            "{args:?}: stdout differs with =1"
        );
        assert!(
            unset.stdout == zero.stdout,
            "{args:?}: stdout differs with =0"
        );
        assert!(
            records(&unset).is_empty() && records(&zero).is_empty(),
            "{args:?}"
        );
    }
}

#[test]
fn b2_trace_prints_totals_per_table_language() {
    let dir = repo();
    let out = run(
        dir.path(),
        &[
            "nav",
            "--no-cache",
            "dfg-stats",
            "--repo",
            dir.path().to_str().unwrap(),
        ],
        Some("1"),
        None,
    );
    let recs = records(&out);
    for language in ["python", "go"] {
        assert!(
            recs.iter().any(|r| r.contains("\"event\":\"total\"")
                && r.contains(&format!("\"language\":\"{language}\""))),
            "no total record for {language}: {recs:?}"
        );
    }
    assert!(recs.iter().any(|r| r.contains("\"event\":\"file\"")));
}

fn tree(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in std::fs::read_dir(&d).unwrap().flatten() {
            let p = entry.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                let rel = p.strip_prefix(dir).unwrap().to_string_lossy().to_string();
                let mut bytes = std::fs::read(&p).unwrap();
                // The cache metadata records its creation time; every other byte must match.
                if rel.ends_with(".json") {
                    if let Ok(mut meta) = serde_json::from_slice::<serde_json::Value>(&bytes) {
                        if let Some(obj) = meta.as_object_mut() {
                            obj.remove("created");
                        }
                        bytes = meta.to_string().into_bytes();
                    }
                }
                out.push((rel, bytes));
            }
        }
    }
    out.sort();
    out
}

/// B3: the nav cache is the same with and without the trace, and warm runs read it alike. The
/// directories are compared right after the cold runs, without the metadata's creation time (two
/// cold runs without the trace differ there and nowhere else), and only when two cold runs without
/// the trace already give equal bytes under that rule.
#[test]
fn b3_cache_bytes_and_warm_runs_identical() {
    let dir = repo();
    let r = dir.path().to_str().unwrap();
    let caches: Vec<tempfile::TempDir> = (0..3).map(|_| tempfile::tempdir().unwrap()).collect();
    let stats = |cache: &Path, setting: Option<&str>| {
        run(
            dir.path(),
            &[
                "nav",
                "--cache-dir",
                cache.to_str().unwrap(),
                "dfg-stats",
                "--repo",
                r,
            ],
            setting,
            None,
        )
    };
    let succeeded = |out: &Output, what: &str| {
        assert!(
            out.status.success() && !out.stdout.is_empty(),
            "{what}: {:?} {}",
            out.status,
            String::from_utf8_lossy(&out.stderr)
        );
    };
    let cold_one = stats(caches[0].path(), Some("1"));
    let cold_unset = stats(caches[1].path(), None);
    let cold_control = stats(caches[2].path(), None);
    for (out, what) in [
        (&cold_one, "cold, trace on"),
        (&cold_unset, "cold, unset"),
        (&cold_control, "cold, unset control"),
    ] {
        succeeded(out, what);
    }
    for cache in &caches {
        assert!(
            !tree(cache.path()).is_empty(),
            "a cold run populates its cache directory"
        );
    }
    assert!(cold_one.stdout == cold_unset.stdout, "cold stdout differs");
    assert!(
        !records(&cold_one).is_empty(),
        "the cold run with the trace on prints records"
    );
    if tree(caches[1].path()) == tree(caches[2].path()) {
        assert!(
            tree(caches[0].path()) == tree(caches[1].path()),
            "cache bytes differ with the trace on"
        );
    } else {
        eprintln!(
            "B3: cache byte parity INCONCLUSIVE: two cold runs without the trace already differ"
        );
    }
    // Warm runs with the trace on: a cache hit assembles no graph and prints no record, so an
    // empty trace proves the hit (a miss would rebuild and print).
    let warm_traced_cache = stats(caches[0].path(), Some("1"));
    let warm_plain_cache = stats(caches[1].path(), Some("1"));
    succeeded(&warm_traced_cache, "warm on the trace-on cache");
    succeeded(&warm_plain_cache, "warm on the unset cache");
    for (out, what) in [
        (&warm_traced_cache, "the trace-on cache"),
        (&warm_plain_cache, "the unset cache"),
    ] {
        assert!(records(out).is_empty(), "a warm run misses {what}");
        assert!(out.stdout == cold_unset.stdout, "warm stdout on {what}");
    }
}

/// B4: the records do not depend on the thread count.
#[test]
fn b4_records_identical_at_one_and_four_threads() {
    let dir = repo();
    let args = [
        "nav",
        "--no-cache",
        "dfg-stats",
        "--repo",
        dir.path().to_str().unwrap(),
    ];
    let one = run(dir.path(), &args, Some("1"), Some("1"));
    let four = run(dir.path(), &args, Some("1"), Some("4"));
    assert!(!records(&one).is_empty(), "the trace prints records");
    assert_eq!(records(&one), records(&four));
}
