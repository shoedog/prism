"""Profile the full lock/certify CLI with its real spool, encoding and output paths."""
from concurrent.futures import ThreadPoolExecutor
from collections import Counter
from contextlib import ExitStack
import json
import os
from pathlib import Path
import subprocess
import sys
from threading import Event
from time import monotonic
from unittest.mock import patch

from profile_certify import descendant_rss_kib


def cli_stage():
    import certify_families as tool
    from profile_events import ProfileCache, certify_timers, persist
    stage = sys.argv[2]
    os.environ['FOLD4E_STAGE'] = stage
    sys.argv = [tool.__file__, *sys.argv[2:]]
    with ExitStack() as stack:
        stack.enter_context(patch.object(tool.oracle_cache, 'OracleCache', ProfileCache))
        if stage == 'certify':
            certify_timers(tool, stack)
            emit = tool.emit_certificate
            def capture(*args, **kwargs):
                result = emit(*args, **kwargs)
                persist(dict(kind='certificate', accepted=result['accepted'], groups=len(result['groups'])))
                return result
            stack.enter_context(patch.object(tool, 'emit_certificate', capture))
        tool.main()


def stage_details(directory):
    totals = {}
    summary = {}
    for path in directory.glob('*.jsonl'):
        with path.open() as stream:
            for line in stream:
                row = json.loads(line)
                if row['kind'] == 'ordinary':
                    total = totals.setdefault(row['mode'], Counter())
                    total[row['event']] += 1
                    total[row['event']+'_bytes'] += row['size']
                if row['kind'] == 'certificate':
                    assert not summary
                    summary = row
    return totals, summary


def sample(pid, done):
    peaks = dict(parent=0, descendants=0, tree=0)
    count = 0
    while True:
        ps = subprocess.check_output(['ps','-axo','pid=,ppid=,rss='], text=True)
        parent = next((int(r.split()[2]) for r in ps.splitlines() if int(r.split()[0]) == pid), None)
        if parent is not None:
            children = descendant_rss_kib(pid, ps)
            for key, v in [('parent',parent), ('descendants',children), ('tree',parent+children)]:
                peaks[key] = max(peaks[key], v)
            count += 1
        if done.wait(.2):
            assert count and peaks['tree'] > 0
            return dict(samples=count, **{k+'_peak_MiB':v/1024 for k,v in peaks.items()})


def main():
    root, population, jobs = sys.argv[1:]
    root, population = Path(root), Path(population)
    cache = root/'cache'
    assert not cache.exists()
    for state in ('cold','warm'):
        dest = root/state
        dest.mkdir()
        for stage in ('lock','certify'):
            out = dest/(stage+'.json')
            events = dest/(stage+'-events')
            events.mkdir()
            args = [sys.executable, __file__, '--cli', stage, '--frame', str(population/'frame.json'),
                    '--coverage', str(population/'coverage'), '--base', str(population/'base.jsonl'),
                    '--jobs', jobs, '--oracle-cache', str(cache), '--out', str(out)]
            if stage == 'lock':
                args.extend(['--candidate', str(population/'occurrences.json')])
            else:
                args.extend(['--samples', str(dest/'lock.json'), '--lock-sha256', pin, '--fresh-sample', '16'])
            start = monotonic()
            with (dest/(stage+'.stderr')).open('x') as err, (dest/(stage+'.stdout')).open('x') as log:
                env = dict(os.environ, FOLD4E_EVENTS=str(events))
                with subprocess.Popen(args, env=env, stdout=log, stderr=err) as proc, ThreadPoolExecutor(1) as pool:
                    done = Event()
                    sampler = pool.submit(sample, proc.pid, done)
                    try:
                        rc = proc.wait()
                    finally:
                        done.set()
                    resources = sampler.result()
            stats = dict(stage=stage, state=state, jobs=int(jobs), seconds=monotonic()-start, exit=rc, **resources)
            totals, certificate = stage_details(events)
            stats.update(cache=totals, certificate=certificate, within_tree_budget=resources['tree_peak_MiB'] < 12*1024)
            (dest/(stage+'-timing.json')).write_text(json.dumps(stats)+'\n')
            print(json.dumps(stats), flush=True)
            rejected = stage == 'certify' and certificate.get('accepted') is False and rc == 1
            if rc and not rejected:
                raise SystemExit(f'{state} {stage} returned {rc}; inspect {dest}')
            event = json.loads((dest/(stage+'.stdout')).read_bytes())
            assert out.stat().st_size and event['stage'] == stage
            for mode, counts in totals.items():
                assert event['counts'][mode] == {k:counts[k] for k in ('hits', 'misses')}
            if stage == 'lock':
                pin = event['lock_sha256']
                (dest/'custody').write_text(pin+'\n')
                if state == 'warm':
                    assert (root/'cold/custody').read_text().strip() == pin
            else:
                assert event['lock_sha256'] == pin and event['fresh_sample']['verdict'] == 'pass'
                assert len(event['fresh_sample']['files']) == 16


if __name__ == '__main__':
    if sys.argv[1] == '--cli':
        cli_stage()
    else:
        main()
