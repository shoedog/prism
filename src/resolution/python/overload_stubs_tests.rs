//! Small programs for `overload_stubs` (#1087), in the format of `name_reads_tests`.

#[test]
fn a_call_runs_the_implementation_and_no_stub() {
    super::name_reads_tests::check(include_str!("name_reads_tests/overloads.json"));
}

#[test]
fn overload_filter_respects_listed_but_unparsed_typing() {
    for shadow in ["typing.pyc", "pkg/typing.py"] {
        let dir = tempfile::TempDir::new().unwrap();
        std::fs::create_dir(dir.path().join("pkg")).unwrap();
        std::fs::write(dir.path().join(shadow), "").unwrap();
        assert_overload_definitions_kept(dir.path(), shadow, "typing");
    }
}

#[cfg(unix)]
#[test]
fn overload_filter_respects_symlinked_library_packages() {
    for library in ["typing", "typing_extensions"] {
        let dir = tempfile::TempDir::new().unwrap();
        std::fs::create_dir(dir.path().join("pkg")).unwrap();
        std::fs::create_dir(dir.path().join("vendor")).unwrap();
        std::fs::write(
            dir.path().join("vendor/__init__.py"),
            "def overload(fn): return fn\n",
        )
        .unwrap();
        let link = format!("pkg/{library}");
        std::os::unix::fs::symlink("../vendor", dir.path().join(&link)).unwrap();
        assert_overload_definitions_kept(dir.path(), &format!("{link}/"), library);
    }
}

fn assert_overload_definitions_kept(root: &std::path::Path, shadow: &str, library: &str) {
    std::fs::write(root.join("pkg/__init__.py"), "").unwrap();
    std::fs::write(
        root.join("pkg/app.py"),
        format!("from {library} import overload\n@overload\ndef pick(x): return 1\ndef pick(x): return 2\ndef run(): return pick(1)\n"),
    )
    .unwrap();

    let mut loaded = crate::repo_loader::load_repo(root).unwrap();
    let inputs = loaded.scope_graph_inputs.as_ref().unwrap();
    assert!(inputs
        .python_source_paths
        .as_ref()
        .unwrap()
        .contains(shadow));
    // A review may list a source file without admitting it.
    loaded.files.remove(shadow);
    let graph =
        crate::call_graph::CallGraph::build_with_scope_graph_inputs(&loaded.files, Some(inputs));
    let site = graph
        .calls
        .values()
        .flatten()
        .find(|site| site.caller.file == "pkg/app.py" && site.line == 5)
        .unwrap();
    let mut lines: Vec<_> = graph
        .resolve_call_site_full(site)
        .resolved
        .iter()
        .map(|hit| hit.target.start_line)
        .collect();
    lines.sort_unstable();
    assert_eq!(lines, [2, 4], "{shadow}");
}
