"""Opt-in parent timers and per-process file receipts for current and historical tools."""
from contextlib import ExitStack
from functools import wraps
import json
import os
from pathlib import Path
from time import monotonic
from unittest.mock import patch

import frame_labeller
import oracle_cache as oc


def persist(row):
    root = Path(os.environ['FOLD4E_EVENTS'])
    with (root/f'{os.getpid()}.jsonl').open('a') as sink:
        print(json.dumps(row, separators=(',', ':')), file=sink)


class ProfileCache(oc.OracleCache):
    def inspect(self, lane, file, coverage, classify, row):
        record = dict(kind='ordinary', stage=os.environ['FOLD4E_STAGE'], lane=lane['lane'],
                      mode='labels' if classify else 'geometry', path=file['path'],
                      size=(Path(lane['root'])/file['path']).stat().st_size)
        original = frame_labeller.inspect
        project = oc.projected

        def projected(req):
            payload, reusable = project(req)
            record['projected_cacheable'] = reusable
            return payload, reusable

        def inspect(*args, cache_audit, **kwargs):
            try:
                result = original(*args, cache_audit=cache_audit, **kwargs)
            except (KeyError, ValueError, OSError) as error:
                record['exception'] = type(error).__name__
                raise
            finally:
                record['audit'] = cache_audit
            record.update(nonvariable_refusal=result.get('nonvariable_refusal'),
                          returncode=result.get('returncode'),
                          constant_returncodes=[a['returncode'] for a in result.get('constant_attempts', ())])
            return result

        with patch.object(frame_labeller, 'inspect', inspect), patch.object(oc, 'projected', projected):
            payload, state = super().inspect(lane, file, coverage, classify, row)
        record.update(event=state, status=payload['status'], reason=payload.get('reason'))
        if state == 'misses':
            req = oc.request(lane, file, coverage, classify, row)
            record['key_none'] = self.key(req, reusable=True) is None
            if os.environ.get('FOLD4E_HISTORICAL') and any(record.get('constant_returncodes', [])):
                record['constant_diagnostics'] = payload['constant_diagnostics']
        persist(record)
        return payload, state

    def verify_selected(self, selected, lanes, coverage, pin, count):
        # The original verifier calls count(reference), optionally projected(reference),
        # then projected(inspection), then count(inspection). Interpose only for timing.
        ordinary_count = self.count
        read = self.lookup
        project = oc.projected
        part = None
        def lookup(key, req):
            start = monotonic()
            entry = read(key, req)
            elapsed = monotonic() - start
            persist(dict(kind='reference-read', stage='certify', lane=req['lane']['lane'],
                         path=req['file']['path'], mode='labels' if req['classify'] else 'geometry',
                         hit=entry is not None, seconds=elapsed))
            return entry
        def mark(phase, event):
            nonlocal part
            if phase.startswith('fresh-reference'):
                part = 'reference' if event == 'misses' else 'inspection'
            return ordinary_count(phase, event)
        def measure(req):
            nonlocal part
            assert part in ('reference', 'inspection')
            start = monotonic()
            result = project(req)
            elapsed = monotonic() - start
            file = req['file']['path']
            persist(dict(kind='fresh', stage='certify', part=part, lane=req['lane']['lane'], path=file,
                         mode='labels' if req['classify'] else 'geometry',
                         size=(Path(req['lane']['root'])/file).stat().st_size, seconds=elapsed))
            part = 'inspection' if part == 'reference' else None
            return result
        start = monotonic()
        with patch.object(self, 'count', mark), patch.object(self, 'lookup', lookup), patch.object(oc, 'projected', measure):
            super().verify_selected(selected, lanes, coverage, pin, count)
        persist(dict(kind='timer', name='fresh total', seconds=monotonic()-start))


def certify_timers(tool, stack: ExitStack):
    for name in ('check_digest', 'validate_rows', 'sampling', 'authority', 'streamed_digest',
                 'l1_evidence', 'emit_certificate'):
        original = getattr(tool, name)
        def wrap(fn, label):
            @wraps(fn)
            def timed(*args, **kwargs):
                start = monotonic()
                result = fn(*args, **kwargs)
                persist(dict(kind='timer', name=label, seconds=monotonic()-start))
                return result
            return timed
        stack.enter_context(patch.object(tool, name, wrap(original, name)))
    original_rows = tool.ledger_rows
    def measured_rows(*args):
        rows = iter(original_rows(*args))
        total = 0
        while True:
            start = monotonic()
            try:
                row = next(rows)
            except StopIteration:
                break
            total += monotonic() - start
            yield row
        persist(dict(kind='timer', name='ledger row construction', seconds=total))
    stack.enter_context(patch.object(tool, 'ledger_rows', measured_rows))
