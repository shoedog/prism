"""Diagnostic one-lane lock/certify profile. The lock lives in an anonymous file."""
import argparse
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager, ExitStack
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import resource
import subprocess
import sys
import tempfile
from threading import Event
import time
from oracle_pool import positive_jobs
from oracle_cache import CacheError, DEFAULT_FRESH_SAMPLE

HERE = Path(__file__).resolve().parent


def snapshot_overlay(source, directory):
    for p in [*HERE.glob('truth*'), HERE/'policy_context.py', source.resolve().with_name('fixture_oracle.py'), HERE/'rule_families.json']:
        if p.is_file(): (directory/p.name).symlink_to(p)
    (directory/'certify_families.py').symlink_to(source.resolve())
    (directory/'frame_labeller.py').symlink_to(source.resolve().with_name('frame_labeller.py'))


def snapshot_tool(directory):
    """Load both saved modules, with the unchanged rule/truth files as neighbors."""
    def load(name):
        spec = importlib.util.spec_from_file_location('fold3_' + name, directory/(name+'.py'))
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        return module

    module = load('certify_families')
    module.frame_labeller = load('frame_labeller')
    return module


@contextmanager
def phase(name, *, cache=None, category=None):
    start = time.monotonic()
    before = dict(cache.counts.get(category, {})) if cache else {}
    yield
    unit = 1024**2 if sys.platform == 'darwin' else 1024
    counts = {k:cache.counts.get(category, {}).get(k, 0)-before.get(k, 0)
              for k in ('hits','misses')} if cache else {}
    print(json.dumps(dict(phase=name, seconds=round(time.monotonic()-start, 3),
        **counts,
        process_peak_MiB=round(resource.getrusage(resource.RUSAGE_SELF).ru_maxrss/unit, 1),
        child_peak_MiB=round(resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss/unit, 1))), flush=True)


def run(a, tool, scratch, resources):
    from stream_json import array_items
    from occurrence_store import spool_rows, wire_lock
    cache = tool.oracle_cache.OracleCache(a.oracle_cache) if a.oracle_cache else None
    inspect_files = tool.oracle
    def timed_oracle(rows, lanes, coverage, classify, *, jobs=1, cache=None):
        name = 'labels' if classify else 'geometry'
        if a.previous:
            with phase(name):
                return inspect_files(rows, lanes, coverage, classify)
        def consume():
            with phase(name+' including per-file consumers', cache=cache, category=name):
                yield from inspect_files(rows, lanes, coverage, classify, jobs=jobs, cache=cache)
        return consume()
    tool.oracle = timed_oracle
    root = a.population
    with phase('frame/coverage and baseline input'):
        lanes = [l for l in json.loads((root/'frame.json').read_text())['lanes'] if l['lane']==a.lane]
        if len(lanes) != 1: raise ValueError('expected one matching lane')
        coverage = {a.lane:json.loads((root/'coverage'/(a.lane+'.json')).read_text())}
        tool.verify_lane(lanes[0])
        tool.verify_coverage(lanes[0], coverage[a.lane])
        with (root/'base.jsonl').open() as stream:
            base = [f for f in map(json.loads, stream) if f['lane']==a.lane]
        expected = {f['path'] for f in lanes[0]['files']}
        if len(expected)!=len(base) or expected!={f['path'] for f in base}: raise ValueError('incomplete lane')
    if a.stage == 'lock':
        with phase('filter population to one lane'):
            filtered = (r for r in array_items(root/'occurrences.json') if r['key']['lane']==a.lane)
            rows = list(filtered) if a.previous else resources.enter_context(spool_rows(filtered))
        with phase('lock baseline binding'):
            binding = tool.bind_base(rows, base)
        with phase('lock geometry and ranking'):
            if a.previous:
                lock = tool.prepare(rows, lanes, coverage, 818)
                lock['baseline_binding'] = binding
                lock = tool.select(lock)
            else:
                lock = tool.prepare(rows, lanes, coverage, 818, baseline_binding=binding, jobs=a.jobs,
                                    cache=cache, oracle_identity=cache.identity if cache else tool.oracle_cache.identity())
        with phase('encode anonymous lock'):
            json.dump(wire_lock(lock), scratch, sort_keys=True, indent=2)
            scratch.flush()
        print(json.dumps(dict(rows=len(rows), groups=len(lock['groups']), custody=lock['sha256'])), flush=True)
    else:
        with phase('decode anonymous lock'):
            if a.previous: lock = json.load(scratch)
            else:
                from sample_lock_guard import spooled_lock
                lock = resources.enter_context(spooled_lock(scratch))
        with phase('certify baseline binding'):
            if tool.bind_base(lock['rows'], base)!=lock['baseline_binding']: raise ValueError('baseline drift')
        with phase('certify, including ledger encoding'), open(os.devnull,'w') as sink:
            if a.previous:
                result = tool.certify(lock, lanes, coverage, a.custody)
                json.dump(result, sink, sort_keys=True, indent=2)
            else:
                try:
                    result = tool.certify(lock, lanes, coverage, a.custody, stream=sink, jobs=a.jobs,
                                          cache=cache, fresh_sample=a.fresh_sample)
                except CacheError:
                    print(json.dumps(dict(phase='cache', counts=cache.counts, fresh_sample=cache.fresh)), flush=True)
                    raise
        print(json.dumps(dict(accepted=result['accepted'], groups=len(result['groups']))), flush=True)
    if cache:
        print(json.dumps(dict(phase='cache', counts=cache.counts, fresh_sample=cache.fresh)), flush=True)


def descendant_rss_kib(pid, ps_output):
    children = defaultdict(list)
    for line in ps_output.splitlines():
        child, parent, rss = map(int, line.split())
        children[parent].append((child, rss))
    total = 0
    pending = [pid]
    while pending:
        for child, rss in children[pending.pop()]:
            total += rss
            pending.append(child)
    return total


def sample_children(pid, done):
    # ps is a child of the launcher, outside the measured stage's subtree.
    peak = 0
    samples = 0
    while True:
        table = subprocess.check_output(['ps', '-axo', 'pid=,ppid=,rss='], text=True)
        peak = max(peak, descendant_rss_kib(pid, table))
        samples += 1
        if done.wait(0.2):
            return dict(sampled_children_peak_MiB=round(peak / 1024, 1), rss_samples=samples)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--population', required=True, type=Path)
    p.add_argument('--lane', required=True)
    p.add_argument('--jobs', type=positive_jobs, default=1)
    p.add_argument('--oracle-cache', type=Path)
    p.add_argument('--fresh-sample', type=int, default=DEFAULT_FRESH_SAMPLE)
    p.add_argument('--previous', type=Path, help='pre-fold-4 certify_families.py with sibling frame_labeller.py')
    p.add_argument('--stage', choices=['lock','certify'], help=argparse.SUPPRESS)
    p.add_argument('--fd', type=int, help=argparse.SUPPRESS)
    p.add_argument('--custody', help=argparse.SUPPRESS)
    a = p.parse_args()
    if a.previous and a.jobs != 1:
        p.error('the pre-fold-4 snapshot supports only --jobs 1')
    if a.previous and a.oracle_cache:
        p.error('--oracle-cache requires the current profiler target')
    if a.fresh_sample < 0:
        p.error('--fresh-sample must be nonnegative')
    if a.stage:
        with os.fdopen(a.fd, 'r+') as scratch:
            if a.previous:
                # Stable import paths in both workers are required by historical authority().
                sys.path.insert(0, os.environ['XREAD_PROFILE_OVERLAY'])
                tool = snapshot_tool(Path(os.environ['XREAD_PROFILE_OVERLAY']))
            else:
                import certify_families as tool
            with phase(a.stage+' total'), ExitStack() as resources:
                run(a, tool, scratch, resources)
        return
    with tempfile.TemporaryFile('w+') as scratch, tempfile.TemporaryDirectory() as tmp:
        if a.previous: snapshot_overlay(a.previous, Path(tmp))
        source = a.previous or HERE/'certify_families.py'
        print(json.dumps(dict(lane=a.lane, jobs=a.jobs, tool=str(source),
            sha256=hashlib.sha256(source.read_bytes()).hexdigest(),
            child_peak_scope='RUSAGE_CHILDREN.ru_maxrss for waited-for children, including descendant usage propagated by wait',
            sampled_children_scope='peak sampled sum of RSS for live descendants of the stage process')), flush=True)
        env = dict(os.environ)
        if a.previous:
            env['XREAD_PROFILE_OVERLAY'] = tmp
        args = [sys.executable, __file__, *sys.argv[1:], '--fd', str(scratch.fileno())]
        for stage in ('lock','certify'):
            cmd = args + ['--stage', stage]
            if stage=='certify': cmd += ['--custody', custody]
            with subprocess.Popen(cmd, env=env, pass_fds=(scratch.fileno(),), stdout=subprocess.PIPE, text=True) as process, ThreadPoolExecutor(1) as sampler:
                done = Event()
                samples = sampler.submit(sample_children, process.pid, done)
                try:
                    for line in process.stdout:
                        event = json.loads(line)
                        print(json.dumps(dict(event, jobs=a.jobs, stage=stage)), flush=True)
                        if 'custody' in event: custody = event['custody']
                    if process.wait(): raise SystemExit(f'{stage} profile failed')
                finally:
                    done.set()
                print(json.dumps(dict(samples.result(), stage=stage, jobs=a.jobs)), flush=True)
            scratch.seek(0)


if __name__ == '__main__':
    main()
