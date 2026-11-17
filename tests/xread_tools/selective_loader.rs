// Appended only to a temporary repo_loader source overlay by build_corpus_driver.py.
// Reuse production parsing, admission, census stamping and graph inputs; never walk candidates.
pub fn xread_load_selection(root: &Path, paths: &[String]) -> Result<LoadedRepo> {
    let mut items = Vec::new();
    let mut candidates = Vec::new();
    let mut skipped = BTreeSet::new();
    for rel in paths {
        anyhow::ensure!(!Path::new(rel).is_absolute() && !Path::new(rel).components().any(|c|
            !matches!(c, std::path::Component::Normal(_))), "unsafe selection path");
        let mut path = root.to_path_buf();
        let mut refusal = None;
        for part in Path::new(rel).components() {
            let name = part.as_os_str().to_string_lossy();
            let parent_is_root = path == root;
            path.push(part.as_os_str());
            let meta = match std::fs::symlink_metadata(&path) {
                Ok(meta) => meta,
                Err(_) => { refusal = Some((self::rel(root, &path), SkipReason::Unreadable)); break; }
            };
            let reason = if skip_dir(&name, parent_is_root) && (meta.is_dir() || meta.file_type().is_symlink()) {
                Some((rel_dir(root, &path), SkipReason::Ignored))
            } else if meta.file_type().is_symlink() {
                Some((self::rel(root, &path), SkipReason::Symlink))
            } else if meta.is_dir() && name.starts_with('.') {
                Some((rel_dir(root, &path), SkipReason::Hidden))
            } else if path == root.join(rel) {
                let reason = if is_manifest_name(&name) { Some(if std::fs::read(&path).is_ok() { SkipReason::Unsupported } else { SkipReason::Unreadable }) }
                    else if meta.len() > MAX_FILE_BYTES { Some(SkipReason::TooLarge { bytes: meta.len() }) }
                    else if Language::from_path(rel) == Some(Language::Go) && rel.split('/').any(|c| c == "testdata") { Some(SkipReason::GoTestdata) }
                    else { None };
                reason.map(|r| (rel.clone(), r))
            } else { None };
            if reason.is_some() { refusal = reason; break; }
        }
        if let Some((path, reason)) = refusal {
            if skipped.insert(path.clone()) { items.push(MergeItem::Skip(SkippedFile { path, reason })); }
            continue;
        }
        let source = match std::fs::read(root.join(rel)) {
            Ok(bytes) => match String::from_utf8(bytes) {
                Ok(source) => source,
                Err(_) => { items.push(MergeItem::Skip(SkippedFile { path: rel.clone(), reason: SkipReason::NotUtf8 })); continue; }
            },
            Err(_) => { items.push(MergeItem::Skip(SkippedFile { path: rel.clone(), reason: SkipReason::Unreadable })); continue; }
        };
        let Some(language) = Language::from_path(rel) else {
            items.push(MergeItem::Skip(SkippedFile { path: rel.clone(), reason: SkipReason::Unsupported })); continue;
        };
        candidates.push(CandidateData { rel: rel.clone(), source, language });
        items.push(MergeItem::Candidate { rel: rel.clone() });
    }
    Ok(merge_walk_items(root, items, parse_candidates_parallel(candidates), collect_manifest_snapshot(root),
        crate::resolution::js_ts::paths_snapshot::JsPathsSnapshot::capture(root)))
}
