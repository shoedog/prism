//! js-modules slice 0 (#352): `js_module_routes` is the same from a cold build, a full cache
//! hit and a partial one after each input of the table changes.
use std::path::Path;

fn routes(repo: &Path, cache: Option<&Path>) -> serde_json::Value {
    run(repo, cache).0
}

/// The route counts, and whether the graph came from a full cache hit (a miss, a partial hit
/// and a refused hit each say so on stderr).
fn run(repo: &Path, cache: Option<&Path>) -> (serde_json::Value, bool) {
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
    let stderr = String::from_utf8_lossy(&out.get_output().stderr).into_owned();
    let hit = cache.is_some() && !stderr.contains("nav cache:");
    (v["js_module_routes"].clone(), hit)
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
    assert_eq!((first, true), run(d.path(), Some(cache.path())), "full hit");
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

/// Files whose names no source, manifest or configuration has, which a route still asks for.
/// Each appears and disappears under a cache written without and with it.
#[test]
fn a_file_a_route_asked_for_ends_a_full_hit() {
    let base: &[(&str, &str)] = &[
        (
            "package.json",
            r#"{"name":"root","dependencies":{"widget":"^1.0.0"}}"#,
        ),
        ("package-lock.json", "{}"),
        ("docs/readme.json", "{}"),
        ("src/data.v1.ts", "export const d = 1;\n"),
    ];
    let build = (
        "tsconfig-build.json",
        r#"{"compilerOptions":{"baseUrl":"./compat"}}"#,
    );
    let config = (
        "tsconfig.json",
        r#"{"compilerOptions":{"baseUrl":"./compat"}}"#,
    );
    let dist = (
        "tsconfig-build.json",
        r#"{"compilerOptions":{"baseUrl":"./dist"}}"#,
    );
    let none = ("docs/none.json", "{}");
    // (settings, specifier, the file, whether it changes the route)
    let rows = [
        (build, "widget/sub.json", "compat/widget/sub.json", true),
        (config, "widget", "compat/widget.json", true),
        (build, "widget/logo.svg", "compat/widget/logo.svg", true),
        (build, "widget/addon", "compat/widget/addon.node", true),
        (dist, "widget/sub", "dist/other.txt", true),
        (none, "./data.v1", "src/data.v1", true),
        (none, "./data.v1", "src/data.v1.json", true),
        (none, "./data.v1", "src/data.v1.mts", true),
        (config, "widget", "docs/unrelated.json", false),
        (none, "./data.v1", "src/unrelated.svg", false),
    ];
    let mut misses = Vec::new();
    for (settings, spec, file, moves) in rows {
        let d = tempfile::TempDir::new().unwrap();
        let write = |path: &str, text: &str| {
            let path = d.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        for (path, text) in base.iter().chain([&settings]) {
            write(path, text);
        }
        let main = format!("import {{ w }} from '{spec}';\nexport function run() {{ w(); }}\n");
        write("src/main.ts", &main);
        let caches = [(); 2].map(|()| tempfile::TempDir::new().unwrap());
        let absent = routes(d.path(), None);
        let mut row = |what: &str, ok: bool| {
            if !ok {
                misses.push(format!("{file} for `{spec}`: {what}"));
            }
        };
        let warm = |i: usize| run(d.path(), Some(caches[i].path()));
        warm(0);
        row(
            "control: a second run hits",
            warm(0) == (absent.clone(), true),
        );
        write(file, "{}");
        let present = routes(d.path(), None);
        row("the route moves", (absent != present) == moves);
        row("appearance", warm(0) == (present.clone(), !moves));
        row("after appearance", warm(0) == (present.clone(), true));
        warm(1);
        row("control: a second run hits", warm(1) == (present, true));
        let top = file.split('/').next().unwrap();
        let gone = if top == "dist" { top } else { file };
        let gone = d.path().join(gone);
        if gone.is_dir() {
            std::fs::remove_dir_all(gone).unwrap();
        } else {
            std::fs::remove_file(gone).unwrap();
        }
        row("removal", warm(1) == (absent.clone(), !moves));
        row("after removal", warm(1) == (absent, true));
    }
    assert!(misses.is_empty(), "\n{}", misses.join("\n"));
}
