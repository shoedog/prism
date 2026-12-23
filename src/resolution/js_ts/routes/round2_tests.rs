//! Rows of the round-2 review of slice 0. The answer of each Rule F row was read from Node 24
//! and TypeScript 5.9.3 on the same tree. A row marked "control" held before the fold.
use super::round1_tests::{at, check, web, File, APP, M, NM, PNP, PNPM, TS, WS, YARN2};

/// `File` names the file that runs. In each tree Node loads the named file and TypeScript, in
/// some mode, reads the declaration that describes it. All of them held before the fold.
#[test]
fn a_declaration_file_describes_the_file_that_runs_and_never_competes() {
    let d = "export declare const f: number;";
    check(&[
        (
            "control: emitted name",
            vec![M, ("src/x.js", TS), ("src/x.d.ts", d)],
            M.0,
            "./x.js",
            "file:src/x.js",
        ),
        (
            "control: extensionless",
            vec![M, ("src/x.js", TS), ("src/x.d.ts", d)],
            M.0,
            "./x",
            "file:src/x.js",
        ),
        (
            "control: extensionless, the directory runs",
            vec![M, ("src/x/index.js", TS), ("src/x.d.ts", d)],
            M.0,
            "./x",
            "file:src/x/index.js",
        ),
        (
            "control: declaration in the directory",
            vec![M, ("src/x.js", TS), ("src/x/index.d.ts", d)],
            M.0,
            "./x",
            "file:src/x.js",
        ),
        (
            "control: jsx",
            vec![M, ("src/x.jsx", TS), ("src/x.d.ts", d)],
            M.0,
            "./x.jsx",
            "file:src/x.jsx",
        ),
        (
            "control: only a declaration",
            vec![M, ("src/x.d.ts", d)],
            M.0,
            "./x",
            "unknown:declaration_only",
        ),
        (
            "control: only a declaration, emitted name",
            vec![M, ("src/x.d.ts", d)],
            M.0,
            "./x.js",
            "unknown:declaration_only",
        ),
        (
            "control: only a declaration in the directory",
            vec![M, ("src/x/index.d.ts", d)],
            M.0,
            "./x",
            "unknown:declaration_only",
        ),
    ]);
}

/// Node adds `.js`, `.json` and `.node`; TypeScript `.ts`, `.tsx`, `.js` and `.jsx`; some
/// bundlers also `.mjs`, `.mts` and `.jsx`. No profile adds `.cjs` or `.cts`.
#[test]
fn an_extension_few_profiles_add_does_not_beat_the_directory() {
    let index = ("src/x/index.js", TS);
    let mixed = "unknown:route_ambiguous";
    check(&[
        (
            "cjs beside index",
            vec![M, ("src/x.cjs", TS), index],
            M.0,
            "./x",
            "file:src/x/index.js",
        ),
        (
            "cjs alone",
            vec![M, ("src/x.cjs", TS)],
            M.0,
            "./x",
            "unknown:no_file",
        ),
        (
            "cjs beside js",
            vec![M, ("src/x.cjs", TS), ("src/x.js", TS)],
            M.0,
            "./x",
            "file:src/x.js",
        ),
        (
            "index.cjs alone",
            vec![M, ("src/x/index.cjs", TS)],
            M.0,
            "./x",
            "unknown:no_file",
        ),
        (
            "mjs beside index",
            vec![M, ("src/x.mjs", TS), index],
            M.0,
            "./x",
            mixed,
        ),
        (
            "jsx beside index",
            vec![M, ("src/x.jsx", TS), index],
            M.0,
            "./x",
            mixed,
        ),
        (
            "mjs beside index.json",
            vec![M, ("src/x.mjs", TS), ("src/x/index.json", "{}")],
            M.0,
            "./x",
            mixed,
        ),
        (
            "control: spelled cjs",
            vec![M, ("src/x.cjs", TS), index],
            M.0,
            "./x.cjs",
            "file:src/x.cjs",
        ),
        (
            "control: spelled jsx",
            vec![M, ("src/x.jsx", TS), index],
            M.0,
            "./x.jsx",
            "file:src/x.jsx",
        ),
        (
            "control: jsx without a directory",
            vec![M, ("src/x.jsx", TS)],
            M.0,
            "./x",
            "file:src/x.jsx",
        ),
        (
            "control: js beside index",
            vec![M, ("src/x.js", TS), index],
            M.0,
            "./x",
            "file:src/x.js",
        ),
    ]);
}

#[test]
fn root_dirs_refuse_a_relative_file() {
    let config = |dirs: &'static str| ("tsconfig.json", dirs);
    let files = |c| vec![M, ("src/x.js", TS), c];
    let two = r#"{"compilerOptions":{"rootDirs":["src","generated"]}}"#;
    let one = r#"{"compilerOptions":{"rootDirs":["src"]}}"#;
    let child = r#"{"extends":"./base.json"}"#;
    let mut inherited = files(config(child));
    inherited.push(("base.json", two));
    let mut reset = files(config(
        r#"{"extends":"./base.json","compilerOptions":{"rootDirs":[]}}"#,
    ));
    reset.push(("base.json", two));
    let refused = "unknown:root_dirs";
    let file = "file:src/x.js";
    check(&[
        ("two roots", files(config(two)), M.0, "./x.js", refused),
        ("inherited", inherited, M.0, "./x.js", refused),
        ("control: one root", files(config(one)), M.0, "./x.js", file),
        ("control: reset", reset, M.0, "./x.js", file),
    ]);
}

#[test]
fn a_workspace_path_links_only_under_pnpm() {
    let decl = "workspace:../../packages/ui";
    let unproven = "unknown:link_unproven";
    assert_eq!(web(WS, decl, &[YARN2, NM]), unproven, "yarn node-modules");
    assert_eq!(web(WS, decl, &[YARN2, PNP]), unproven, "yarn pnp");
    assert_eq!(web(WS, decl, &[]), unproven, "unknown manager");
    let ws = r#"{"name":"root"}"#;
    assert_eq!(web(ws, decl, &[PNPM]), "package:packages/ui", "control");
    let star = "workspace:*";
    let package = "package:packages/ui";
    assert_eq!(web(WS, star, &[YARN2, NM]), package, "control: yarn star");
    assert_eq!(web(WS, star, &[]), package, "control: unknown star");
}

/// An override map prism does not read refuses both certificates.
#[test]
fn an_unread_override_refuses() {
    let unread = "unknown:override_unread";
    let ws = r#"{"name":"root"}"#;
    let map = |text: &'static str| -> File<'static> { ("pnpm-workspace.yaml", text) };
    let star = "workspace:*";
    for text in [
        "packages:\n  - 'packages/*'\n  - 'apps/*'\noverrides: { ui: 'npm:other@1' }\n",
        "packages:\n  - 'packages/*'\n  - 'apps/*'\n\"overrides\": { ui: 'npm:other@1' }\n",
        "packages:\n  - 'packages/*'\n  - 'apps/*'\noverrides: *shared\n",
        "packages:\n  - 'packages/*'\n  - 'apps/*'\noverrides:\n  ui:\n    'npm:other@1'\n",
    ] {
        assert_eq!(web(ws, star, &[map(text)]), unread, "{text}");
    }
    let quoted =
        "packages:\n  - 'packages/*'\n  - 'apps/*'\n\"overrides\":\n  \"ui\": npm:o@1 # a: b\n";
    let elsewhere = "unknown:pkg_declared_elsewhere";
    assert_eq!(web(ws, star, &[map(quoted)]), elsewhere, "block map");
    let other =
        "packages:\n  - 'packages/*'\n  - 'apps/*'\noverrides: # why\n  # c\n\n  'a>b@^1': '1.0.0' # x\ncatalog:\n  ui:\n    a\n";
    let package = "package:packages/ui";
    assert_eq!(web(ws, star, &[map(other)]), package, "control: other key");

    let app = |root| [("package.json", root), M];
    for (what, root, want) in [
        (
            "npm reference",
            r#"{"dependencies":{"widget":"^1.0.0"},"overrides":{"widget":"$local"}}"#,
            unread,
        ),
        (
            "control: another package's reference",
            r#"{"dependencies":{"widget":"^1.0.0"},"overrides":{"other":"$local"}}"#,
            "external:dependency",
        ),
        (
            "control: a registry override",
            r#"{"dependencies":{"widget":"^1.0.0"},"overrides":{"widget":"1.2.0"}}"#,
            "external:dependency",
        ),
    ] {
        assert_eq!(at(&app(root), M.0, "widget"), want, "{what}");
    }
    let flow = map("overrides: { widget: 'link:./w' }\n");
    assert_eq!(at(&[APP, M, flow], M.0, "widget"), unread, "pnpm flow map");
}

/// npm's `$name` override names a dependency of the install root, and counts as its spec.
/// Fields and the root rule: `@npmcli/arborist` `lib/edge.js`.
#[test]
fn an_npm_override_reference_is_read_at_the_install_root() {
    const LOCK: File<'static> = ("package-lock.json", "{}");
    let (external, unread) = ("external:dependency", "unknown:override_unread");
    let local = "unknown:dependency_not_registry";
    let root =
        |fields: &str| format!(r#"{{"name":"app","dependencies":{{"widget":"^1.0.0"}},{fields}}}"#);
    let same = r#""overrides":{"widget":"$widget"}"#;
    let mut misses = Vec::new();
    let mut row = |what: &str, files: &[File<'_>], importer: &str, want: &str| {
        let got = at(files, importer, "widget");
        if got != want {
            misses.push(format!("{what}: got {got}, want {want}"));
        }
    };
    for (what, fields, want) in [
        ("the dependency itself", same, external),
        (
            "nested in another package's overrides",
            r#""overrides":{"other":{"widget":"$widget"}}"#,
            external,
        ),
        (
            "devDependencies",
            r#""devDependencies":{"fork":"1.2.0"},"overrides":{"widget":"$fork"}"#,
            external,
        ),
        (
            "optionalDependencies",
            r#""optionalDependencies":{"fork":"1.2.0"},"overrides":{"widget":"$fork"}"#,
            external,
        ),
        (
            "peerDependencies",
            r#""peerDependencies":{"@s/fork":"1"},"overrides":{"widget":{".":"$@s/fork"}}"#,
            external,
        ),
        (
            "two entries that agree",
            r#""devDependencies":{"widget":"^1.0.0"},"overrides":{"widget":"$widget"}"#,
            external,
        ),
        (
            "file:",
            r#""devDependencies":{"fork":"file:./w"},"overrides":{"widget":"$fork"}"#,
            local,
        ),
        (
            "link:",
            r#""devDependencies":{"fork":"link:./w"},"overrides":{"widget":"$fork"}"#,
            local,
        ),
        (
            "workspace:",
            r#""devDependencies":{"fork":"workspace:*"},"overrides":{"widget":"$fork"}"#,
            local,
        ),
        (
            "control: no entry",
            r#""overrides":{"widget":"$fork"}"#,
            unread,
        ),
        (
            "control: two entries that disagree",
            r#""devDependencies":{"widget":"^2.0.0"},"overrides":{"widget":"$widget"}"#,
            unread,
        ),
        (
            "control: a reference to a reference",
            r#""devDependencies":{"fork":"$widget"},"overrides":{"widget":"$fork"}"#,
            unread,
        ),
        (
            "control: an entry that is no string",
            r#""devDependencies":{"fork":{}},"overrides":{"widget":"$fork"}"#,
            unread,
        ),
        (
            "control: no package name",
            r#""devDependencies":{"fork":"1"},"overrides":{"widget":"$fork/x"}"#,
            unread,
        ),
        (
            "control: a field npm does not read",
            r#""resolutions":{"widget":"$widget"}"#,
            unread,
        ),
    ] {
        let pkg = root(fields);
        row(what, &[("package.json", &pkg), LOCK, M], M.0, want);
    }

    let pkg = root(same);
    row(
        "control: no lock file names the manager",
        &[("package.json", &pkg), M],
        M.0,
        unread,
    );
    let pnpm: File<'_> = ("pnpm-lock.yaml", "lockfileVersion: '9.0'\n");
    let files = [("package.json", pkg.as_str()), pnpm, M];
    row("control: pnpm installs", &files, M.0, unread);

    // A workspace in a subdirectory: its root is the install root, a member is not.
    let importer = "web/packages/a/src/main.ts";
    let ws = |overrides: &str| {
        format!(
            r#"{{"workspaces":["packages/*"],"dependencies":{{"widget":"^1.0.0"}}{overrides}}}"#
        )
    };
    let (at_root, plain) = (ws(&format!(",{same}")), ws(""));
    let lock: File<'_> = ("web/package-lock.json", "{}");
    let main: File<'_> = (importer, "import 'widget';");
    let member: File<'_> = ("web/packages/a/package.json", r#"{"name":"a"}"#);
    row(
        "the workspace root",
        &[("web/package.json", &at_root), lock, member, main],
        importer,
        external,
    );
    let files = [
        ("web/package.json", plain.as_str()),
        lock,
        ("web/packages/a/package.json", pkg.as_str()),
        ("web/packages/a/package-lock.json", "{}"),
        main,
    ];
    row(
        "control: a member is not the install root",
        &files,
        importer,
        unread,
    );
    assert!(misses.is_empty(), "\n{}", misses.join("\n"));
}
