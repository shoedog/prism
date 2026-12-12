"""The only admitted builtin records are S6 attempt-04's two W31 contributions."""
from collections import Counter
import json
from pathlib import Path

from compare_layers import encoded, require
from corpus_manifest import sha
from s3a_samples import fixture_config

LANE = 'cpp/w31_reference_to_array'
PIN = '58055d6ae208dc8d311611918407e11db6707873360fc3268a73ca2774f7e62c'
HISTORY = Path('/private/tmp/xread-s6/attempt-04')


def reference():
    raw = Path(__file__).with_name('w31.jsonl').read_bytes()
    require(sha(raw) == 'b83654a7e3956d958eba834155e09763328acf57196ecccc9f1068b547c322be',
            'S6 W31 disclosure changed')
    rows = [json.loads(line) for line in raw.splitlines()]
    require(len(rows) == 2 and all(r['lock'] == PIN for r in rows), 'wrong S6 draw')
    return rows


def is_builtin(row):
    return (row['candidate_trace']['rule'] == 'builtin-recovery'
            or row['emitter'] == 'cpp.builtin-declarator')


def member(row):
    trace = row['candidate_trace']
    require(row['census_incomplete'] is False and row['before'] == row['after'] and row['product'] == 'PIN'
            and row['family'] == 'cpp-value' and row['lexical_owner'] == row['key']['owner']
            and row['emitter'] == 'cpp.builtin-declarator' and row['capture'] == trace['baseline_id']['capture']
            and trace['rule'] == 'builtin-recovery' and type(trace['version']) is int and trace['version'] == 1
            and trace['disposition'] == 'binding-write' and trace['macro_calls'] == []
            and dict(trace['span'], duplicate=0) == row['before'], 'invalid carried W31 contribution')
    return dict(key=row['key'], after=row['after'], contribution=trace['baseline_id'])


def check_population(lane, rows):
    actual = [member(row) for row in rows if is_builtin(row)]
    if lane != LANE:
        require(not actual, 'unexpected builtin outside W31: '+lane)
        return
    # Validate the attempt-specific include directory separately at sample time.
    def signature(r):
        return encoded([dict(r['key'], config=None), r['after'], r['contribution']])
    require(Counter(map(signature, actual)) == Counter(map(signature, reference())),
            'missing, duplicate or changed W31 member')


def check_sample(carried, campaign):
    def signature(r, directory):
        key = dict(r['key'])
        require(key.pop('config') == fixture_config(LANE, directory, 'Cpp'), 'W31 include root drift')
        return encoded([key, r['after'], r['contribution'], r['eligibility']])
    expected = sorted(signature(r, HISTORY) for r in reference())
    require(sorted(signature(r, campaign) for r in carried) == expected, 'W31 sample drift')
    return dict(previous=PIN, gains={}, builtin_carried=carried)
