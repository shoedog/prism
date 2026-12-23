//! The declaration a receiver name denotes at the call, over every form that declares a name
//! in Go and every block that ends its scope (#1088, slice 1d). `tests/fixtures/go_receiver_scope`
//! compiles, and its markers are go's own answers (go/types).

use super::route_tests::edges;
use super::tests::{load_graph, write_files};
use std::path::Path;

/// The marker's method by its receiver type.
fn target(name: &str) -> &'static str {
    match name {
        "A" => "kit.go:7 exact",
        "B" => "kit.go:11 exact",
        "K" => "kit.go:15 exact",
        "own" => "app/scope.go:11 exact",
        "I" => "an implementer",
        _ => panic!("unknown marker {name}"),
    }
}

/// The marked calls whose edges are not the wanted ones.
fn misses(root: &Path) -> (usize, Vec<String>) {
    let cg = load_graph(root);
    let text = std::fs::read_to_string(root.join("app/scope.go")).unwrap();
    let mut sites: Vec<_> = cg.calls.values().flatten().collect();
    sites.retain(|s| s.callee_name == "M" && s.caller.file == "app/scope.go");
    let (mut marked, mut out) = (0, Vec::new());
    for (line, source) in (1..).zip(text.lines()) {
        let Some((code, marker)) = source.rsplit_once(" // ") else {
            continue;
        };
        let Some((verb @ ("want" | "go"), name)) = marker.split_once(' ') else {
            continue;
        };
        marked += 1;
        let mut found: Vec<String> = Vec::new();
        for site in sites.iter().filter(|s| s.line == line) {
            found.extend(cg.resolve_call_site_full(site).resolved.iter().map(|r| {
                let grade = format!("{:?}", r.confidence).to_lowercase();
                format!("{}:{} {grade}", r.target.file, r.target.start_line)
            }));
        }
        let exact: Vec<&String> = found.iter().filter(|e| e.ends_with(" exact")).collect();
        let right = match verb {
            "want" => found == [target(name)],
            // The interface's own implementers are no wrong answer; one of them alone is.
            _ if name == "I" => exact.len() != 1,
            _ => exact.iter().all(|edge| *edge == target(name)),
        };
        if !right {
            out.push(format!("{line}: {} // {marker}: {found:?}", code.trim()));
        }
    }
    (marked, out)
}

#[test]
fn a_receiver_has_the_type_of_the_declaration_its_name_denotes_at_the_call() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/go_receiver_scope");
    let (marked, misses) = misses(&root);
    assert_eq!(marked, 85);
    assert!(misses.is_empty(), "{}", misses.join("\n"));
}

// ---- What a file that was not read in full proves. ----

const KIT: &str = "package kit

type A struct{}

func (a A) M() {}

type W struct{}

func (w W) M() {}

func Must() A { return A{} }
";

const BROKEN: &str = "\nfunc broken( {\n";

fn found(files: &[(&str, &str)], call: &str) -> Vec<String> {
    let temp = tempfile::tempdir().unwrap();
    write_files(temp.path(), files);
    edges(&load_graph(temp.path()), "app/app.go", call)
}

/// `kit` is a parameter, but no scope of a file with a syntax error is read: the qualifier is
/// not proved to be the import, and the call on the right side gives no type.
#[test]
fn a_file_with_a_syntax_error_proves_no_import() {
    for (module, path, dir) in PATHS {
        let app = format!(
            "package app

import \"{path}\"

type maker struct{{}}

func (m maker) Must() kit.W {{ return kit.W{{}} }}

func Shadowed(kit maker) {{
	c := kit.Must()
	c.M()
}}
{BROKEN}"
        );
        let go_mod = format!("module {module}\n\ngo 1.22\n");
        let kit = format!("{dir}kit.go");
        let files = [("go.mod", &*go_mod), (&*kit, KIT), ("app/app.go", &*app)];
        let edges = found(&files, "c.M");
        assert!(
            !edges.iter().any(|e| e.ends_with(" exact")),
            "{path}: {edges:?}"
        );
    }
}

/// Module line, import path and directory of `kit`: the last segment of the path is the package
/// name, or a version.
const PATHS: [(&str, &str, &str); 2] = [
    ("example.test/r", "example.test/r/kit", "kit/"),
    ("example.test/kit/v2", "example.test/kit/v2", ""),
];

/// A type name has no nearer `kit` (Go rejects it), so a syntax error elsewhere in the caller's
/// file or in a file of the imported package does not hide the package.
#[test]
fn a_syntax_error_elsewhere_does_not_hide_the_package_of_a_type() {
    let sibling = format!("package kit\n{BROKEN}");
    for (module, path, dir) in PATHS {
        let app = format!("package app\n\nimport \"{path}\"\n\nfunc P(a kit.A) {{ a.M() }}\n");
        let go_mod = format!("module {module}\n\ngo 1.22\n");
        let kit = format!("{dir}kit.go");
        let other = format!("{dir}other.go");
        let expected = [format!("{kit}:5 exact")];
        let broken_app = format!("{app}{BROKEN}");
        let caller = [
            ("go.mod", &*go_mod),
            (&*kit, KIT),
            ("app/app.go", &*broken_app),
        ];
        assert_eq!(found(&caller, "a.M"), expected, "caller of {path}");
        let member = [
            ("go.mod", &*go_mod),
            (&*kit, KIT),
            (&*other, &*sibling),
            ("app/app.go", &*app),
        ];
        assert_eq!(found(&member, "a.M"), expected, "member of {path}");
    }
}

/// `kit.Pipe` has no readable result. The spelling `kit` leads to another directory than the
/// import does, so it is no reason to look the local's name up.
#[test]
fn control_another_package_of_the_spelling_gives_the_local_no_type_by_its_name() {
    let app = "package app

import (
	\"example.test/r/box\"
	tool \"example.test/r/kit\"
)

var _ tool.Reader

func Unread() {
	reader, w := kit.Pipe()
	_ = w
	reader.Close()
}
";
    let edges = found(
        &[
            ("go.mod", "module example.test/r\n\ngo 1.22\n"),
            ("box/box.go", "package kit\n\ntype R struct{}\n\nfunc (r R) Close() {}\n\nfunc Pipe() (R, int) { return R{}, 0 }\n"),
            ("kit/kit.go", "package kit\n\ntype Reader struct{}\n\nfunc (r Reader) Close() {}\n\nfunc Pipe() (Reader, int) { return Reader{}, 0 }\n"),
            ("spelled/reader.go", "package spelled\n\ntype reader struct{}\n\nfunc (r reader) Close() {}\n"),
            ("app/app.go", app),
        ],
        "reader.Close",
    );
    assert!(!edges.iter().any(|e| e.ends_with(" exact")), "{edges:?}");
}

/// The call `b.next()` is read by no rule. For a local that is assigned again the lookup by the
/// method's name stays, as on main.
#[test]
fn control_an_assigned_local_without_a_type_keeps_the_lookup_by_name() {
    let app = "package app

type box struct{}

func (b box) next() box { return b }

func (b box) Only() {}

func P(b box) {
	c := b.next()
	c = c.next()
	c.Only()
}
";
    let go_mod = ("go.mod", "module example.test/r\n\ngo 1.22\n");
    let edges = found(&[go_mod, ("app/app.go", app)], "c.Only");
    assert_eq!(edges, ["app/app.go:7 nameonly"]);
}

/// `replace` leads the path to a directory whose own module line is another: the module graph
/// knows it, the import index does not.
#[test]
fn a_replaced_module_is_the_directory_go_reads() {
    let lib = "package lib\n\ntype T struct{}\n\nfunc (t T) M() {}\n";
    let app = "package app\n\nimport \"example.test/lib\"\n\nfunc P(t lib.T) { t.M() }\n";
    let mut files = vec![
        (
            "go.mod",
            "module example.test/r\n\ngo 1.22\n\nrequire example.test/lib v1.0.0\n\nreplace example.test/lib => ./fork\n",
        ),
        ("fork/go.mod", "module example.test/libfork\n\ngo 1.22\n"),
        ("fork/lib.go", lib),
        ("app/app.go", app),
    ];
    assert_eq!(
        found(&files, "t.M"),
        ["fork/lib.go:5 exact"],
        "the fork alone"
    );
    files.push(("orig/go.mod", "module example.test/lib\n\ngo 1.22\n"));
    files.push(("orig/lib.go", lib));
    assert_eq!(
        found(&files, "t.M"),
        ["fork/lib.go:5 exact"],
        "beside the original"
    );
}
