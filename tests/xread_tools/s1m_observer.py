"""Observation-only schema bridge and incremental replay arm for S1m.

Each binary still builds navigation and collects spans using its own product
census. Observer keys use the same v4 facts computed on the same loaded files.
"""
import subprocess

from corpus_manifest import REPO
from observer_overlay import ARM, explicit_survey_census, git_bytes, put, replace_once

BASE = '6cbea1844edd5e5e6e6203ed4186f66429d58988'
C = 'src/call_graph/c/'
CENSUS = C + 'macro_census.rs'
LOADER = 'src/repo_loader/c_census.rs'
SURVEY = 'src/data_flow/build/xread_survey.rs'


def key_source():
    raw = (REPO / CENSUS).read_bytes()
    # Bind old fields independently too. Identical v3 facts must agree with the actual base.
    old = git_bytes(BASE, CENSUS)
    start = old.index(b'    pub fn digest(&self)')
    legacy = old[start:].replace(b'pub fn digest(', b'pub fn v3_digest(', 1)
    return raw + b'\nimpl CMacroCensus {\n' + legacy + b'''
impl CMacroCensus {
    pub fn pure_spellings(&self) -> usize {
        if self.incomplete() { 0 } else { self.macros.values().filter(|m| m.pure).count() }
    }
}
'''


def sources(repo, overlay, arm):
    base = (repo / CENSUS).read_bytes() == git_bytes(BASE, CENSUS)
    head = subprocess.check_output(['git','rev-parse','HEAD'],cwd=repo,text=True).strip()
    if head != BASE:
        raise ValueError('S1m requires the assigned pre-slice revision')
    if base and subprocess.check_output(['git','diff','HEAD','--','src','Cargo.toml','Cargo.lock','crates'],cwd=repo):
        raise ValueError('S1a comparison base must have clean product inputs')
    if arm and not base:
        raise ValueError('S1m replay arm requires the S1a base')
    replacements = {C + 'xread_keys.rs': key_source()}
    for child in (REPO / C / 'macro_census').glob('*.rs'):
        replacements[C + 'xread_keys/' + child.name] = child.read_bytes()
    mod = 'src/call_graph/c.rs'
    replacements[mod] = (repo / mod).read_bytes() + b'\npub mod xread_keys;\n'
    # Compute both hashes from the *same* scan (same read/contributor/loss sets).
    # Keep the actual native aggregate in every production cache and graph input.
    raw = (repo / LOADER).read_bytes()
    a = raw.index(b'fn aggregate(scan:'); b = raw.index(b'\npub(crate) fn gather(', a)
    canonical = raw[a:b].replace(b'fn aggregate(', b'fn projected_aggregate(').replace(
        b'texts_digest(&scan.texts)', b'crate::call_graph::c::xread_keys::texts_digest(&scan.texts)')
    raw = raw[:b] + canonical + raw[b:]
    raw = replace_once(raw, b'aggregate(&scan, &lost));', b'''{
            let native = aggregate(&scan, &lost);
            let common = projected_aggregate(&scan, &lost);
            let mut map = xread_aggregates().lock().unwrap();
            if let Some(old) = map.insert(native.clone(), common.clone()) { assert_eq!(old, common); }
            native
        });''')
    replacements[LOADER] = raw + b'''
fn xread_aggregates() -> &'static std::sync::Mutex<BTreeMap<String,String>> {
    static MAP: std::sync::OnceLock<std::sync::Mutex<BTreeMap<String,String>>> = std::sync::OnceLock::new();
    MAP.get_or_init(Default::default)
}
pub fn xread_manifests(input: &BTreeMap<String,String>) -> BTreeMap<String,String> {
    let mut output = input.clone();
    if let Some(value) = output.get_mut("c-census:aggregate") {
        *value = xread_aggregates().lock().unwrap().get(value).expect("unbound census aggregate").clone();
    }
    output
}
'''
    loader = 'src/repo_loader.rs'
    replacements[loader] = (overlay / loader).read_bytes() + b'\npub use c_census::xread_manifests;\n'
    replacements[mod] += (
        b'\npub fn xread_check_native(keys: &xread_keys::CMacroCensus, native: &str) { assert_eq!(keys.' +
        (b'v3_digest' if base else b'digest') + b'(), native); }\n')
    if arm:
        for path, anchor, addition in [
            ('src/data_flow/build/mod.rs', b'mod aliases;', b'\nmod xread_survey;'),
            ('src/data_flow/build/file.rs', b'parsed.assignment_lvalue_spans_with_census(&func_node, &all_lines, c_census);',
             b'\n            super::xread_survey::apply(file_path, parsed.language, (func_node.start_byte(), func_node.end_byte()), (start, end), &mut lvalue_spans);'),
        ]:
            replacements[path] = replace_once(git_bytes(BASE, path), anchor, anchor + addition)
        path = 'src/data_flow/build/mod.rs'
        anchor = b'let _profile = crate::profile::Phase::serial("dfg");'
        replacements[path] = replace_once(replacements[path], anchor, anchor + b'\n        xread_survey::prepare(files, c_census);')
        replacements[SURVEY] = explicit_survey_census(git_bytes(ARM, SURVEY))
    for path, raw in replacements.items():
        put(overlay, path, raw)
    return sorted(replacements)


def driver(raw):
    # Identical adapter source on all three binaries. Retain actual digests for inspection.
    for old, new in [
        (b'fn scope_inputs(', b'use prism::call_graph::c::xread_keys as keys;\nfn scope_inputs('),
        (b'let manifests=family_manifest_hashes(&repo.manifest_hashes,family);',
         b'let common=repo_loader::xread_manifests(&repo.manifest_hashes);\n    let manifests=family_manifest_hashes(&common,family);'),
        (b'let macros=if c_family {census.digest()}',
         b'let key=keys::CMacroCensus::from_files(&repo.files); prism::call_graph::c::xread_check_native(&key,&census.digest());\n    let macros=if c_family {key.digest()}'),
        (b'"manifest_hashes":repo.manifest_hashes,"excluded_manifest_entries"', b'"manifest_hashes":common,"excluded_manifest_entries"'),
        (b'    let census_digest =', b'    let key=keys::CMacroCensus::from_files(files); prism::call_graph::c::xread_check_native(&key,&census.digest());\n    let census_digest ='),
        (b'unwrap_or_else(||census.digest())', b'unwrap_or_else(||key.digest())'),
        (b'let census_identity = repo.as_ref().map(|r| r.manifest_hashes.clone())', b'let census_identity = repo.as_ref().map(|r| repo_loader::xread_manifests(&r.manifest_hashes))'),
        (b'    timing("census");', b'''    let native_manifests=repo.as_ref().map(|r|r.manifest_hashes.clone()).unwrap_or_default();
    let old_inputs=if scoped {family_manifest_hashes(&native_manifests,&family)} else {native_manifests.clone()};
    let old_texts=if scoped && !family.contains(&Language::C) {vec![]} else {text_inputs.clone()};
    let old_scope=hash(&serde_json::to_vec(&json!([identity_inputs,old_texts,old_inputs,lane["census_rule"]])).unwrap());
    let old_facts=if scoped && !family.contains(&Language::C) {String::new()} else {census.digest()};
    write(out,"native-census.json",&json!({"native_key":[old_scope,old_facts],"common_key":[scope_digest,census_digest],
        "native":census.digest(),"v4":key.digest(),"v3":key.v3_digest(),
        "pure_spellings":key.pure_spellings(),"incomplete":key.incomplete(),"native_manifests":repo.as_ref().map(|r| &r.manifest_hashes)}));
    timing("census");'''),
    ]:
        raw = replace_once(raw, old, new)
    return raw
