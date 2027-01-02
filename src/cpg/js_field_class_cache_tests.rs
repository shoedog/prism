use super::fallback_lifetime_tests::assert_no_cpg_fallback;
use super::CodePropertyGraph;
use crate::ast::ParsedFile;
use crate::call_graph::CallSite;
use crate::cpg_cache::{compute_file_hashes, load_cache, save_cache, CacheResult, SaveOutcome};
use crate::languages::Language;
use crate::resolution::{ResolutionConfidence, ResolutionKind, ResolutionOutcome};
use std::collections::BTreeMap;

#[path = "../../tests/fixtures/js_field_class_cache.rs"]
mod fixture;
use fixture::{CALLER, CALLER_NAME, EDITS, INITIAL, INITIAL_TARGET};

fn parse(sources: &BTreeMap<String, String>) -> BTreeMap<String, ParsedFile> {
    sources
        .iter()
        .map(|(path, source)| {
            let parsed = ParsedFile::parse(path, source, Language::TypeScript).unwrap();
            (path.clone(), parsed)
        })
        .collect()
}

fn call(cpg: &CodePropertyGraph) -> (&CallSite, ResolutionOutcome<'_>) {
    let cg = &cpg.call_graph;
    let in_caller =
        |site: &&CallSite| site.caller.file == CALLER && site.caller.name == CALLER_NAME;
    let outgoing = cg
        .calls
        .values()
        .flatten()
        .filter(in_caller)
        .collect::<Vec<_>>();
    let [site] = outgoing.as_slice() else {
        panic!("expected one outgoing call, got {outgoing:?}");
    };
    assert_eq!(site.callee_name, "m");
    let incoming = cg.callers["m"].iter().filter(in_caller).collect::<Vec<_>>();
    assert_eq!(incoming, [*site]);
    (site, cg.resolve_call_site_full(site))
}

fn check_exact(outcome: &ResolutionOutcome<'_>, target: Option<(&str, usize)>, step: &str) {
    let exact = outcome
        .resolved
        .iter()
        .filter(|hit| hit.confidence == ResolutionConfidence::Exact)
        .map(|hit| (hit.target.file.as_str(), hit.target.start_line, hit.kind))
        .collect::<Vec<_>>();
    let expected = target.map(|(file, line)| (file, line, ResolutionKind::FieldTyped));
    assert_eq!(exact, expected.as_slice(), "{step}");
    if target.is_some() {
        assert_eq!(outcome.resolved.len(), 1, "{step}");
    }
}

#[test]
fn js_field_class_cpg_cache_matches_cold_after_edits() {
    let mut sources: BTreeMap<_, _> = INITIAL
        .iter()
        .map(|&(file, text)| (file.to_owned(), text.to_owned()))
        .collect();
    let cache = tempfile::tempdir().unwrap();
    let first = CodePropertyGraph::build(&parse(&sources));
    check_exact(&call(&first).1, Some(INITIAL_TARGET), "initial");
    assert_eq!(
        save_cache(&first, &compute_file_hashes(&sources), false, cache.path()).unwrap(),
        SaveOutcome::Saved
    );

    for edit in EDITS {
        let name = edit.name;
        for &(path, source) in edit.files {
            sources.insert(path.into(), source.into());
        }
        let hashes = compute_file_hashes(&sources);
        let parsed = parse(&sources);
        let cold = CodePropertyGraph::build(&parsed);
        let cold_call = call(&cold);
        check_exact(&cold_call.1, edit.target, name);

        let CacheResult::PartialHit {
            cached_call_graph,
            cached_dfg,
            changed_files,
        } = load_cache(&hashes, false, cache.path())
        else {
            panic!("{name}: expected a partial hit");
        };
        assert_eq!(
            changed_files,
            edit.files.iter().map(|(path, _)| (*path).into()).collect()
        );
        let partial = assert_no_cpg_fallback(|| {
            CodePropertyGraph::build_incremental(
                cached_call_graph,
                cached_dfg,
                &changed_files,
                &parsed,
                None,
            )
        });
        assert_eq!(call(&partial), cold_call, "{name}: partial");
        assert_eq!(
            save_cache(&partial, &hashes, false, cache.path()).unwrap(),
            SaveOutcome::Saved
        );

        let CacheResult::Hit(stored) = load_cache(&hashes, false, cache.path()) else {
            panic!("{name}: expected a stored hit");
        };
        assert_eq!(call(&stored), cold_call, "{name}: stored");
    }
}
