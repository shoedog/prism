"""Canonical custody and same-ID evidence repair checks, one large lock at a time."""
import gc
import hashlib
import json
from contextlib import contextmanager
from pathlib import Path
from corpus_manifest import digest, write_new
from stream_json import Reader
from occurrence_store import Occurrences, wire_lock
from tempfile import TemporaryFile


def streamed_digest(value):
    h = hashlib.sha256()
    for chunk in json.JSONEncoder(sort_keys=True, separators=(',', ':')).iterencode(value):
        h.update(chunk.encode())
    return h.hexdigest()


def read_lock(path):
    with Path(path).open() as stream:
        return read_lock_stream(stream)


@contextmanager
def spooled_lock(stream):
    with TemporaryFile('w+b') as spool:
        yield read_lock_stream(stream, row_loader=lambda rows: Occurrences(rows, spool))


def read_lock_stream(stream, *, row_loader=list):
    lock = {}
    reader = Reader(stream, share_keys=True)
    for key in reader.keys():
        if key in lock:
            raise ValueError('duplicate lock field')
        if key == 'rows':
            lock[key] = row_loader(reader.items())
        elif key == 'eligibility':
            entries = lock[key] = {}
            for ident in reader.keys():
                if ident in entries:
                    raise ValueError('duplicate eligibility ID')
                entries[ident] = reader.value()
        else:
            lock[key] = reader.value()
    reader.finish()
    return lock


def check_digest(lock, expected):
    if not expected or lock.get('sha256') != expected:
        raise ValueError('externally recorded lock sha256 mismatch or absent')
    if streamed_digest(wire_lock({k: v for k, v in lock.items() if k != 'sha256'})) != expected:
        raise ValueError('canonical lock/custody digest mismatch')


def read_bound(path, expected=None):
    lock = read_lock(path)
    check_digest(lock, lock['sha256'] if expected is None else expected)
    return lock


def custody(samples, out):
    lock = read_bound(samples)
    # Exclusive creation: independently preserved fold2 custody is never replaced.
    with Path(out).open('x') as stream: stream.write(lock['sha256'] + '\n')
    print(lock['sha256'])


def projection(lock):
    # Authority changes are the purpose of this repair. Everything influencing
    # population/eligibility/ranking must remain equal, including frozen rows.
    fixed = {k: v for k, v in lock.items() if k not in ('rows', 'eligibility', 'groups', 'authority', 'oracle_identity', 'sha256')}
    groups = {}
    for g in lock['groups']:
        key = json.dumps(g['stratum'])
        if key in groups or len(set(g['sample'])) != len(g['sample']):
            raise ValueError('duplicate stratum or selected ID')
        groups[key] = dict(g, sample=sorted(g['sample']))
    return dict(fixed=fixed, population=streamed_digest(lock['rows']),
                eligibility=lock['eligibility'], groups=groups, sha256=lock['sha256'])


def compare(reference, candidate, reference_sha256, out):
    old = read_bound(reference, reference_sha256)
    prior = projection(old)
    del old
    gc.collect()
    new = read_bound(candidate)
    current = projection(new)
    errors = []
    for name in ('fixed', 'population', 'groups'):
        if prior[name] != current[name]: errors.append(name + ' differs')
    moved = []
    for ident in sorted(prior['eligibility'].keys() | current['eligibility'].keys()):
        before, after = prior['eligibility'].get(ident), current['eligibility'].get(ident)
        if before != after:
            moved.append(dict(id=ident, before=before, after=after))
    if moved:
        by_id = {r['id']: r for r in moved}
        for row in new['rows']:
            ident = digest({k: row[k] for k in ('key', 'before', 'after')})
            if ident in by_id:
                by_id[ident]['occurrence'] = {k: row[k] for k in ('key', 'before', 'after')}
        errors.append('eligibility moved; explain every listed ID and STOP')
    result = dict(accepted=not errors, reference_sha256=prior['sha256'],
        candidate_sha256=current['sha256'], errors=errors, moved=moved,
        groups=len(current['groups']), selected=sum(len(g['sample']) for g in current['groups'].values()),
        population_sha256=current['population'], sample_id_sets_equal=
        {k:g['sample'] for k,g in prior['groups'].items()}=={k:g['sample'] for k,g in current['groups'].items()})
    write_new(out, result)
    if errors: raise ValueError('; '.join(errors))
    return result
