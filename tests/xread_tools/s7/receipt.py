"""Bind stage results and prepare admission_s7. Durable admission belongs to the controller."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import sys

if not __package__:
    sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from s6w import carried
from s7.preview import preview
from s7.population import OWNERS, CASE
from s7.check_witnesses import HERE, require
from s7.verify import files_to_probe
from s7.compiler import DISABLED
from s7.check_selection import check

BASE = '7dd3e6bbeb45b462aee8d8d519323ad5a815927a'
LANES = ('redis leveldb leveldb_hpp_only googletest guava vitess_java cockroach_java '
         'excalidraw-ts excalidraw-js ripgrep caddy black cpython').split()
TARGETS = 'redis leveldb leveldb_hpp_only googletest guava vitess_java cockroach_java cpython'.split()
STAGES = [
    *('custody fmt compiler red build-base build probes drivers isolation adapter prior positions '
      'alias-base alias-candidate alias prune-inventory prune hybrid-base hybrid-candidate lib ast '
      'lang_java lang_cpp lang_c navigation integration prism-review prism-mcp consumers parity '
      'supplemental capture-fixtures').split(),
    *('capture '+lane for lane in LANES),
    *'trace population lock check-samples transition certify replay l2'.split(),
    *('l3 '+lane for lane in LANES),
    *('profile '+lane for lane in TARGETS),
    'trace-counts', 'wrong-designs', 'python', 'tier',
]


def inventory():
    """Required results and immutable result directories, by producing stage.

    Derive mandatory lane names from the checkout, never from surviving run files.
    Bind additional files in completed result directories too (e.g. reduced-scope
    observations and reader projections). The shared evidence tree grows during
    replay, so assign its individual files to their respective producers.
    """
    outputs = {s: [] for s in STAGES}
    trees = {}

    def bind(stage, paths, folders=()):
        outputs[stage].extend(paths)
        if folders:
            trees[stage] = folders

    frames = [f.replace('/', '-') for f in sorted(json.loads((HERE/'witness-owners.json').read_bytes()))]
    goldens = HERE.parents[1]/'fixtures/dfg_xread/goldens'
    fixtures = [str(p.relative_to(goldens)).removesuffix('.edges.jsonl')
                for p in sorted(goldens.rglob('*.edges.jsonl'))]
    require(len(fixtures) == 134, 'wrong frozen L2 fixture inventory')
    require(len(frames) == 208, 'wrong S7 witness inventory')
    lanes = LANES + fixtures
    sides = ('base', 'candidate')
    ledgers = ['ledger.json', 'ledger.json.owners.jsonl']
    bind('custody', ['inputs.sha256', 'candidate-head.txt', 'candidate-inputs.txt',
                     'candidate-files.tar', 'tracked.patch', 'worktree.txt', 'rustc.txt','candidate-completed_slices.json','candidate-l2_routes.json'])
    frames.extend(f.replace('/', '-')+'-no-drop' for f in DISABLED)
    bind('compiler', [f'clang/{f}.{ext}' for f in frames for ext in ('ast', 'warnings')])
    bind('red', ['test-overlay.sha256', 'red-receipt.sha256', 'base-red.txt',
                 'red-failures.json', 'red-status.txt', 'base-witness-owners.json'])
    bind('build-base', ['base-cargo.jsonl'])
    bind('build', ['candidate-cargo.jsonl'])
    probes = [f.replace('/', '-') for f in sorted(files_to_probe())]
    bind('probes', ['probes.sha256'] + [f'probe-logs/{f}.{mode}.{side}'
         for f in probes for mode in ('functions', 'root') for side in sides], ['probe-logs'])
    bind('drivers', ['controller-inputs.sha256', 'executables.sha256', 'trace-driver/trace-inputs.json',
                     'trace-driver/trace-outputs.json'] + [f'{side}-driver/build-{kind}.json'
                     for side in (*sides, 'arm') for kind in ('inputs', 'outputs')])
    bind('isolation', [f'filter-s4b-{s}.txt' for s in sides])
    bind('adapter', ['candidate-lib.txt', 'candidate-witnesses.txt'])
    bind('prior', [f'filter-{group}-{kind}.txt' for group in ('s5','prior','s6w') for kind in ('lib','ast')])
    bind('positions', ['filter-positions.txt'])
    for side in sides:
        bind('alias-'+side, [f'alias-{side}.jsonl', f'filter-alias-{side}.txt'])
        bind('hybrid-'+side, [f'filter-hybrid-{side}.txt'])
        bind('prune-inventory', [f'filter-prune-inventory-{side}.txt', f'prune-{side}/c.jsonl',
                                 f'prune-{side}/cpp.jsonl'])
    bind('alias', ['filter-alias.txt'])
    bind('prune-inventory', ['missing-prune-pairs.json', 'prune-attribution.json'])
    bind('prune', ['filter-c-prune.txt', 'filter-cpp-prune.txt'])
    for s in 'lib ast lang_java lang_cpp lang_c navigation integration prism-review prism-mcp'.split():
        bind(s, [f'unfiltered-{s}.txt'])
    bind('consumers', ['consumers/run.json', 'consumers/consumers.json'], ['consumers'])
    bind('parity', ['parity/inputs.json', 'parity/observers.json', 'parity/summary.json'] +
         [f'parity/{lane}/{name}' for lane in LANES if lane not in TARGETS
          for name in ('parity.json', *ledgers)], ['parity'])
    interventions = ['interventions-'+lang for lang in ('C', 'Cpp', 'Java')]
    consumers = ['s02_scope.cold.dfg-stats', 's02_scope.rebuilt.dfg-stats']
    for side in sides:
        consumers.append(f's02_scope.{side}.dfg-stats')
        for case in ('rf', 'alias'):
            consumers.extend([f'{case}.{side}.dfg-stats', f'{case}.{side}.call-stats'])
    bind('supplemental', [f'arm-fixture/{name}.json' for name in ('base','disabled','dump','identity','inventory')]
         + ['consumers-s7/'+name+suffix for name in consumers for suffix in ('','.log')]
         + [f'{folder}/{name}' for folder in interventions
            for name in ('summary.json','PIN-ledger.json','PIN-ledger.json.owners.jsonl')],
         ['arm-fixture', 'consumers-s7', *interventions])

    observations = ['summary.json', 'executables.json', 'observers.json']
    bind('capture-fixtures', ['captures/l2/fixtures.lock.json'] +
         ['captures/l2/observations/'+name for name in observations] +
         [f'captures/l2/observations/{lane}/capture.json' for lane in fixtures], ['captures/l2'])
    for lane in LANES:
        root = 'captures/'+lane
        bind('capture '+lane, [f'{root}/{name}' for name in observations] +
             [f'{root}/{lane}/{name}' for name in ('capture.json', 'base.stderr', 'candidate.stderr',
                                                   'base/s6-sites.json', 'candidate/s6-sites.json',
                                                   'base/s7-sites.json', 'candidate/s7-sites.json',
                                                   'candidate/census.json')] + [f's7-sites-{lane}.json'], [root])
    bind('trace', [f'traces/{lane}/{name}' for lane in lanes
                   for name in ('trace.json', 'parity.json', 'contributions.jsonl')], ['traces'])
    bind('population', ['population/population.json', 'population/frame.json', 'population/base.jsonl',
                        'population/occurrences.json'] + [f'population/coverage/{lane}.json' for lane in lanes])
    bind('lock', ['lock.sha256', 'sample-lock.json', 'reader-index.sha256', 'reader-custody/index.json'],
         ['reader-custody'])
    bind('check-samples', ['sample-equality.json', 'changed-removals.jsonl'])
    bind('transition', ['transition.json'])
    bind('certify', ['labellability.json', 'strict-proofs.json', 'strict-proofs.sha256', 'certificates-all.json']
         + [f'evidence/{lane}/certificates.json' for lane in lanes])
    bind('replay', [f'evidence/{lane}/{name}' for lane in lanes for name in ('attributions.json','replay.json')]
         + [f'replays/{lane}/{prefix}{name}' for lane in lanes for prefix in ('','disabled-') for name in ledgers]
         + [f'replays/{lane}/{name}' for lane in lanes for name in ('intervention.json','catalogue.json')],
         ['replays'])
    bind('l2', ['l2/ledger.json'] + [f'l2/fixture-ledgers/{lane}/{name}' for lane in fixtures for name in ledgers]
         + [f'l2/goldens/{lane}.edges.jsonl' for lane in fixtures], ['l2'])
    for lane in LANES:
        bind('l3 '+lane, [f'l3-{lane}/{name}' for name in observations] +
             [f'l3-{lane}/{lane}/{name}' for name in ('intervention.json','catalogue.json')], ['l3-'+lane])
    for lane in TARGETS:
        bind('profile '+lane, [f'profile-{lane}.json'])
    bind('wrong-designs', ['wrong-designs.json','s7-wrong-designs.json'])
    bind('python', ['pytest-collected.txt', 'pytest.txt'])
    # fmt, trace-counts and tier report directly to their stage logs.
    return outputs, trees


OUTPUTS, TREES = inventory()


def stage_files(run, logs, stage):
    """Identical ordered expansion for the success hook and final verification."""
    files = [logs/(stage.replace(' ', '-')+'.out')]
    conditional = []
    if stage == 'lib' and (logs/'lib.flake1.out').exists():
        conditional.append(logs/'lib.flake1.out')
    kind, _, lane = stage.partition(' ')
    if kind == 'capture':
        # s6_profile writes this only on the path that stops the campaign.
        require(not (run/f'capture-sites-{lane}.json').exists(), 'failed capture stage output: '+lane)
    if kind == 'l3':
        folder = run/f'l3-{lane}'/lane
        skipped = folder/'comparison-skipped.json'
        equality = [folder/'ledger-equality.json', folder/'disabled-ledger-equality.json']
        if skipped.exists():
            require(not any(p.exists() for p in equality), 'conflicting L3 stage outputs: '+lane)
            conditional.append(skipped)
        else:
            conditional.extend(equality)
    required = [run/name for name in OUTPUTS[stage]]
    # Replay base/candidate directory links point back to the already bound captures.
    extra = {p for root in TREES.get(stage, ()) for p in (run/root).rglob('*') if p.is_file()}
    conditional.extend(sorted(extra.difference(required, conditional)))
    return files + conditional + required, conditional


def digest(path):
    require(path.is_file(), f'missing stage output: {path}')
    h = sha256()
    with path.open('rb') as stream:
        for chunk in iter(lambda: stream.read(1024*1024), b''):
            h.update(chunk)
    return h.hexdigest()


def record_stage(run, stage):
    files, _ = stage_files(run, run.with_name(run.name+'-stages'), stage)
    # Keep shasum -c compatibility. Publish no partial block on a missing result.
    sys.stdout.write(''.join(f'{digest(path)}  {path}\n' for path in files))


def verify_file(path, line):
    value = digest(path)
    require(line == f'{value}  {path}', f'stage output changed: {path}')
    return value


def verified_outputs(run, logs, conditional=None):
    names = [stage.replace(' ','-')+'.out' for stage in STAGES]
    require(len(set(names)) == len(STAGES) == 78, 'non-unique stage logs')
    require((logs/'stages.ok').read_bytes() == ''.join('OK\t'+s+'\n' for s in STAGES).encode(),
            'incomplete or substituted stage receipts')
    files = []
    for stage in STAGES:
        paths, selected = stage_files(run, logs, stage)
        files.extend(paths)
        if conditional is not None and (stage in TREES or stage == 'lib'):
            conditional[stage] = [p.name if p.parent == logs else str(p.relative_to(run)) for p in selected]
    lines = (logs/'stages.sha256').read_bytes().decode().split('\n')
    require(lines.pop() == '' and len(lines) == len(files) == len(set(files)), 'stage output inventory drift')
    return {p:verify_file(p, line) for p,line in zip(files, lines)}


def receipt(run):
    logs = run.with_name(run.name+'-stages')
    durable = Path.home()/'prism-evidence/x-read-818/s7-reviews/impl'/run.name
    require(not any(p.exists() for p in [logs/'DIAGNOSTIC', durable/'DIAGNOSTIC', run/'custody-failed.txt']),
            'diagnostic or failed custody')
    conditional = {}
    hashes = verified_outputs(run, logs, conditional)
    check(run/'pytest.txt', 'python')
    transition = json.loads((run/'transition.json').read_bytes())
    require(hashes[run/'transition.json'] == hashes[run/'sample-equality.json']
            and transition['accepted'] is True and transition['gains'] == {}
            and transition['removals']=={CASE:list(map(list,OWNERS))} and transition['previous'] == carried.PIN
            and transition['current'] == (run/'lock.sha256').read_text().strip(), 'W31 transition')
    carried.check_sample(transition['builtin_carried'], run)
    population = json.loads((run/'population/population.json').read_bytes())
    require(population['product_slice']=='S7' and population['changed']==2 and
            population['fixtures']==134 and population['corpus_lanes']==13, 'S7 population drift')
    entry = dict(base=BASE, candidate=(run/'candidate-head.txt').read_text().strip(),
                 candidate_inputs=hashes[run/'candidate-inputs.txt'], campaign=run.name,
                 g4=dict(authority='adapter', paired_passes=['removals','controls'],
                         smoke_only=['prior','positions','ast'], smoke_checks=['status','selection']),
                 conditional_outputs=conditional,
                 stage_logs=str(logs), receipts={p.name:h for p,h in hashes.items() if p.parent == logs},
                 outputs={str(p.relative_to(run)):h for p,h in hashes.items() if p.parent != logs},
                 transition=hashes[run/'transition.json'], lock=transition['current'])
    completion,route=preview()
    require(json.loads((run/'candidate-completed_slices.json').read_bytes())==completion and
            json.loads((run/'candidate-l2_routes.json').read_bytes())==route,'wrong preview')
    write_completion(run,completion,entry)


def write_completion(run,completion,entry):
    # The full manifest stays with the campaign. The allocation document
    # carries its digest and the individual stage log hashes, as for S6w.
    from corpus_manifest import write_new
    full=run/'admission_s7.json'
    write_new(full,dict(admission_s7=entry))
    summary={k:v for k,v in entry.items() if k not in ('outputs','conditional_outputs')}
    completion=dict(completion,admission_s7=dict(summary,receipt_sha256=digest(full)))
    completion['description']=completion['description'].replace(
        'and 1 S6 REDs admitted; 1 future slice RED (S7 1) and 4 decision-20 deferrals.',
        '1 S6 and 1 S7 REDs admitted. Decisions 20 and 39 retain four reference rows in main state.'
    ) + ' S7 uses decisions 39 and 40. See admission_s7 for the fresh receipt.'
    with (run/'admitted-completed_slices.json').open('x') as out:
        json.dump(completion, out, indent=2)
        out.write('\n')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('run', type=Path)
    parser.add_argument('--record', choices=STAGES)
    args = parser.parse_args()
    if args.record:
        record_stage(args.run, args.record)
    else:
        receipt(args.run)
