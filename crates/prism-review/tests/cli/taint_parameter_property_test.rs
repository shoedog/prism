//! A TS/TSX constructor parameter property carries taint inside the constructor (#1254).

use serde_json::Value;
use std::collections::BTreeSet;
use std::fs;

#[test]
fn taint_from_a_property_reaches_the_sink() {
    let source = "import { exec } from 'child_process';\n\
class A {\n  constructor(private readonly cmd: string, plain: string) {\n    exec(cmd);\n    exec(plain);\n  }\n}\n";
    for file in ["a.ts", "a.tsx"] {
        let repo = tempfile::tempdir().unwrap();
        fs::write(repo.path().join(file), source).unwrap();
        let diff = repo.path().join("diff.json");
        fs::write(
            &diff,
            format!(
                r#"{{"files":[{{"file_path":"{file}","modify_type":"Added","diff_lines":[1,2,3,4,5,6,7]}}]}}"#
            ),
        )
        .unwrap();
        let output = crate::prism_std()
            .args(["--no-cache", "--repo"])
            .arg(repo.path())
            .arg("--diff")
            .arg(&diff)
            .args(["--algorithm", "taint", "--format", "json"])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let review: Value = serde_json::from_slice(&output.stdout).unwrap();
        let sinks: BTreeSet<u64> = review["findings"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|finding| finding["category"] == "taint_sink")
            .map(|finding| finding["line"].as_u64().unwrap())
            .collect();
        assert_eq!(sinks, BTreeSet::from([4, 5]), "{file}: {review}");
    }
}
