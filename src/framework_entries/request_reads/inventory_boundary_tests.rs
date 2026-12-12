//! Inputs which the disk walk alone cannot certify for the request-reads producer.
use super::{Inventory, ModuleCensus, ModuleLookup};
use crate::ast::ParsedFile;
use crate::languages::Language;
use std::fs;

const MODULES: &str = "# checkouts have external metadata\r\n\
    [submodule \"backend\"]\r\n\tpath = service\r\n\turl = ../backend.git\r\n\
    [submodule \"other\"]\n\tPaTh = \"pkg/deps\"\n";

fn tree() -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    for path in [
        "service/__init__.py",
        "service/app.py",
        "service/items.py",
        "services/items.py",
        "pkg/deps/items.py",
        "pkg/local.py",
        "top.py",
    ] {
        let file = repo.path().join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, "pass\n").unwrap();
    }
    repo
}

#[test]
fn listed_submodules_without_gitfiles_withhold_hops_leaves_and_relative_bases() {
    let repo = tree();
    fs::write(repo.path().join(".gitmodules"), MODULES).unwrap();
    let inventory = Inventory::load(repo.path()).unwrap();
    let mut failures = Vec::new();
    for (name, level, from) in [
        ("service.items", 0, "service/app.py"),
        ("service", 0, "top.py"),
        ("", 1, "service/app.py"),
        ("items", 1, "service/app.py"),
        ("pkg.deps", 0, "top.py"),
        ("pkg.deps.items", 0, "top.py"),
        ("items", 1, "pkg/deps/app.py"),
    ] {
        let answer = inventory.resolve(name, level, from);
        if !matches!(answer, ModuleLookup::Unavailable(_)) {
            failures.push(format!("{name:?} level {level} from {from}: {answer:?}"));
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
    for (name, path) in [
        ("services.items", "services/items.py"),
        ("pkg.local", "pkg/local.py"),
    ] {
        assert_eq!(
            inventory.resolve(name, 0, "top.py"),
            ModuleLookup::Source(path.into())
        );
    }
}

#[test]
fn registration_inputs_exclude_both_kinds_of_submodule_and_keep_skip_evidence() {
    let repo = tree();
    fs::write(repo.path().join(".gitmodules"), MODULES).unwrap();
    fs::write(repo.path().join("services/.git"), "gitdir: ../other\n").unwrap();
    fs::create_dir(repo.path().join("pkg/.git")).unwrap();
    let inventory = Inventory::load(repo.path()).unwrap();
    assert_eq!(inventory.files().keys().collect::<Vec<_>>(), ["top.py"]);
    for path in ["service/app.py", "services/items.py", "pkg/local.py"] {
        assert!(
            inventory.skipped().iter().any(|skip| {
                skip.path == path || (skip.path.ends_with('/') && path.starts_with(&skip.path))
            }),
            "{path}"
        );
    }
    assert_eq!(
        inventory.resolve("fastapi", 0, "top.py"),
        ModuleLookup::Absent
    );
}

#[test]
fn an_absent_manifest_keeps_ordinary_sources_but_not_embedded_handlers() {
    let repo = tree();
    fs::write(repo.path().join("service/.git"), "gitdir: ../other\n").unwrap();
    let inventory = Inventory::load(repo.path()).unwrap();
    assert_eq!(
        inventory.resolve("pkg.local", 0, "top.py"),
        ModuleLookup::Source("pkg/local.py".into())
    );
    assert!(!inventory.files().contains_key("service/app.py"));
}

fn assert_opaque(inventory: Inventory) {
    assert!(matches!(
        inventory.resolve("service.items", 0, "top.py"),
        ModuleLookup::Unavailable(_)
    ));
    assert!(matches!(
        inventory.resolve("fastapi", 0, "top.py"),
        ModuleLookup::Unavailable(_)
    ));
    assert!(inventory.files().is_empty());
    assert!(inventory.skipped().iter().any(|skip| skip.path == "."));
}

#[test]
fn an_uncertain_manifest_cannot_supply_partial_proof() {
    let repo = tree();
    let path = repo.path().join(".gitmodules");
    for bad in [
        "path = pkg\n",
        "[submodule \"partial\"]\nurl = ../other\n",
        "[submodule \"x\"]\npath = pkg\npath = other\n",
        "[submodule \"x\"]\npath = pkg/../service\n",
        "[submodule \"x\"]\npath = ser\\\nvice\n",
        "[submodule \"x\"]\npath = \"service\n",
        "[include]\npath = config\n",
        "[submodule \"x\"]\npath = pkg\nunparsed\n",
    ] {
        fs::write(&path, bad).unwrap();
        assert_opaque(Inventory::load(repo.path()).unwrap());
    }
    fs::write(&path, [0xff]).unwrap();
    assert_opaque(Inventory::load(repo.path()).unwrap());
    fs::write(&path, vec![b' '; 2 * 1024 * 1024 + 1]).unwrap();
    assert_opaque(Inventory::load(repo.path()).unwrap());
}

#[test]
fn a_manifest_must_be_a_regular_file() {
    let repo = tree();
    fs::create_dir(repo.path().join(".gitmodules")).unwrap();
    assert_opaque(Inventory::load(repo.path()).unwrap());
}

#[cfg(unix)]
#[test]
fn a_symlink_to_even_an_empty_manifest_is_not_a_certificate() {
    let repo = tree();
    fs::write(repo.path().join("empty"), "").unwrap();
    std::os::unix::fs::symlink("empty", repo.path().join(".gitmodules")).unwrap();
    assert_opaque(Inventory::load(repo.path()).unwrap());
}

#[test]
fn the_inventory_requires_the_dot_in_the_python_suffix() {
    let repo = tree();
    fs::write(repo.path().join("py"), "pass\n").unwrap();
    fs::write(repo.path().join("py.py"), "pass\n").unwrap();
    let inventory = Inventory::load(repo.path()).unwrap();
    assert!(inventory.files().contains_key("py.py"));
    assert!(!inventory.files().contains_key("py"));
    assert!(matches!(
        inventory.resolve("py", 0, "top.py"),
        ModuleLookup::Unavailable(_)
    ));
}

fn census(head: &str) -> Option<ModuleCensus> {
    let source = format!("{head}from fastapi import APIRouter\nr = APIRouter()\n@r.get('/q')\ndef f(q: str): return q\n");
    let file = ParsedFile::parse("app.py", &source, Language::Python).unwrap();
    assert!(!file.tree.root_node().has_error());
    ModuleCensus::build(&file)
}

#[test]
fn a_lone_cr_inside_a_comment_can_hide_a_builtin_rebinding() {
    assert!(census("# note\r\nstr = object\n")
        .unwrap()
        .bindings()
        .contains_key("str"));
    assert!(census("# note\rstr = object\n").is_none());
}

#[test]
fn a_valid_alternate_decoding_can_hide_a_builtin_rebinding_or_change_a_name() {
    for head in [
        "# coding: unicode_escape\n# \\nstr = object\n",
        "#!python\n# -*- coding=latin-1 -*-\nµ = 1\n",
        " \t\n\x0c# coding:\tlatin-1\nµ = 1\n",
    ] {
        assert!(census(head).is_none(), "{head:?}");
    }
    for head in [
        "# coding: UTF-8\n",
        "\u{feff}# coding=utf_8\n",
        "#!python\n# coding: utf8\n",
        "pass\n# coding: latin-1\n",
        "#!/usr/bin/python\n# comment\n# coding: latin-1\n",
        "# encoding notes\n",
    ] {
        assert!(census(head).is_some(), "{head:?}");
    }
}
