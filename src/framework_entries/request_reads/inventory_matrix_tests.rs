//! Module-path resolution variant matrix (lane 6 port, S1a fold 3). Generated: every expected answer
//! is what the frozen script copy's own resolver answered for the same tree (its inventory probes and
//! package-hop loop, without the binding-proof member checks), unless the row declares a stricter
//! port answer with its reason. `withheld` is any `Unavailable`.
use super::inventory::{Inventory, ModuleLookup};
use std::fs;
use std::path::Path;

enum Entry {
    Text(&'static str),
    Big,
    Binary,
    #[cfg_attr(not(unix), allow(dead_code))]
    Link(&'static str),
}

fn tree(files: &[(&str, Entry)]) -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    for (path, entry) in files {
        let full = repo.path().join(path);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        match entry {
            Entry::Text(text) => fs::write(full, text).unwrap(),
            Entry::Big => fs::write(full, vec![b'#'; 2 * 1024 * 1024 + 1]).unwrap(),
            Entry::Binary => fs::write(full, b"\0").unwrap(),
            Entry::Link(target) => link(Path::new(target), &full),
        }
    }
    repo
}

#[cfg(unix)]
fn link(target: &Path, path: &Path) {
    std::os::unix::fs::symlink(target, path).unwrap();
}

#[cfg(not(unix))]
fn link(_: &Path, _: &Path) {}

fn check(inventory: &Inventory, module: &str, level: usize, importing: &str, expected: &str) {
    let answer = inventory.resolve(module, level, importing);
    let matched = match (&answer, expected.split_once(':')) {
        (ModuleLookup::Source(path), Some(("source", want))) => path == want,
        (ModuleLookup::Absent, None) => expected == "absent",
        (ModuleLookup::Namespace(_), None) => expected == "namespace",
        (ModuleLookup::Unavailable(_), None) => expected == "withheld",
        _ => false,
    };
    assert!(
        matched,
        "{module:?} level {level} from {importing}: {answer:?}, expected {expected}"
    );
}

#[test]
fn resolve_matrix_package_vs_module_file() {
    let repo = tree(&[
        ("m.py", Entry::Text("x = 1\n")),
        ("m/__init__.py", Entry::Text("y = 1\n")),
        ("m/c.py", Entry::Text("z = 1\n")),
    ]);
    let inventory = Inventory::load(repo.path()).unwrap();
    // Declared, stricter than the script (absent): both `m.py` and `m/__init__.py`: the script's inventory answers None (absent), the port withholds (Ambiguous).
    check(&inventory, "m", 0, "app.py", "withheld");
    check(&inventory, "m.c", 0, "app.py", "withheld");
}

#[test]
fn resolve_matrix_name_ending_in_init() {
    let repo = tree(&[
        ("flat__init__.py", Entry::Text("x = 1\n")),
        ("flat__init__/child.py", Entry::Text("x = 1\n")),
    ]);
    let inventory = Inventory::load(repo.path()).unwrap();
    check(&inventory, "flat__init__.child", 0, "app.py", "withheld");
    // Declared, stricter than the script (source:flat__init__.py): `flat__init__.py` and the directory `flat__init__` are two entries of one name (Ambiguous).
    check(&inventory, "flat__init__", 0, "app.py", "withheld");
}

#[test]
fn resolve_matrix_name_containing_init() {
    let repo = tree(&[
        ("x__init__y/__init__.py", Entry::Text("x = 1\n")),
        ("x__init__y/c.py", Entry::Text("x = 1\n")),
    ]);
    let inventory = Inventory::load(repo.path()).unwrap();
    check(
        &inventory,
        "x__init__y.c",
        0,
        "app.py",
        "source:x__init__y/c.py",
    );
}

#[test]
fn resolve_matrix_genuine_package() {
    let repo = tree(&[
        ("ok/__init__.py", Entry::Text("x = 1\n")),
        ("ok/inner/child.py", Entry::Text("x = 1\n")),
    ]);
    let inventory = Inventory::load(repo.path()).unwrap();
    check(
        &inventory,
        "ok.inner.child",
        0,
        "app.py",
        "source:ok/inner/child.py",
    );
    // Declared, stricter than the script (absent): a namespace directory inside a package: the script's inventory answers None, the port reports Namespace; neither is a source.
    check(&inventory, "ok.inner", 0, "app.py", "namespace");
}

#[test]
fn resolve_matrix_parent_without_census() {
    let repo = tree(&[
        ("pkg/__init__.py", Entry::Text("from m import a,\n")),
        ("pkg/child.py", Entry::Text("x = 1\n")),
        (
            "low/__init__.py",
            Entry::Text("a = 1\nb = 2\nc = 3\nd = 4\ne = 5\nf = 6\ng = (\n"),
        ),
        ("low/child.py", Entry::Text("x = 1\n")),
    ]);
    let inventory = Inventory::load(repo.path()).unwrap();
    check(&inventory, "pkg.child", 0, "app.py", "withheld");
    check(&inventory, "pkg", 0, "app.py", "withheld");
    check(&inventory, "low.child", 0, "app.py", "withheld");
}

#[test]
fn resolve_matrix_leaf_without_census() {
    let repo = tree(&[("leaf.py", Entry::Text("from m import a,\n"))]);
    let inventory = Inventory::load(repo.path()).unwrap();
    check(&inventory, "leaf", 0, "app.py", "withheld");
}

#[test]
fn resolve_matrix_skipped_parent() {
    let repo = tree(&[
        ("big/__init__.py", Entry::Big),
        ("big/child.py", Entry::Text("x = 1\n")),
    ]);
    let inventory = Inventory::load(repo.path()).unwrap();
    // Declared, stricter than the script (source:big/child.py): the loader skips a file over 2 MiB; the script reads git.
    check(&inventory, "big.child", 0, "app.py", "withheld");
}

#[test]
fn resolve_matrix_skipped_candidate() {
    let repo = tree(&[("fastapi.py", Entry::Big)]);
    let inventory = Inventory::load(repo.path()).unwrap();
    // Declared, stricter than the script (source:fastapi.py): the loader skips a file over 2 MiB; the script reads git.
    check(&inventory, "fastapi", 0, "app.py", "withheld");
}

#[test]
#[cfg(unix)]
fn resolve_matrix_symlink_candidate() {
    let repo = tree(&[
        ("real.py", Entry::Text("x = 1\n")),
        ("link.py", Entry::Link("real.py")),
        ("realdir/__init__.py", Entry::Text("x = 1\n")),
        ("linkdir", Entry::Link("realdir")),
    ]);
    let inventory = Inventory::load(repo.path()).unwrap();
    check(&inventory, "link", 0, "app.py", "withheld");
    check(&inventory, "linkdir", 0, "app.py", "withheld");
    check(&inventory, "real", 0, "app.py", "source:real.py");
}

#[test]
fn resolve_matrix_hidden_segment() {
    let repo = tree(&[
        (".hidden/pkg/__init__.py", Entry::Text("x = 1\n")),
        (".hidden/app.py", Entry::Text("x = 1\n")),
    ]);
    let inventory = Inventory::load(repo.path()).unwrap();
    check(&inventory, "pkg", 0, "app.py", "absent");
    // Declared, stricter than the script (source:.hidden/pkg/__init__.py): the walk does not enter a hidden directory, so a file there is not inventoried (and no importing file there is loaded).
    check(&inventory, "pkg", 1, ".hidden/app.py", "withheld");
}

#[test]
fn resolve_matrix_namespace_directory() {
    let repo = tree(&[
        ("ns/a.py", Entry::Text("x = 1\n")),
        ("fastapi/routing.py", Entry::Text("x = 1\n")),
    ]);
    let inventory = Inventory::load(repo.path()).unwrap();
    // Declared, stricter than the script (absent): a non-native namespace directory: the script's inventory answers None, the port reports Namespace; neither is a source.
    check(&inventory, "ns", 0, "app.py", "namespace");
    check(&inventory, "ns.a", 0, "app.py", "source:ns/a.py");
    check(&inventory, "fastapi", 0, "app.py", "withheld");
    check(&inventory, "fastapi.routing", 0, "app.py", "withheld");
}

#[test]
fn resolve_matrix_two_candidate_roots() {
    let repo = tree(&[
        ("app/__init__.py", Entry::Text("x = 1\n")),
        ("app/x.py", Entry::Text("x = 1\n")),
        ("svc/pyproject.toml", Entry::Text("[project]\n")),
        ("svc/app/__init__.py", Entry::Text("x = 1\n")),
        ("svc/app/x.py", Entry::Text("x = 1\n")),
        ("svc/app/main.py", Entry::Text("x = 1\n")),
    ]);
    let inventory = Inventory::load(repo.path()).unwrap();
    // With K1 source roots the script answers withheld: root choice is the caller's (S5).
    check(&inventory, "app.x", 0, "svc/app/main.py", "source:app/x.py");
}

#[test]
fn resolve_matrix_dotted_through_a_module_file() {
    let repo = tree(&[
        ("flat.py", Entry::Text("x = 1\n")),
        ("flat/child.py", Entry::Text("x = 1\n")),
    ]);
    let inventory = Inventory::load(repo.path()).unwrap();
    check(&inventory, "flat.child", 0, "app.py", "withheld");
}

#[test]
fn resolve_matrix_case_difference() {
    let repo = tree(&[
        ("Pkg/__init__.py", Entry::Text("x = 1\n")),
        ("Mod.py", Entry::Text("x = 1\n")),
    ]);
    let inventory = Inventory::load(repo.path()).unwrap();
    check(&inventory, "pkg", 0, "app.py", "absent");
    check(&inventory, "mod", 0, "app.py", "absent");
    check(&inventory, "Pkg", 0, "app.py", "source:Pkg/__init__.py");
}

#[test]
fn resolve_matrix_relative_levels() {
    let repo = tree(&[
        ("pkg/__init__.py", Entry::Text("x = 1\n")),
        ("pkg/a.py", Entry::Text("x = 1\n")),
        ("pkg/sub/__init__.py", Entry::Text("x = 1\n")),
        ("pkg/sub/b.py", Entry::Text("x = 1\n")),
        ("top.py", Entry::Text("x = 1\n")),
    ]);
    let inventory = Inventory::load(repo.path()).unwrap();
    check(
        &inventory,
        "",
        1,
        "pkg/sub/b.py",
        "source:pkg/sub/__init__.py",
    );
    check(&inventory, "a", 2, "pkg/sub/b.py", "source:pkg/a.py");
    // Declared, stricter than the script (source:top.py): a relative import resolved from the repository root: the root is no package (Unresolvable).
    check(&inventory, "top", 3, "pkg/sub/b.py", "withheld");
    check(&inventory, "top", 4, "pkg/sub/b.py", "withheld");
    // Declared, stricter than the script (absent): a relative import of the repository root itself: the script probes `__init__.py` at the root and answers absent; the port reads a root package as no package (Unresolvable).
    check(&inventory, "", 3, "pkg/sub/b.py", "withheld");
    check(&inventory, "b", 1, "pkg/sub/b.py", "source:pkg/sub/b.py");
}

#[test]
fn resolve_matrix_empty_segment_or_leading_dot() {
    let repo = tree(&[
        ("pkg/__init__.py", Entry::Text("x = 1\n")),
        ("pkg/a.py", Entry::Text("x = 1\n")),
    ]);
    let inventory = Inventory::load(repo.path()).unwrap();
    // Declared, stricter than the script (absent): an empty segment is no plain identifier (NotIdentifier); the script answers absent.
    check(&inventory, "pkg..a", 0, "app.py", "withheld");
    // Declared, stricter than the script (absent): an empty segment is no plain identifier (NotIdentifier); the script answers absent.
    check(&inventory, ".pkg", 0, "app.py", "withheld");
    // Declared, stricter than the script (absent): an empty segment is no plain identifier (NotIdentifier); the script answers absent.
    check(&inventory, "pkg.", 0, "app.py", "withheld");
    check(&inventory, "", 0, "app.py", "withheld");
}

#[test]
fn resolve_matrix_non_ascii_segment() {
    let repo = tree(&[
        ("päkg/__init__.py", Entry::Text("x = 1\n")),
        ("päkg/mod.py", Entry::Text("x = 1\n")),
    ]);
    let inventory = Inventory::load(repo.path()).unwrap();
    // Declared, stricter than the script (source:päkg/__init__.py): a non-ASCII segment is no plain identifier (NotIdentifier).
    check(&inventory, "päkg", 0, "app.py", "withheld");
    // Declared, stricter than the script (source:päkg/mod.py): a non-ASCII segment is no plain identifier (NotIdentifier).
    check(&inventory, "päkg.mod", 0, "app.py", "withheld");
}

#[test]
fn resolve_matrix_bare_file_named_like_the_module() {
    let repo = tree(&[
        ("pydantic", Entry::Text("not a module\n")),
        ("pkg/__init__.py", Entry::Text("x = 1\n")),
        ("pkg/sub", Entry::Text("data\n")),
    ]);
    let inventory = Inventory::load(repo.path()).unwrap();
    check(&inventory, "pydantic", 0, "app.py", "withheld");
    check(&inventory, "pkg.sub", 0, "app.py", "withheld");
}

#[test]
fn resolve_matrix_extension_module_beside_the_source() {
    let repo = tree(&[
        ("fastapi.cpython-312-darwin.so", Entry::Binary),
        ("mod.py", Entry::Text("x = 1\n")),
        ("mod.cpython-312-darwin.so", Entry::Binary),
        ("pkg/__init__.py", Entry::Text("x = 1\n")),
        ("pkg/__init__.cpython-312.pyc", Entry::Binary),
    ]);
    let inventory = Inventory::load(repo.path()).unwrap();
    check(&inventory, "fastapi", 0, "app.py", "withheld");
    check(&inventory, "mod", 0, "app.py", "withheld");
    check(&inventory, "pkg", 0, "app.py", "withheld");
}
