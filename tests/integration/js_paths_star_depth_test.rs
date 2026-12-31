//! An `export *` beside the exporter must be read in full before an alias import is proved:
//! another module could export the same name. `MAX_REEXPORT_DEPTH` says how far it is read.
use super::js_paths_common::{assert_hit, graph, outcome, write};
use prism::call_graph::CallGraph;

/// `@/lib` is a barrel of `real.ts` and of a chain of `files` star files that ends in `last`.
fn barrel(files: usize, last: &str, specifier: &str) -> CallGraph {
    barrel_with_index(
        files,
        last,
        specifier,
        "export * from './real';\nexport * from './s1';\n",
    )
}

fn barrel_with_index(files: usize, last: &str, specifier: &str, index: &str) -> CallGraph {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let config = r#"{"compilerOptions":{"baseUrl":".","paths":{"@/*":["src/*"]}}}"#;
    write(root, "tsconfig.json", config);
    write(
        root,
        "src/lib/real.ts",
        "export function real() { return 1; }\n",
    );
    write(root, "src/lib/index.ts", index);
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

#[test]
fn explicit_export_claims_shadow_only_their_name() {
    for specifier in ["./lib", "@/lib"] {
        let star = "export * from './real';";
        let index = "export * from './s1';";
        let control = format!("{star}\nexport const {{ other }} = {{ other: 1 }};");
        let graph = barrel_with_index(2, &control, specifier, index);
        assert_hit(&graph, "src/use.ts", "real", "src/lib/real.ts");
        let merged = "export function real() {}\nexport namespace real {}";
        let graph = barrel_with_index(2, merged, specifier, index);
        refused(&graph, "merged declaration without a proven callable");

        for claim in [
            "export const { value: real = 0 } = {};",
            "export * as real from './real';",
            "export enum real { Value }",
            "export const enum real { Value }",
            "export namespace real.inner {}",
            "namespace N { export const x = 0; }\nexport import real = N.x;",
            "export declare function real(): void;",
            "export declare class real {}",
            "export abstract class real {}",
            "declare function dec(x: unknown): void;\n@dec export class real {}",
            "export const real = 0;",
            "export type { real } from './real';",
            "export { type real } from './real';",
        ] {
            refused(
                &barrel_with_index(2, &format!("{star}\n{claim}"), specifier, index),
                claim,
            );
            refused(&barrel(2, claim, specifier), claim);
        }
    }

    let direct = barrel(
        2,
        "export * from './real';\nexport const { real } = {};",
        "./lib/s2",
    );
    refused(&direct, "a claim in the imported file");
}

#[test]
fn type_only_star_supplies_no_value_and_does_not_compete() {
    let type_star = "export type /* erased */ * from './real';";
    for specifier in ["./lib", "@/lib"] {
        let index = "export * from './s1';";
        let graph = barrel_with_index(2, "export * from './real';", specifier, index);
        assert_hit(&graph, "src/use.ts", "real", "src/lib/real.ts");
        for erased in [
            type_star,
            "export type * as real from './real';",
            "export type * from './missing';",
        ] {
            assert_hit(
                &barrel(2, erased, specifier),
                "src/use.ts",
                "real",
                "src/lib/real.ts",
            );
            refused(&barrel_with_index(2, erased, specifier, index), erased);
        }
    }
    refused(
        &barrel(2, "export type * from './real';\n@", "@/lib"),
        "unrelated parse error",
    );
}

#[test]
fn an_unforwardable_branch_agrees_only_with_the_same_proven_binding() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "app.ts",
        "import { real, control } from './bar';\nfunction run() { control(); real(); }",
    );
    write(
        root,
        "a.ts",
        "import { real } from './b';\nexport { real };",
    );
    write(root, "b.ts", "export { real } from './impl';");
    write(root, "impl.ts", "export const real = () => 1;");
    write(root, "other.ts", "export const real = () => 2;");
    let barrel = "export { real as control } from './impl';\nexport * from './a';\n";
    for (star, target) in [
        ("", None),
        ("export * from './other';", None),
        ("export * from './impl';", Some("impl.ts")),
    ] {
        write(root, "bar.ts", &format!("{barrel}{star}"));
        let graph = graph(root);
        assert_hit(&graph, "app.ts", "control", "impl.ts");
        if let Some(target) = target {
            assert_hit(&graph, "app.ts", "real", target);
        } else {
            assert_eq!(
                outcome(&graph, "app.ts", "real")["resolved_targets"],
                serde_json::json!([]),
                "{star}"
            );
        }
    }
}
