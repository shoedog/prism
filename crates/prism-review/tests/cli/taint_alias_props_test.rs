//! #1256 end to end: a review of a changed caller finds the HTML sink of a component it imports
//! through a tsconfig `paths` alias. A review parses the files of its diff, so the diff also lists
//! the component's file, with a change of its comment only.

use serde_json::Value;
use std::fs;

const CONFIG: &str = r#"{"compilerOptions":{"jsx":"react-jsx","module":"esnext","moduleResolution":"bundler","paths":{"@app/*":["./src/*"]}},"include":["src"]}"#;
const CARD: &str = "// card
export function Card({ html }: { html: string }) {
  return <div dangerouslySetInnerHTML={{ __html: html }} />;
}
";
const ONE: &str = "import { Card } from \"@app/Card\";
export function One() {
  const text = window.location.search;
  return <Card html={text} />;
}
";
const DIFF: &str = "--- a/src/Card.tsx
+++ b/src/Card.tsx
@@ -1,4 +1,4 @@
-// old
+// card
 export function Card({ html }: { html: string }) {
   return <div dangerouslySetInnerHTML={{ __html: html }} />;
 }
--- a/src/One.tsx
+++ b/src/One.tsx
@@ -1,5 +1,5 @@
 import { Card } from \"@app/Card\";
 export function One() {
-  const text = \"\";
+  const text = window.location.search;
   return <Card html={text} />;
 }
";

/// `(category, severity)` of the findings at the sink line (3) of `src/Card.tsx`.
fn at_sink(import: &str) -> Vec<(String, String)> {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("tsconfig.json"), CONFIG).unwrap();
    fs::write(dir.path().join("src/Card.tsx"), CARD).unwrap();
    fs::write(
        dir.path().join("src/One.tsx"),
        ONE.replace("@app/Card", import),
    )
    .unwrap();
    let diff = dir.path().join("change.diff");
    fs::write(&diff, DIFF.replace("@app/Card", import)).unwrap();
    let out = crate::prism_bin()
        .unwrap()
        .arg("--repo")
        .arg(dir.path())
        .arg("--diff")
        .arg(&diff)
        .args(["--algorithm", "taint", "--format", "json"])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stderr}");
    let doc: Value = serde_json::from_slice(&out.stdout).unwrap();
    doc["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["file"] == "src/Card.tsx" && f["line"] == 3)
        .map(|f| {
            let text = |key: &str| f[key].as_str().unwrap().to_string();
            (text("category"), text("severity"))
        })
        .collect()
}

#[test]
fn a_review_of_a_changed_caller_finds_the_sink_behind_an_alias() {
    let want = vec![("taint_sink".to_string(), "warning".to_string())];
    assert_eq!(at_sink("./Card"), want, "control: the relative import");
    assert_eq!(at_sink("@app/Card"), want);
}
