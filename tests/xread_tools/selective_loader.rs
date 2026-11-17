// Appended only to a temporary repo_loader source overlay by build_corpus_driver.py.
// Reuse production parsing, admission, census stamping and graph inputs; never walk candidates.
pub fn xread_load_selection(root: &Path, paths: &[String]) -> Result<LoadedRepo> {
    let mut items = Vec::new();
    let mut candidates = Vec::new();
    for rel in paths {
        anyhow::ensure!(!Path::new(rel).is_absolute() && !Path::new(rel).components().any(|c|
            matches!(c, std::path::Component::ParentDir)), "unsafe selection path");
        let language = Language::from_path(rel).context("unsupported selected language")?;
        let meta = std::fs::symlink_metadata(root.join(rel))?;
        let reason = if meta.file_type().is_symlink() { Some(SkipReason::Symlink) }
            else if meta.len() > MAX_FILE_BYTES { Some(SkipReason::TooLarge { bytes: meta.len() }) }
            else if language == Language::Go && rel.split('/').any(|c| c == "testdata") { Some(SkipReason::GoTestdata) }
            else { None };
        if let Some(reason) = reason {
            items.push(MergeItem::Skip(SkippedFile { path: rel.clone(), reason }));
            continue;
        }
        candidates.push(CandidateData { rel: rel.clone(), source: std::fs::read_to_string(root.join(rel))?, language });
        items.push(MergeItem::Candidate { rel: rel.clone() });
    }
    Ok(merge_walk_items(root, items, parse_candidates_parallel(candidates), collect_manifest_snapshot(root),
        crate::resolution::js_ts::paths_snapshot::JsPathsSnapshot::capture(root)))
}
