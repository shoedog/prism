//! #1079 fold: the `.gitmodules` manifest is opened without following a link, and the
//! descriptor, not a path check that ran first, decides what is read (S3).
use super::submodules::{declared, open_manifest};
use std::fs;

const MANIFEST: &str =
    "[submodule \"vendor\"]\n\tpath = vendor\n\turl = https://example.invalid/x\n";

#[cfg(unix)]
#[test]
fn the_open_helper_refuses_a_link_with_no_prior_metadata_check() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("real"), MANIFEST).unwrap();
    std::os::unix::fs::symlink("real", dir.path().join(".gitmodules")).unwrap();
    assert!(open_manifest(&dir.path().join(".gitmodules")).is_err());
    assert!(open_manifest(&dir.path().join("real")).is_ok());
}

#[test]
fn the_open_helper_reports_an_absent_manifest_as_not_found() {
    let dir = tempfile::tempdir().unwrap();
    let error = open_manifest(&dir.path().join(".gitmodules")).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
}

#[test]
fn declared_reads_a_regular_manifest_and_withholds_a_link_a_directory_and_an_oversize_file() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(declared(dir.path()), Some(Default::default()));
    fs::write(dir.path().join(".gitmodules"), MANIFEST).unwrap();
    let paths = declared(dir.path()).unwrap();
    assert_eq!(paths.into_iter().collect::<Vec<_>>(), ["vendor"]);
    fs::remove_file(dir.path().join(".gitmodules")).unwrap();
    fs::create_dir(dir.path().join(".gitmodules")).unwrap();
    assert_eq!(declared(dir.path()), None);
    fs::remove_dir(dir.path().join(".gitmodules")).unwrap();
    fs::write(
        dir.path().join(".gitmodules"),
        vec![b'#'; 2 * 1024 * 1024 + 1],
    )
    .unwrap();
    assert_eq!(declared(dir.path()), None);
    #[cfg(unix)]
    {
        fs::remove_file(dir.path().join(".gitmodules")).unwrap();
        fs::write(dir.path().join("real"), MANIFEST).unwrap();
        std::os::unix::fs::symlink("real", dir.path().join(".gitmodules")).unwrap();
        assert_eq!(declared(dir.path()), None);
    }
}
