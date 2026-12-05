"""Executed old/new S1p observer parity; enumerate all lanes/files before refusal.

Only run.driver and the new build receipt are identity differences. memory.json is
telemetry. Every other output must match byte-for-byte, including owner order and
duplicates. This is observer migration evidence, never a product acceptance waiver.
"""
import argparse
import json
import os
from itertools import zip_longest
from pathlib import Path
from corpus_manifest import write_new, sha, verify_lane
from observer_identity import bundle, validate_run
from observer_overlay import S1P, git_bytes
from run_layers import execute, observation_mode, family_authority
from stream_layers import same_bytes, file_hash, rows


def compare_outputs(old, new):
    excluded = {'run.json', 'observer-build.json', 'memory.json'}
    names = {p.name for p in old.iterdir()} | {p.name for p in new.iterdir()}
    differences = []
    for name in sorted(names - excluded):
        a, b = old / name, new / name
        if not (a.is_file() and b.is_file()) or not same_bytes(a, b):
            differences.append(dict(artifact=name, before=file_hash(a) if a.is_file() else None,
                                    after=file_hash(b) if b.is_file() else None))
    before, after = (json.loads((p / 'run.json').read_text()) for p in (old, new))
    before.pop('driver'); after.pop('driver')
    if before != after:
        differences.append(dict(artifact='run.json', before=before, after=after))
    changed_files = []
    for a, b in zip_longest(rows(old / 'owners.jsonl'), rows(new / 'owners.jsonl')):
        if a != b:
            changed_files.append(dict(before=None if a is None else a['path'],
                                      after=None if b is None else b['path']))
    return dict(artifacts=differences, files=changed_files, equal=not differences,
                byte_equal_artifacts=sorted(names - excluded - {r['artifact'] for r in differences}))


def fixture_manifest(out):
    import shutil
    from corpus_manifest import freeze_lane, HERE
    from goldens import fixtures
    lanes = []
    grammar = sha((HERE.parents[1] / 'Cargo.lock').read_bytes())
    for lang, path in fixtures():
        source = out / 'sources' / lang / path.stem
        source.mkdir(parents=True)
        shutil.copyfile(path, source / path.name)
        lanes.append(freeze_lane(dict(lane=lang+'/'+path.stem, root=str(source.resolve()),
                    scope='.', extensions=[path.suffix]), out / 'blobs', grammar))
    if len(lanes) != 134:
        raise ValueError('incomplete L2 parity population')
    path = out / 'fixtures.lock.json'
    write_new(path, dict(schema=1, lanes=lanes))
    return path


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for name in ('old', 'new', 'out'):
        p.add_argument('--'+name, type=Path, required=True)
    select = p.add_mutually_exclusive_group(required=True)
    select.add_argument('--manifest', type=Path)
    select.add_argument('--fixtures', action='store_true')
    p.add_argument('--lane', action='append')
    p.add_argument('--full-scope', action='append', default=[],help='same named whole-repository override as L3')
    a = p.parse_args()
    old, new = bundle(a.old, legacy=True), bundle(a.new)
    if old['inputs']['effective_source_sha256'] != new['inputs']['effective_source_sha256']:
        raise ValueError('old/new parity must use identical S1p library sources')
    # Bind every original base-library byte, not just a declaration of its revision.
    for path, digest in new['inputs']['source_sha256'].items():
        if sha(git_bytes(S1P, path)) != digest:
            raise ValueError('parity library is not exact S1p: '+path)
    if new['bridge'] is not None or old['bridge'] is not None:
        raise ValueError('parity library cannot be an arm bridge')
    a.out.mkdir(parents=True, exist_ok=False)
    manifest = fixture_manifest(a.out) if a.fixtures else a.manifest.resolve()
    frame = json.loads(manifest.read_text())
    lanes = [l for l in frame['lanes'] if a.lane is None or l['lane'] in a.lane]
    if not lanes or a.lane and {l['lane'] for l in lanes} != set(a.lane):
        raise ValueError('empty/unknown parity lanes')
    env = {k:v for k,v in os.environ.items() if not k.startswith('PRISM_XREAD_SURVEY_')}
    env['PRISM_EDGES_BYTES'] = '1'
    results = {}
    for lane in lanes:
        name = lane['lane']; verify_lane(lane)
        folder = a.out / name; folder.mkdir(parents=True)
        mode = observation_mode(lane,a.fixtures,a.full_scope)
        # The NEW S1p binary supplies L3's scope authority. Its driver identity is
        # deliberately different from OLD; do not copy that proof into OLD output.
        if mode == 'family-observe':
            family_authority(manifest,name,new['binary'],folder,env,lane['root'])
        for side, bound in (('old', old), ('new', new)):
            dest = folder / side
            if sha(Path(bound['binary']).read_bytes()) != bound['sha256']:
                raise ValueError('observer executable changed during parity')
            execute([bound['binary'], mode, '--manifest', manifest, '--lane', name, '--out', dest], dest, env)
            if side == 'new': validate_run(dest, bound)
        result = dict(compare_outputs(folder / 'old', folder / 'new'),mode=mode)
        write_new(folder / 'parity.json', result); results[name] = result
    write_new(a.out / 'summary.json', dict(library=S1P, old={k:v for k,v in old.items() if k!='inputs'},
        new={k:v for k,v in new.items() if k!='inputs'}, lanes=results,
        differences=[name for name,r in results.items() if not r['equal']]))
    if any(not r['equal'] for r in results.values()):
        raise ValueError('observer differences enumerated in summary.json; attribute before acceptance')


if __name__ == '__main__':
    main()
