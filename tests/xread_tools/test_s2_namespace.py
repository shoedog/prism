"""S2 repair round 1. All clang inputs are standalone synthetic translation units."""
import json
import subprocess
from pathlib import Path

import pytest
from test_s0e import fixture
from truth_cindex import annotated_tokens
from truth_nonvariable import supplement
from verdict import decision, load_policy, policy_key


CPP = """namespace std { int x; struct Tag {}; }
namespace a { namespace b { constexpr int x = 1; } }
template<class T> int slot = 0;
template<int I> int value = I;
struct S { static int x; };
using Alias = S;
enum class E { y };
#define NS std
#define ID(x) x
int i = std /* trivia */ ::x;
int j = a::b::x;
int k = ::std::x;
int l = slot<std::Tag>;
int v = value<a::b::x>;
int s = S::x;
int t = Alias::x;
E e = E::y;
template<class T> int f() { return T::x; }
int m = NS::x;
int n = ID(std)::x;
using namespace std;
namespace alias = std;
"""


@pytest.fixture(scope='module')
def cpp(tmp_path_factory):
    lab, lane, file, coverage = fixture(tmp_path_factory.mktemp('qualifier'), '.cc', CPP)
    geometry = lab.inspect(lane, file, coverage, False)
    result = lab.inspect(lane, file, coverage, True)
    assert geometry['mapped'] == result['mapped'] and result['status'] == 'valid'
    root = Path(lane['root'])
    path = root / file['path']
    tu = Path(coverage['files'][0]['label_tu'])
    argv = result['argv']
    raw = json.loads(subprocess.check_output(argv, cwd=root))
    # Exercise the token oracle independently at interior bytes which a particular
    # clang JSON version may omit from campaign geometry.
    rows, _ = annotated_tokens(path, tu, argv, root, coverage['compiler'], len(CPP))
    spans = [(r['start'], r['end']) for r in rows]
    labels, _ = supplement(CPP.encode(), path, tu, argv, root, coverage['compiler'],
                           raw, spans, [])
    return result, labels, rows


@pytest.mark.parametrize('needle,name', [
    ('std /* trivia */', 'std'), ('a::b::x;', 'a'), ('b::x;', 'b'),
    ('std::x;', 'std'), ('std::Tag>', 'std'), ('a::b::x>', 'a'), ('b::x>', 'b'),
])
def test_namespace_proof_at_exact_original_token(cpp, needle, name):
    result, labels, _ = cpp
    start = CPP.index(needle)
    span = (start, start + len(name))
    hits = [h for h in labels if (h['start'], h['end']) == span]
    assert len(hits) == 1
    h = hits[0]
    assert (h['label'], h['role'], h['text']) == ('NONVAR', 'other-name', name)
    assert h['basis'] == 'clang:namespace-qualifier'
    assert h['evidence']['cursor_kind'] == 'NamespaceRef'
    assert h['evidence']['reference_kind'] == 'Namespace'
    assert decision(load_policy(), policy_key(h['label'], h['role'])) == 'must-not-define'
    mapped = span in result['mapped']
    assert [o['basis'] for o in result['labels'] if o['start'] == start] == ([h['basis']] if mapped else [])
    if needle in ('std /* trivia */', 'a::b::x;'):
        assert mapped


@pytest.mark.parametrize('needle,kind', [
    ('S::x', 'TypeRef'), ('Alias::x', 'TypeRef'), ('E::y', 'TypeRef'), ('T::x', 'TypeRef'),
    ('NS::x', 'macro expansion'), ('std)::x', 'NamespaceRef'),
    ('std;\nnamespace alias', 'NamespaceRef'), ('std;\n\n', 'NamespaceRef'),
])
def test_only_namespace_qualifiers_gain_evidence(cpp, needle, kind):
    result, labels, rows = cpp
    start = (CPP + '\n').index(needle)
    token = next(r for r in rows if r['start'] == start)
    assert token['cursor_kind'] == kind
    if needle in ('NS::x', 'std)::x'):
        assert token['macro']
    for evidence in (result['labels'], labels):
        assert [h['label'] for h in evidence if h['start'] == start] == (
            ['NONVAR_TYPE'] if kind == 'TypeRef' else [])


def test_checkpoint_replay_only_requested_ids(tmp_path, monkeypatch):
    """Replay one locked removal, alongside an unrequested removal and a mandatory gain."""
    import hashlib
    import sys
    import certify_families as c
    from corpus_manifest import digest
    from s2 import relabel_refusals as repair

    src = ('namespace a { namespace b { constexpr int x=1; } }\n'
           'template<int I> struct Wrap {}; using U = Wrap<a::b::x>;\n'
           'int v=a::b::x;')
    _, lane, file, cov = fixture(tmp_path, '.cc', src)
    key = dict(lane='test', path=file['path'], sha256=file['sha256'], config=digest(file['config']),
               grammar='g', language='Cpp', census_scope='test', census_digest=['a', 'b'],
               owner=['translation_unit', 0, len(src), None])

    def occurrence(needle, family):
        at = src.index(needle)
        span = dict(start=at, end=at+1, line=src.count('\n', 0, at)+1, path=src[at], duplicate=0)
        gain = family == 'declaration'
        return dict(key=key, before=None if gain else span, after=span if gain else None, family=family,
                    version=1, premise=c.RULES[family]['premise'], product='Resolved', census_incomplete=False)

    target = occurrence('a::b::x>', 'cpp-value')
    rows = [target, occurrence('a::b::x;', 'cpp-value'), occurrence('v=a', 'declaration')]
    coverage = {'test': cov}
    ident = c.identity(target)
    lock = c.prepare(rows, [lane], coverage, 818, oracle_identity='prior')
    assert set(lock['groups'][0]['sample']) == {ident, c.identity(rows[1])}
    manifest = [dict(certificate_id=ident, sample_id=lock['sha256'], lane='test', path=file['path'],
                     config=key['config'], token=target['before'])]
    # Substitute the synthetic manifest's set pin only in this test.
    monkeypatch.setattr(repair, 'REFUSED_IDS_SHA256', hashlib.sha256(ident.encode()).hexdigest())
    for invalid in ([], manifest*2, [dict(manifest[0], certificate_id=c.identity(rows[1]))],
                    [dict(manifest[0], token=rows[1]['before'])], [dict(manifest[0], sample_id='other')]):
        with pytest.raises(ValueError):
            repair.targets(lock, invalid)
    with pytest.raises(ValueError, match='frame or coverage'):
        repair.relabel(lock, manifest, [lane], {}, None)

    population = tmp_path / 'population'
    (population / 'coverage').mkdir(parents=True)
    for path, data in ((population/'frame.json', {'lanes': [lane]}), (population/'coverage/test.json', cov),
                       (tmp_path/'ids.json', manifest), (tmp_path/'sample-lock.json', lock)):
        path.write_text(json.dumps(data))
    out = tmp_path/'receipt.json'
    monkeypatch.setattr(sys, 'argv', ['relabel_refusals.py', '--campaign', str(tmp_path), '--ids',
                        str(tmp_path/'ids.json'), '--oracle-cache', str(tmp_path/'cache'), '--out', str(out),
                        '--lock-sha256', lock['sha256']])
    assert repair.main() == 0
    receipt = json.loads(out.read_text())
    assert receipt['diagnostic_only'] and receipt['counts'] == {'repaired': 1}
    assert receipt['prior_oracle_identity'] == 'prior' and receipt['oracle_identity'] != 'prior'
    assert [r['certificate_id'] for r in receipt['entries']] == [ident]
    with pytest.raises(ValueError, match='changed oracle identity'):
        c.certify(lock, [lane], coverage, lock['sha256'])
    # certify requires the current oracle identity. Give it the same draw with its current binding.
    rebound = c.select(dict(lock, oracle_identity=receipt['oracle_identity']))
    result = c.certify(rebound, [lane], coverage, rebound['sha256'])
    assert result['accepted'] and result['groups'][0]['successes'] == 2
    ledger_row = next(r for r in result['ledger'] if r['certificate_id'] == ident)
    assert ledger_row['oracle']['labels'] == receipt['entries'][0]['oracle']['labels']
    with pytest.raises(FileExistsError):
        repair.main()


@pytest.mark.parametrize('mode,cursor,operator', [
    ('c', {}, {}),
    ('c++', {'cursor_offset': 10}, {}),
    ('c++', {'reference_kind': 'InvalidFile'}, {}),
    ('c++', {'reference_kind': 'NamespaceAlias'}, {}),
    ('c++', {'cursor_kind': 'UnexposedExpr'}, {}),
    ('c++', {'macro': True}, {}),
    ('c++', {}, {'macro': True}),
])
def test_namespace_proof_requires_original_cpp_cursor_and_operator(monkeypatch, mode, cursor, operator):
    import truth_nonvariable
    name = dict(start=0, end=1, macro=False, cursor_kind='NamespaceRef', reference_kind='Namespace',
                token_kind=2, cursor_offset=0)
    op = dict(start=1, end=3, token_kind=0, macro=False)
    rows = [dict(name, **cursor), dict(op, **operator)]
    monkeypatch.setattr(truth_nonvariable, 'annotated_tokens', lambda *a: (rows, {}))
    result, _ = supplement(b'a::x', '', '', ['clang', '-x', mode], '', '', {}, [(0, 1)], [])
    assert result == []


@pytest.mark.parametrize('valid,ok,change,status', [
    (False, False, {}, 'refusal'), (True, False, {}, 'error'),
    (True, True, {'basis': 'clang:token+cursor'}, 'unexpected-evidence'),
    (True, True, {'end': 2}, 'unexpected-evidence'),
    (True, True, {'label': 'READ'}, 'unexpected-evidence'),
])
def test_replay_records_nonrepairs(valid, ok, change, status):
    from s2.relabel_refusals import repair_status
    span = dict(start=0, end=3, path='std')
    hit = dict(start=0, end=3, text='std', label='NONVAR', role='other-name', basis='clang:namespace-qualifier')
    assert repair_status(dict(valid=valid, ok=ok, labels=[dict(hit, **change)] if valid else []), span) == status
