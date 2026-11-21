"""Evidence repair round 1/2: positive non-variable truth and same-ID custody."""
import copy
import json
import os
from pathlib import Path
import pytest
from corpus_manifest import digest, write_new
from test_s0e import fixture, inputs


POSITIVE = [
    ('.c', 'int f(void){return 1;}', 'int', 'KEYWORD'),
    ('.cc', 'bool f(){return false;}', 'false', 'KEYWORD'),
    ('.c', 'typedef int size_t; size_t f(void){return 0;}', 'size_t f', 'TYPE'),
    ('.cc', 'struct Slice {}; Slice f();', 'Slice f', 'TYPE'),
    ('.c', 'enum E { A }; enum E f(void);', 'E {', 'TYPE'),
    ('.cc', 'template<class T> T f();', 'T f', 'TYPE'),
    ('.cc', 'using T=int; T f();', 'T f', 'TYPE'),
    ('.c', 'int luaopen_cjson(void);', 'luaopen_cjson', 'FUNCTION'),
    ('.c', 'const char *f(void){return "hello";}', '"hello"', 'LITERAL'),
    ('.cc', "char f(){return 'x';}", "'x'", 'LITERAL'),
    ('.cc', 'const char *f(){return R"(hi)";}', 'R"(hi)"', 'LITERAL'),
    ('.cc', 'struct B {virtual void f();}; struct D:B {void f() override;};', 'override', 'CONTEXTUAL'),
    ('.cc', 'struct B {virtual void f();}; struct D:B {void f() final;};', 'final', 'CONTEXTUAL'),
]


@pytest.mark.parametrize('suffix,source,needle,kind', POSITIVE)
def test_locked_positive_nonvariable(tmp_path, suffix, source, needle, kind):
    lab, lane, file, cov = fixture(tmp_path, suffix, source)
    geometry = lab.inspect(lane, file, cov, False)
    result = lab.inspect(lane, file, cov, True)
    assert result['status'] == 'valid'
    assert result['mapped'] == geometry['mapped']
    start = source.index(needle)
    hits = [o for o in result['labels'] if o['start'] == start]
    assert len(hits) == 1 and hits[0]['label'] == 'NONVAR_' + kind, result
    assert result['nonvariable_oracle']['version'] == cov['compiler'].splitlines()[0]
    assert result['nonvariable_oracle']['sha256']


@pytest.mark.parametrize('suffix', ['.c', '.cc'])
def test_type_spelled_variable_keeps_exact_variable_truth(tmp_path, suffix):
    src = 'typedef struct client {int x;} client; int f(void){client *client=0; return client!=0;}'
    lab, lane, file, cov = fixture(tmp_path, suffix, src)
    result = lab.inspect(lane, file, cov, True)
    for needle, label in [('client *client', 'NONVAR_TYPE'), ('client=0', 'WRITE'), ('client!=0', 'READ')]:
        hits = [o for o in result['labels'] if o['start'] == src.index(needle)]
        assert [o['label'] for o in hits] == [label], result


@pytest.mark.parametrize('suffix', ['.c', '.cc'])
@pytest.mark.parametrize('name', ['override', 'final'])
def test_contextual_spelling_as_variable(tmp_path, suffix, name):
    src = f'int f(void){{int {name}=0;return {name};}}'
    lab, lane, file, cov = fixture(tmp_path, suffix, src)
    result = lab.inspect(lane, file, cov, True)
    assert [o['label'] for o in result['labels'] if o['text'] == name] == ['WRITE', 'READ']


@pytest.mark.parametrize('kind', ['KEYWORD', 'TYPE', 'LITERAL', 'FUNCTION', 'CONTEXTUAL'])
def test_positive_policy(kind):
    from verdict import load_policy, decision
    table = load_policy(os.getenv('XREAD_FOLD3_POLICY_CONTROL'))
    assert decision(table, 'NONVAR_' + kind + '|positive-nonvariable') == 'must-not-define'


@pytest.mark.parametrize('source,needle', [
    ('int f(void){return 0;}', 'int'),
    ('typedef int T; T f(void){return 0;}', 'T f'),
    ('const char *f(void){return "hi";}', '"hi"'),
    ('int luaopen_cjson(void);', 'luaopen_cjson'),
])
def test_positive_removal_certifies_without_moving_geometry(tmp_path, source, needle):
    import certify_families as c
    lab, lane, file, cov = fixture(tmp_path, source=source)
    start = source.index(needle)
    text = needle.split()[0] if not needle.startswith('"') else needle
    key = dict(lane='test', path=file['path'], sha256=file['sha256'], language=file['language'],
        grammar='g', config=digest(file['config']), census_scope='test', census_digest=['a','b'],
        owner=['translation_unit',0,len(source),None])
    row = dict(key=key, before=dict(start=start,end=start+len(text),path=text,line=1,duplicate=0),
        after=None, family='c-value', version=1, premise=c.RULES['c-value']['premise'],
        product='Resolved', census_incomplete=False, census_reasons=[], affected_edges=[])
    lock = c.prepare([row], [lane], {'test': cov}, 818)
    assert lock['groups'][0]['N'] == lock['groups'][0]['n'] == 1
    out = c.certify(lock, [lane], {'test': cov}, lock['sha256'])
    assert out['accepted'] and out['groups'][0]['successes'] == 1, out
    assert out['ledger'][0]['oracle']['nonvariable_oracle']['sha256']


def test_unknown_cursor_is_refusal_even_when_mapped(tmp_path, monkeypatch):
    import truth_nonvariable as nv
    c, lane, cov, rows, item = inputs(tmp_path)
    src = (Path(lane['root']) / 't.c').read_text()
    start = src.index('f(')
    monkeypatch.setattr(nv, 'annotated_tokens', lambda *args: ([dict(start=start, end=start+1,
        token_kind=2, cursor_kind='UnexposedExpr', reference_kind='InvalidFile',
        cursor_offset=start, macro=False)], {}))
    row = item(start, 'c-value')
    lock = c.prepare([row], [lane], {'test': cov}, 818)
    assert lock['eligibility'][c.identity(row)]['labellable']
    out = c.certify(lock, [lane], {'test': cov}, lock['sha256'])
    assert not out['accepted'] and out['groups'][0]['refusals'] == 1
    assert out['groups'][0]['successes'] == out['groups'][0]['errors'] == 0
    assert out['ledger'][0]['oracle']['labels'] == []


def test_failed_supplement_does_not_change_geometry_or_variable_truth(tmp_path, monkeypatch):
    import truth_nonvariable as nv
    lab, lane, file, cov = fixture(tmp_path)
    geometry = lab.inspect(lane, file, cov, False)
    def broken(*args): raise ValueError('libclang version mismatch')
    monkeypatch.setattr(nv, 'annotated_tokens', broken)
    result = lab.inspect(lane, file, cov, True)
    assert result['mapped'] == geometry['mapped'] and result['status'] == 'valid'
    assert result['nonvariable_refusal'] == 'libclang version mismatch'
    assert any(o['label'] == 'READ' for o in result['labels'])
    assert not any(o['label'].startswith('NONVAR_') for o in result['labels'])


def test_geometry_never_calls_positive_classifier(tmp_path, monkeypatch):
    import truth_nonvariable as nv
    def forbidden(*args): pytest.fail('geometry read correctness labels')
    monkeypatch.setattr(nv, 'supplement', forbidden)
    lab, lane, file, cov = fixture(tmp_path)
    assert lab.inspect(lane, file, cov, False)['labels'] == []


@pytest.mark.parametrize('token_kind,kind,ref,text', [
    (1, 'VarDecl', 'VarDecl', 'int'),
    (2, 'TypeRef', 'TypedefDecl', 'size_t'),
    (3, 'StringLiteral', 'InvalidFile', '"x"'),
    (2, 'FunctionDecl', 'FunctionDecl', 'luaopen_cjson'),
])
def test_macro_tokens_never_earn_positive_evidence(token_kind, kind, ref, text):
    from truth_nonvariable import classify_token
    assert classify_token(dict(start=0, token_kind=token_kind, cursor_kind=kind,
        reference_kind=ref, cursor_offset=0, macro=True), text) is None


def test_real_macro_arguments_and_replacement_are_excluded(tmp_path):
    src = '#define ID(x) x\nint f(void){return sizeof(ID(int));}\n'
    lab, lane, file, cov = fixture(tmp_path, source=src)
    result = lab.inspect(lane, file, cov, True)
    start = src.index('ID(int)')
    assert not any(start <= o['start'] < start+7 for o in result['labels'])
    assert any(o['label'] == 'NONVAR_KEYWORD' for o in result['labels']), result


def test_cindex_marks_the_whole_macro_invocation(tmp_path):
    from truth_cindex import annotated_tokens
    src = '#define ID(x) x\nint f(void){return sizeof(ID(int));}\n'
    lab, lane, file, cov = fixture(tmp_path, source=src)
    result = lab.inspect(lane, file, cov, True)
    rows, proof = annotated_tokens(Path(lane['root'])/file['path'], Path(cov['files'][0]['label_tu']),
        result['argv'], lane['root'], cov['compiler'], len(src))
    start = src.index('ID(int)')
    invocation = [r for r in rows if start <= r['start'] < start+7]
    assert len(invocation) == 4 and all(r['macro'] for r in invocation)


def test_unknown_identifier_cannot_be_classified_by_spelling():
    from truth_nonvariable import classify_token
    for text in ('client', 'dict', 'stream', 'user', 'size_t', 'override', 'final'):
        token = dict(start=0, token_kind=2, cursor_kind='UnexposedExpr',
                     reference_kind='InvalidFile', cursor_offset=0, macro=False)
        assert classify_token(token, text) is None


def test_positive_keyword_does_not_certify_a_gain(tmp_path):
    c, lane, cov, rows, item = inputs(tmp_path)
    gain = item(0, 'declaration', False)
    gain['after'].update(end=3, path='int')
    lock = c.prepare([gain], [lane], {'test': cov}, 818)
    assert not c.certify(lock, [lane], {'test': cov}, lock['sha256'])['accepted']


def small_lock():
    from certify_families import select, identity
    row = dict(key=dict(language='C', lane='test', owner=['translation_unit', 0, 20, None]),
               before=dict(start=0, end=3, path='int'), after=None, family='c-value', census_incomplete=False)
    return select(dict(schema=2, rows=[row], eligibility={identity(row):dict(labellable=True)},
                       seed=818, authority='old', full=[], escalation_of=None))


def pair(tmp_path, mutate=None):
    from sample_lock_guard import compare
    old = small_lock(); new = copy.deepcopy(old); new['authority'] = 'repaired'
    if mutate: mutate(new)
    new.pop('sha256'); new['sha256'] = digest(new)
    write_new(tmp_path/'old.json', old); write_new(tmp_path/'new.json', new)
    return compare, old, new


def test_lock_repair_allows_authority_only_and_custody_is_exclusive(tmp_path):
    from sample_lock_guard import custody, streamed_digest
    compare, old, new = pair(tmp_path)
    assert streamed_digest({'nonascii': '\u00e9', 'nested': new}) == digest({'nonascii': '\u00e9', 'nested': new})
    result = compare(tmp_path/'old.json', tmp_path/'new.json', old['sha256'], tmp_path/'check.json')
    assert result['accepted'] and result['sample_id_sets_equal'] and not result['moved']
    custody(tmp_path/'new.json', tmp_path/'custody')
    assert (tmp_path/'custody').read_text() == new['sha256']+'\n'
    with pytest.raises(FileExistsError): custody(tmp_path/'old.json', tmp_path/'custody')


@pytest.mark.parametrize('mutation', ['sample', 'eligibility', 'population', 'seed', 'bound', 'custody'])
def test_lock_repair_refuses_drift_and_reports_each_moved_id(tmp_path, mutation):
    def mutate(lock):
        if mutation == 'sample': lock['groups'][0]['sample'] = ['wrong-id']
        if mutation == 'eligibility': next(iter(lock['eligibility'].values()))['labellable'] = False
        if mutation == 'population': lock['rows'][0]['before']['path'] = 'different'
        if mutation == 'seed': lock['seed'] += 1
        if mutation == 'bound': lock['groups'][0]['N'] += 1
    compare, old, new = pair(tmp_path, mutate)
    with pytest.raises(ValueError):
        compare(tmp_path/'old.json', tmp_path/'new.json', '0'*64 if mutation=='custody' else old['sha256'], tmp_path/'check.json')
    if mutation == 'eligibility':
        result = json.loads((tmp_path/'check.json').read_text())
        assert len(result['moved']) == 1 and 'occurrence' in result['moved'][0]
        assert not result['accepted']


def test_lock_repair_rejects_forged_body(tmp_path):
    from sample_lock_guard import read_bound
    lock = small_lock(); lock['authority'] = 'altered without re-signing'
    write_new(tmp_path/'forged.json', lock)
    with pytest.raises(ValueError, match='canonical'): read_bound(tmp_path/'forged.json')


def test_overlapping_owners_remain_distinct_occurrences_and_samples():
    from certify_families import identity, select
    lock = small_lock(); row = copy.deepcopy(lock['rows'][0])
    row['key']['owner'] = ['function_definition', 0, 20, 'f']
    lock['rows'].append(row); lock['eligibility'][identity(row)] = dict(labellable=True)
    lock = select(lock)
    assert len({identity(r) for r in lock['rows']}) == 2
    assert lock['groups'][0]['N'] == lock['groups'][0]['n'] == 2
    assert set(lock['groups'][0]['sample']) == {identity(r) for r in lock['rows']}


def test_cindex_version_drift_refuses_before_parse(monkeypatch):
    import truth_cindex as ci
    from types import SimpleNamespace
    monkeypatch.setattr(ci, 'library_identity', lambda: {})
    monkeypatch.setattr(ci, 'Index', lambda _: SimpleNamespace(getClangVersion=lambda: None, string=lambda _: 'other clang'))
    with pytest.raises(ValueError, match='version mismatch'):
        ci.annotated_tokens('t.c', 'tu.c', [], '.', 'locked clang\n', 1)


def test_runtime_library_bytes_join_authority(monkeypatch):
    import certify_families as c
    import truth_cindex as ci
    monkeypatch.setattr(ci, 'library_identity', lambda: dict(path='/libclang', sha256='first'))
    first = c.authority()
    monkeypatch.setattr(ci, 'library_identity', lambda: dict(path='/libclang', sha256='different'))
    assert c.authority() != first


def test_supplement_cannot_override_overlapping_variable_node(monkeypatch):
    import truth_nonvariable as nv
    token = dict(start=1,end=7,token_kind=2,cursor_kind='TypeRef',
        reference_kind='TypedefDecl',cursor_offset=1,macro=False)
    monkeypatch.setattr(nv, 'annotated_tokens', lambda *args: ([token], {}))
    labels, proof = nv.supplement(b' client ', 't.c', 'tu.c', [], '.', '', {}, [(1,7)],
        [dict(start=2,end=6,label='READ')])
    assert labels == []


def test_type_reference_does_not_inherit_parent_or_variable_identity():
    from truth_nonvariable import classify_token
    token = dict(start=1,token_kind=2,cursor_kind='TypeRef',reference_kind='TypedefDecl',cursor_offset=0,macro=False)
    assert classify_token(token, 'client') is None
    token.update(cursor_offset=1, reference_kind='VarDecl')
    assert classify_token(token, 'client') is None


def test_custody_and_sample_equality_cli(tmp_path, monkeypatch):
    import certify_families as c
    import sys
    compare, old, new = pair(tmp_path)
    monkeypatch.setattr(sys, 'argv', ['certify_families.py', 'custody', '--samples', str(tmp_path/'new.json'), '--out', str(tmp_path/'custody')])
    c.main()
    monkeypatch.setattr(sys, 'argv', ['certify_families.py', 'check-samples', '--samples', str(tmp_path/'new.json'),
        '--reference-samples', str(tmp_path/'old.json'), '--reference-sha256', old['sha256'], '--out', str(tmp_path/'check.json')])
    c.main()
    assert json.loads((tmp_path/'check.json').read_text())['accepted']
