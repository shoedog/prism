//! js-modules slice 0 (#352): `js_module_routes` is the same from a cold build, a full cache
//! hit and a partial one after each input of the table changes.
use std::path::Path;

fn routes(repo: &Path, cache: Option<&Path>) -> serde_json::Value {
    let mut command = assert_cmd::Command::cargo_bin("prism").unwrap();
    command.arg("nav");
    match cache {
        Some(dir) => command.arg("--cache-dir").arg(dir),
        None => command.arg("--no-cache"),
    };
    let out = command
        .args(["call-stats", "--repo"])
        .arg(repo)
        .assert()
        .success();
    let v: serde_json::Value = serde_json::from_slice(&out.get_output().stdout).unwrap();
    v["js_module_routes"].clone()
}

#[test]
fn module_routes_are_the_same_warm_and_cold() {
    let (d, cache) = (
        tempfile::TempDir::new().unwrap(),
        tempfile::TempDir::new().unwrap(),
    );
    let write = |path: &str, text: &str| {
        let path = d.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write(
        "package.json",
        r#"{"name":"root","workspaces":["packages/*"],"dependencies":{"ui":"*","widget":"^1.0.0"}}"#,
    );
    write("package-lock.json", "{}");
    write(
        "packages/ui/package.json",
        r#"{"name":"ui","version":"1.0.0"}"#,
    );
    write("util.ts", "export function u() { return 1; }\n");
    write(
        "main.ts",
        "import { u } from './util';\nimport { v } from 'ui';\nimport { w } from 'widget';\nexport function run() { u(); v(); w(); }\n",
    );
    let first = routes(d.path(), Some(cache.path()));
    assert_eq!(first["class"]["file"], 1, "{first:#}");
    assert_eq!(first["class"]["in_repo_package"], 1, "{first:#}");
    assert_eq!(first["class"]["external"], 1, "{first:#}");
    assert_eq!(first, routes(d.path(), Some(cache.path())), "full hit");
    for (path, text) in [
        ("util.json", "{}"),
        (
            "vite.config.js",
            "export default { resolve: { alias: { widget: './w' } } };\n",
        ),
        ("pnpm-lock.yaml", "lockfileVersion: 9\n"),
        (
            "util.ts",
            "export function u() { return 2; }\nimport 'ui';\n",
        ),
        (
            "main.ts",
            "import { u } from './util';\nexport function run() { u(); }\n",
        ),
    ] {
        write(path, text);
        let warm = routes(d.path(), Some(cache.path()));
        assert_eq!(warm, routes(d.path(), None), "after {path}");
    }
}
