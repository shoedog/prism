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
                Some((xread_rel_dir(root, &path), SkipReason::Ignored))
            } else if meta.file_type().is_symlink() {
                Some((self::rel(root, &path), SkipReason::Symlink))
            } else if meta.is_dir() && name.starts_with('.') {
                Some((xread_rel_dir(root, &path), SkipReason::Hidden))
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

// Whole production walk, with family filtering BEFORE parsing (not a selected-path load).
// Keep every loader skip and the manifest snapshot: merge_walk_items invokes the unchanged
// production census gather, including non-C include targets and skipped C-like inputs.
pub fn xread_load_family_scope(root: &Path, family: &[Language], only_family: bool)
    -> Result<(LoadedRepo, Vec<(String, String, Language)>)> {
    xread_load_mixed_scope(root,family,if only_family {Some(&[])} else {None})
}

// None = full; Some([]) = family; Some(paths) = family + exactly those foreign files.
pub fn xread_load_mixed_scope(root: &Path, family: &[Language], foreign: Option<&[String]>)
    -> Result<(LoadedRepo, Vec<(String, String, Language)>)> {
    let (mut items, mut candidates, snapshot) = collect_walk_items(root, None)?;
    let mut inventory = BTreeMap::new();
    for c in candidates.iter().filter(|c| family.contains(&c.language)) {
        inventory.insert(c.rel.clone(), (format!("{:x}", Sha256::digest(c.source.as_bytes())), c.language));
    }
    // Hash regular family files rejected before parse too; refusals must not disappear.
    for item in &items { if let MergeItem::Skip(s) = item {
        if let Some(language) = Language::from_path(&s.path) {
            if family.contains(&language) && std::fs::symlink_metadata(root.join(&s.path))
                .is_ok_and(|m| m.is_file() && !m.file_type().is_symlink()) {
                let bytes = std::fs::read(root.join(&s.path))?;
                inventory.insert(s.path.clone(), (format!("{:x}", Sha256::digest(&bytes)), language));
            }
        }
    }}
    if let Some(foreign)=foreign {
        anyhow::ensure!(foreign.iter().collect::<BTreeSet<_>>().len()==foreign.len() && foreign.iter().all(|p|
            candidates.iter().any(|c| &c.rel==p && !family.contains(&c.language))),"unknown/duplicate colliding foreign file");
        candidates.retain(|c| family.contains(&c.language) || foreign.contains(&c.rel));
        let paths: BTreeSet<_> = candidates.iter().map(|c| c.rel.clone()).collect();
        items.retain(|i| match i { MergeItem::Candidate {rel} => paths.contains(rel), _ => true });
    }
    let repo = merge_walk_items(root, items, parse_candidates_parallel(candidates), snapshot,
        crate::resolution::js_ts::paths_snapshot::JsPathsSnapshot::capture(root));
    Ok((repo, inventory.into_iter().map(|(p,(h,l))| (p,h,l)).collect()))
}

// Exact production callable registration; includes methods, synthetic anonymous/module
// owners and every target call spelling. This constructs no CallGraph/NavigationIndex/CPG.
pub fn xread_name_collisions(files: &BTreeMap<String,ParsedFile>, family: &[Language]) -> serde_json::Value {
    use serde_json::json;
    let mut definitions: BTreeMap<String,Vec<serde_json::Value>>=BTreeMap::new();
    let mut calls: BTreeMap<String,Vec<serde_json::Value>>=BTreeMap::new();
    for (path,p) in files {
        for n in crate::anon_owner::owner_nodes(p) {
            let Some(id)=crate::anon_owner::emitted_identity(p,&n,path) else {continue;};
            if !family.contains(&p.language) {
                definitions.entry(id.name).or_default().push(json!({"path":path,"language":p.language,
                    "range":[n.start_byte(),n.end_byte()],"method":p.language.method_owner(&n).is_some()}));
            } else {
                let lines=(id.start_line..=id.end_line).collect();
                for call in p.function_calls_with_spans_on_lines(&n,&lines,&BTreeSet::new()) {
                    calls.entry(call.callee_name).or_default().push(json!({"path":path,"range":[call.start_byte,call.end_byte],"line":call.line}));
                }
            }
        }
    }
    let mut foreign=BTreeSet::new();let mut collisions=vec![];
    for (name,defs) in definitions {if let Some(sites)=calls.get(&name) {
        for d in &defs {foreign.insert(d["path"].as_str().unwrap().to_owned());}
        collisions.push(json!({"name":name,"definitions":defs,"calls":sites}));
    }}
    json!({"collisions":collisions,"colliding_files":foreign})
}

// Forced-selection graph inputs: no native parsing or private census-text stamping.
pub fn xread_forced_repo(root: &Path, files: BTreeMap<String, ParsedFile>) -> LoadedRepo {
    let manifest_snapshot = collect_manifest_snapshot(root);
    let (inputs, _) = scope_graph_build_inputs_from_snapshot(root, &files, manifest_snapshot.clone(),
        crate::resolution::js_ts::paths_snapshot::JsPathsSnapshot::capture(root));
    let file_hashes = files.iter().map(|(p,f)| {
        let mut h = Sha256::new(); h.update(f.source.as_bytes()); (p.clone(), format!("{:x}", h.finalize()))
    }).collect();
    LoadedRepo { root: root.to_path_buf(), files, file_hashes, manifest_hashes: inputs.manifest_hashes.clone(),
        manifest_snapshot, scope_graph_inputs: Some(inputs), skipped: vec![], type_db: None }
}

// main moved `rel_dir` into the private `walk` module (repo_loader/walk.rs); this overlay keeps its
// own copy, byte-identical in behaviour, so it compiles against the integrated loader.
fn xread_rel_dir(root: &Path, path: &Path) -> String {
    let mut path = self::rel(root, path);
    if !path.ends_with('/') {
        path.push('/');
    }
    path
}
