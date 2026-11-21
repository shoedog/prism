"""Check fold 7's complete after multiset against S1m's before multiset.

The strict same-campaign check-samples still records every moved ID. This is a
different check for a new slice, including its expected new sampling family.
"""
import argparse
from collections import Counter
import json
from pathlib import Path
import sqlite3
import tempfile

from compare_layers import encoded, read, require
from corpus_manifest import configuration, digest, write_new
from sample_lock_guard import check_digest, spooled_lock
from stream_json import events


def comparison_header(path):
    header = {}
    for field, kind, value in events(path):
        if field == 'moved' and kind == 'item':
            require(value['before'] is None or value['after'] is None,
                    'same occurrence changed eligibility across slices')
        elif kind == 'value':
            header[field] = value
        elif field == 'errors' and kind == 'item':
            header.setdefault(field, []).append(value)
    return header


def fixture_configs(lane, capture):
    # Both campaigns isolate a byte-identical fixture in a single-file include directory.
    lang, case = lane.split('/')
    require(lang in ('c', 'cpp', 'java') and Path(case).name == case, 'invalid fixture lane')
    language = {'c':'C', 'cpp':'Cpp', 'java':'Java'}[lang]
    require(capture.parts[-3:] == ('observations', lang, case), 'unbound fixture capture')
    current_root = capture.parents[2] / 'sources' / lane
    prior_root = Path('/private/tmp/xread-s1a/fold2/captures/l2/sources') / lane
    def key(root):
        config = configuration(lane, root, language)
        require(config['includes'] == [str(root)], 'unexpected fixture include roots')
        return digest(config)
    return key(current_root), key(prior_root)


def reconcile(previous, current, population, comparison, prior_sha, new_sha, out):
    require(comparison['reference_sha256'] == prior_sha and comparison['candidate_sha256'] == new_sha,
            'comparison custody')
    require(comparison['accepted'] is False and 'population differs' in comparison['errors'],
            'expected distinct product-slice populations')
    counts = Counter()
    with tempfile.TemporaryDirectory(dir=out.parent) as tmp, sqlite3.connect(str(Path(tmp)/'spans.db')) as db:
        db.execute('create table spans (k text primary key, n integer) without rowid')
        def add(key, delta):
            db.execute('insert into spans values(?,?) on conflict(k) do update set n=n+excluded.n',
                       (encoded(key),delta))
        with previous.open() as f, spooled_lock(f) as lock:
            check_digest(lock, prior_sha)
            for r in lock['rows']:
                if r['after']:
                    add([r['key'],r['after']],1)
                    counts['prior_after'] += 1
        del lock
        mapping = {}
        configs = {}
        for lane, item in population['lanes'].items():
            capture = Path(item['capture'])
            if '/' in lane:
                configs[lane] = fixture_configs(lane, capture)
            receipt = read(capture/'base/native-census.json')
            mapping[lane] = receipt['common_key'], receipt['native_key']
        with current.open() as f, spooled_lock(f) as lock:
            check_digest(lock,new_sha)
            for r in lock['rows']:
                k = dict(r['key'])
                common,native = mapping[k['lane']]
                require(k['census_digest']==common and r['before'], 'unbound owner or incremental gain')
                k['census_digest'] = native
                if k['lane'] in configs:
                    present, historical = configs[k['lane']]
                    require(k['config'] == present, 'unbound fixture configuration')
                    k['config'] = historical
                add([k,r['before']],-1)
                counts['current_before'] += 1
                if r['after'] != r['before']:
                    require(r['after'] is None and r['family']=='c-pure-macro' and k['language']=='C'
                            and r['census_incomplete'] is False, 'foreign incremental change')
                    counts['macro_removals'] += 1
        mismatch = db.execute('select count(*) from spans where n!=0').fetchone()[0]
        receipt = dict(counts=counts, unmatched=mismatch, reference_sha256=prior_sha,
                       sha256=new_sha, lanes=len(mapping), accepted=mismatch==0 and counts['macro_removals']>0)
        if mismatch:
            with out.with_suffix('.unmatched.jsonl').open('x') as f:
                for key,n in db.execute('select k,n from spans where n!=0 order by k'):
                    f.write(json.dumps([json.loads(key),n])+'\n')
        write_new(out,receipt)
        require(receipt['accepted'], 'fold 7 after / S1m before mismatch')


if __name__ == '__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    for field in ('previous','current','population','comparison','out'):
        parser.add_argument('--'+field,type=Path,required=True)
    for field in ('prior-sha','new-sha'):
        parser.add_argument('--'+field,required=True)
    a=parser.parse_args()
    reconcile(a.previous,a.current,read(a.population),comparison_header(a.comparison),a.prior_sha,a.new_sha,a.out)
