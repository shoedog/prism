//! #1256 slice 2a through the binary: the value a closure reads is found cold, from a full
//! cache hit and after an edit that replaces it inside the closure. The MCP test
//! `closure_reads_test` pins the same answer.

// Node: eval gets the input.
const CAPTURED: &str = "function page(input) {\n  const q = input;\n  const run = () => {\n    eval(q);\n  };\n  run();\n}\n";
// Node: eval gets "safe".
const REPLACED: &str = "function page(input) {\n  const q = input;\n  const run = () => {\n    const q = \"safe\";\n    eval(q);\n  };\n  run();\n}\n";

/// The evidence, and whether the CPG came from the cache.
fn nav(dir: &std::path::Path, cache: Option<&std::path::Path>, sink: &str) -> (Evidence, bool) {
    let mut command = crate::prism_bin().unwrap();
    command.arg("nav");
    match cache {
        Some(cache) => command.arg("--cache-dir").arg(cache),
        None => command.arg("--no-cache"),
    };
    let out = command
        .args(["taint-reaches", "--repo"])
        .arg(dir)
        .args(["--source", "a.js:2", "--sink", sink, "--format", "json"])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "stderr: {stderr}");
    let hit = cache.is_some() && !stderr.contains("nav cache:");
    (Evidence(serde_json::from_slice(&out.stdout).unwrap()), hit)
}

#[derive(Debug, PartialEq)]
struct Evidence(serde_json::Value);

impl Evidence {
    fn reachability(&self) -> &str {
        self.0["reasoning"]["reachability"].as_str().unwrap()
    }

    /// The witness edges as `(from line, to line, kind)`.
    fn witness(&self) -> Vec<(u64, u64, String)> {
        let Some(nodes) = self.0["graph"]["nodes"].as_array() else {
            return Vec::new();
        };
        let line = |at: &serde_json::Value| {
            nodes[at.as_u64().unwrap() as usize]["location"]["start_line"]
                .as_u64()
                .unwrap()
        };
        self.0["graph"]["edges"]
            .as_array()
            .unwrap()
            .iter()
            .map(|edge| {
                let kind = edge["kind"].as_str().unwrap().to_string();
                (line(&edge["from"]), line(&edge["to"]), kind)
            })
            .collect()
    }
}

#[test]
fn nav_taint_reaches_a_closure_read_cold_from_the_cache_and_after_an_edit() {
    let dir = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.js"), CAPTURED).unwrap();

    let (cold, hit) = nav(dir.path(), Some(cache.path()), "a.js:4");
    assert!(!hit);
    assert_eq!(cold.reachability(), "Reached");
    assert_eq!(
        cold.witness(),
        [
            (2, 2, "AssignmentPropagation".to_string()),
            (2, 4, "DataFlow".to_string()),
        ]
    );
    let (warm, hit) = nav(dir.path(), Some(cache.path()), "a.js:4");
    assert!(hit);
    assert_eq!(warm, cold);
    assert_eq!(nav(dir.path(), None, "a.js:4").0, cold);

    std::fs::write(dir.path().join("a.js"), REPLACED).unwrap();
    let (edited, hit) = nav(dir.path(), Some(cache.path()), "a.js:5");
    assert!(!hit);
    assert_eq!(edited.reachability(), "NotReached");
    assert_eq!(edited.witness(), []);
    let (warm, hit) = nav(dir.path(), Some(cache.path()), "a.js:5");
    assert!(hit);
    assert_eq!(warm, edited);
    assert_eq!(nav(dir.path(), None, "a.js:5").0, edited);
}
