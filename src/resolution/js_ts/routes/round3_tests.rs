//! Rows of the round-3 review of slice 0: the certificates slice 1a builds on. The npm rows
//! follow Arborist (npm 12.0.2: `Node.assertRootOverrides` answers `EOVERRIDE`), the config
//! rows TypeScript 5.9.3. A row marked "control" held before the fold.
use super::round1_tests::{at, check, web, File, APP, M, TS};

const PACKAGES: &str = "packages:\n  - 'packages/*'\n  - 'apps/*'\n";

/// The route of the workspace member `ui` under a `pnpm-workspace.yaml` of this text.
fn ui(text: &str) -> String {
    let text: &'static str = Box::leak(text.to_owned().into_boxed_str());
    web(
        r#"{"name":"root"}"#,
        "workspace:*",
        &[("pnpm-workspace.yaml", text)],
    )
}

/// Every shape a YAML parser reads as an `overrides` map that names `ui`, and prism does not
/// read, refuses.
#[test]
fn an_overrides_key_outside_the_checked_subset_refuses() {
    let entry = "ui: 'npm:other@1'";
    let mut misses = Vec::new();
    for (what, text) in [
        (
            "an indented flow map",
            format!("{PACKAGES}overrides:\n  {{{entry}}}\n"),
        ),
        (
            "a flow map over two lines",
            format!("{PACKAGES}overrides: {{\n  {entry}\n  }}\n"),
        ),
        (
            "an explicit key",
            format!("{PACKAGES}? overrides\n: {entry}\n"),
        ),
        (
            "an escaped key",
            format!("{PACKAGES}\"over\\u0072ides\":\n  {entry}\n"),
        ),
        (
            "a tagged key",
            format!("{PACKAGES}!!str overrides:\n  {entry}\n"),
        ),
        (
            "an anchored key",
            format!("{PACKAGES}&a overrides:\n  {entry}\n"),
        ),
        (
            "an anchored map",
            format!("{PACKAGES}overrides: &a\n  {entry}\n"),
        ),
        (
            "a merged map",
            format!("{PACKAGES}x: &a\n  overrides:\n    {entry}\n<<: *a\n"),
        ),
        (
            "an escaped entry key",
            format!("{PACKAGES}overrides:\n  \"\\u0075i\": npm:other@1\n"),
        ),
        (
            "an anchored entry key",
            format!("{PACKAGES}overrides:\n  &a {entry}\n"),
        ),
        (
            "an explicit entry key",
            format!("{PACKAGES}overrides:\n  ? ui\n  : npm:other@1\n"),
        ),
        (
            "a merged entry",
            format!("{PACKAGES}x: &a\n  {entry}\noverrides:\n  <<: *a\n"),
        ),
        (
            "a second document",
            format!("{PACKAGES}---\noverrides:\n  {entry}\n"),
        ),
        (
            "a flow map in a flow map",
            format!("{PACKAGES}overrides: {{a: {{{entry}}}}}\n"),
        ),
        (
            "an escaped flow key",
            format!("{PACKAGES}overrides: {{\"\\u0075i\": 'npm:other@1'}}\n"),
        ),
        (
            "a carriage return as line break",
            format!("{PACKAGES}catalogMode: strict\roverrides:\r  {entry}\r"),
        ),
        (
            "a flow key without a value",
            format!("{PACKAGES}overrides: {{ other, {entry} }}\n"),
        ),
        (
            "a list in a flow map",
            format!("{PACKAGES}overrides: {{ other: ['a'], {entry} }}\n"),
        ),
        (
            "a flow map without a comma",
            format!("{PACKAGES}overrides: {{ other: 'a' {entry} }}\n"),
        ),
        (
            "a deeper entry",
            format!("{PACKAGES}overrides:\n  other: 'a'\n    {entry}\n"),
        ),
        (
            "a list below the key",
            format!("{PACKAGES}overrides:\n- {entry}\n"),
        ),
        (
            "another key with a blank",
            format!("{PACKAGES}some key: 1\noverrides:\n  {entry}\n"),
        ),
        (
            "the key twice",
            format!("{PACKAGES}overrides:\n  other: 'a'\noverrides:\n  {entry}\n"),
        ),
        (
            "an entry over two lines",
            format!("{PACKAGES}overrides:\n  other:\n    a\n  {entry}\n"),
        ),
        (
            "a flow key without a value, no space behind it",
            format!("{PACKAGES}overrides: {{other,{entry}}}\n"),
        ),
        (
            "a `#` in a plain flow value",
            format!("{PACKAGES}overrides: {{ other: o/r#v1, {entry} }}\n"),
        ),
        (
            "a quoted key with a space above it",
            format!("{PACKAGES}\"some key\": 1\noverrides:\n  {entry}\n"),
        ),
    ] {
        let got = ui(&text);
        if got != "unknown:override_unread" {
            misses.push(format!("{what}: got {got}\n{text}"));
        }
    }
    // The `packages` list of these two is not read either, so certificate N shows the reader.
    for (what, text) in [
        (
            "the document indented",
            "  overrides:\n    widget: 'link:./w'\n",
        ),
        ("a flow document", "--- {overrides: {widget: 'link:./w'}}\n"),
        (
            "a flow document on its own",
            "{overrides: {widget: 'link:./w'}}\n",
        ),
    ] {
        let got = at(&[APP, M, ("pnpm-workspace.yaml", text)], M.0, "widget");
        if got != "unknown:override_unread" {
            misses.push(format!("{what}: got {got}"));
        }
    }
    assert!(misses.is_empty(), "\n{}", misses.join("\n"));
}

#[test]
fn a_plain_block_or_flow_overrides_map_is_read() {
    let elsewhere = "unknown:pkg_declared_elsewhere";
    let package = "package:packages/ui";
    let mut misses = Vec::new();
    for (what, tail, want) in [
        ("flow map", "overrides: { ui: 'npm:other@1' }\n", elsewhere),
        (
            "flow map after a tab",
            "overrides:\t{ui: 'npm:other@1'} # c\n",
            elsewhere,
        ),
        (
            "quoted keys",
            "\"overrides\": { \"a\": 1, 'ui': \"npm:other@1\" }\n",
            elsewhere,
        ),
        (
            "flow map of another name",
            "overrides: { a: 1.0.0 }\n",
            package,
        ),
        ("an empty flow map", "overrides: {}\n", package),
        ("no value", "overrides:\ncatalog:\n  ui: 1.0.0\n", package),
        (
            "control: block map",
            "overrides:\n  a: 1\n  ui: npm:other@1\n",
            elsewhere,
        ),
        (
            "control: another key's text",
            "catalog:\n  overrides:\n    ui: 1.0.0\n",
            package,
        ),
        (
            "control: list items at the margin",
            "onlyBuiltDependencies:\n- a\n- b\n",
            package,
        ),
    ] {
        let got = ui(&format!("{PACKAGES}{tail}"));
        if got != want {
            misses.push(format!("{what}: got {got}, want {want}"));
        }
    }
    let start = ui(&format!("---\n# c\n{PACKAGES}overrides:\n  a: 1\n"));
    if start != package {
        misses.push(format!("a document start: got {start}"));
    }
    let flow: File<'_> = ("pnpm-workspace.yaml", "overrides: { widget: 'link:./w' }\n");
    let got = at(&[APP, M, flow], M.0, "widget");
    if got != "unknown:dependency_not_registry" {
        misses.push(format!("certificate N reads the flow map: got {got}"));
    }
    assert!(misses.is_empty(), "\n{}", misses.join("\n"));
}

/// npm refuses to install a tree whose top-level override changes a direct dependency of the
/// root, so such a manifest certifies nothing.
#[test]
fn an_npm_override_that_conflicts_with_a_root_dependency_refuses() {
    const LOCK: File<'static> = ("package-lock.json", "{}");
    let (external, unread) = ("external:dependency", "unknown:override_unread");
    let mut misses = Vec::new();
    for (what, fields, want) in [
        (
            "a reference to another range",
            r#""devDependencies":{"fork":"1.2.0"},"overrides":{"widget":"$fork"}"#,
            unread,
        ),
        (
            "an optional dependency's range",
            r#""optionalDependencies":{"fork":"1.2.0"},"overrides":{"widget":"$fork"}"#,
            unread,
        ),
        (
            "a peer dependency's range",
            r#""peerDependencies":{"@s/fork":"1"},"overrides":{"widget":{".":"$@s/fork"}}"#,
            unread,
        ),
        ("a range", r#""overrides":{"widget":"1.2.0"}"#, unread),
        (
            "a range under a dot",
            r#""overrides":{"widget":{".":"1.2.0"}}"#,
            unread,
        ),
        (
            "a versioned key",
            r#""overrides":{"widget@^1.0.0":"1.2.0"}"#,
            unread,
        ),
        (
            "control: the declared range",
            r#""overrides":{"widget":"^1.0.0"}"#,
            external,
        ),
        (
            "control: a nested override",
            r#""overrides":{"other":{"widget":"1.2.0"}}"#,
            external,
        ),
        (
            "control: a star changes nothing",
            r#""overrides":{"widget":"*"}"#,
            external,
        ),
    ] {
        let pkg = format!(r#"{{"name":"app","dependencies":{{"widget":"^1.0.0"}},{fields}}}"#);
        let got = at(&[("package.json", &pkg), LOCK, M], M.0, "widget");
        if got != want {
            misses.push(format!("{what}: got {got}, want {want}"));
        }
    }
    // The root does not declare the overridden package: only a member's edge changes.
    let root = r#"{"workspaces":["packages/*"],"devDependencies":{"fork":"1.2.0"},"overrides":{"widget":"$fork"}}"#;
    let member = r#"{"name":"a","dependencies":{"widget":"^1.0.0"}}"#;
    let importer = "packages/a/src/main.ts";
    let files = [
        ("package.json", root),
        LOCK,
        ("packages/a/package.json", member),
        (importer, "import 'widget';"),
    ];
    let got = at(&files, importer, "widget");
    if got != external {
        misses.push(format!("control: a member's dependency: got {got}"));
    }
    assert!(misses.is_empty(), "\n{}", misses.join("\n"));
}

#[test]
fn root_dirs_behind_a_mark_an_unread_config_or_a_later_parent() {
    let two = r#"{"compilerOptions":{"rootDirs":["src","generated"]}}"#;
    let marked = "\u{feff}{\"compilerOptions\":{\"rootDirs\":[\"src\",\"generated\"]}}";
    let suffix = r#"{"compilerOptions":{"moduleSuffixes":[".ios",""]}}"#;
    let with = |extra: &[File<'static>]| {
        let mut files = vec![M, ("src/x.js", TS)];
        files.extend_from_slice(extra);
        files
    };
    let (refused, file) = ("unknown:root_dirs", "file:src/x.js");
    let spec = "./x.js";
    let both = r#"{"extends":["./base.json","./reset.json"]}"#;
    check(&[
        (
            "a byte-order mark",
            with(&[("tsconfig.json", marked)]),
            M.0,
            spec,
            refused,
        ),
        (
            "a mark on the parent",
            with(&[
                ("tsconfig.json", r#"{"extends":"./base.json"}"#),
                ("base.json", marked),
            ]),
            M.0,
            spec,
            refused,
        ),
        (
            "a config that cannot be read",
            with(&[("tsconfig.json", "{ not json")]),
            M.0,
            spec,
            "unknown:alias_may_claim",
        ),
        (
            "a missing parent",
            with(&[("tsconfig.json", r#"{"extends":"./gone.json"}"#)]),
            M.0,
            spec,
            "unknown:alias_may_claim",
        ),
        (
            "a later parent resets the list",
            with(&[
                ("tsconfig.json", both),
                ("base.json", two),
                ("reset.json", r#"{"compilerOptions":{"rootDirs":[]}}"#),
            ]),
            M.0,
            spec,
            file,
        ),
        (
            "a later parent resets the suffixes",
            with(&[
                ("tsconfig.json", both),
                ("base.json", suffix),
                (
                    "reset.json",
                    r#"{"compilerOptions":{"moduleSuffixes":[""]}}"#,
                ),
            ]),
            M.0,
            spec,
            file,
        ),
        (
            "control: a later parent without the option",
            with(&[
                ("tsconfig.json", both),
                ("base.json", two),
                ("reset.json", r#"{"compilerOptions":{"strict":true}}"#),
            ]),
            M.0,
            spec,
            refused,
        ),
        (
            "control: a second config with two roots",
            with(&[
                ("tsconfig.json", r#"{"compilerOptions":{"rootDirs":[]}}"#),
                ("tsconfig.build.json", two),
            ]),
            M.0,
            spec,
            refused,
        ),
    ]);
}
