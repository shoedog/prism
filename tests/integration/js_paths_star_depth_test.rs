//! An `export *` beside the exporter must be read in full before an alias import is proved:
//! another module could export the same name. `MAX_REEXPORT_DEPTH` says how far it is read.
use super::js_paths_common::{assert_hit, graph, outcome, write};
use prism::call_graph::CallGraph;

/// `@/lib` is a barrel of `real.ts` and of a chain of `files` star files that ends in `last`.
fn barrel(files: usize, last: &str, specifier: &str) -> CallGraph {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let config = r#"{"compilerOptions":{"baseUrl":".","paths":{"@/*":["src/*"]}}}"#;
    write(root, "tsconfig.json", config);
    write(
        root,
        "src/lib/real.ts",
        "export function real() { return 1; }\n",
    );
    let stars = "export * from './real';\nexport * from './s1';\n";
    write(root, "src/lib/index.ts", stars);
    for file in 1..files {
        let next = format!("export * from './s{}';\n", file + 1);
        write(root, &format!("src/lib/s{file}.ts"), &next);
    }
    write(root, &format!("src/lib/s{files}.ts"), last);
    let user = format!(
        "import {{ real }} from '{specifier}';\nexport function run() {{ return real(); }}\n"
    );
    write(root, "src/use.ts", &user);
    graph(root)
}

fn refused(graph: &CallGraph, case: &str) {
    let targets = outcome(graph, "src/use.ts", "real")["resolved_targets"].clone();
    assert_eq!(targets, serde_json::json!([]), "{case}");
}

const OTHER: &str = "export function other() { return 2; }\n";
const SECOND: &str = "export function real() { return 2; }\n";

#[test]
fn a_star_chain_without_the_name_does_not_hide_the_exporter() {
    for files in 1..=4 {
        let graph = barrel(files, OTHER, "@/lib");
        assert_hit(&graph, "src/use.ts", "real", "src/lib/real.ts");
    }
}

#[test]
fn a_second_exporter_refuses_the_name_at_every_depth() {
    for files in [1, 2, 3, 4, 5, 9] {
        refused(&barrel(files, SECOND, "@/lib"), &format!("{files} files"));
    }
}

#[test]
fn a_star_that_is_not_read_in_full_refuses_the_name() {
    refused(&barrel(5, OTHER, "@/lib"), "past the bound");
    for last in [
        "export * from 'some-package';\n",
        "export * from './gone';\n",
    ] {
        refused(&barrel(3, last, "@/lib"), last);
    }
}

#[test]
fn a_second_exporter_refuses_a_relative_import_up_to_the_bound() {
    for files in 1..=4 {
        refused(&barrel(files, SECOND, "./lib"), &format!("{files} files"));
    }
    // Known limit: a relative import takes the exporter it reads beside a star it does not.
    let graph = barrel(5, SECOND, "./lib");
    assert_hit(&graph, "src/use.ts", "real", "src/lib/real.ts");
}
