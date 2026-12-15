"""Owner identity refusals at every Python catalogue projection seam."""
import copy
import json
import os
from pathlib import Path
import pytest
from test_arm_transport import fixture
from test_s0f_stream import observation


def documents():
    catalogue = fixture()[:1]
    f = catalogue[0]
    file = dict(lane='test', path=f['file'], sha256=f['source_sha256'], language='C',
                grammar='g', config='c', census_scope='s', census_digest=[], status='parsed',
                owners=[dict(root=False, owner=['function_definition', 0, 8, 'a'], spans=[])])
    return catalogue, dict(identity=dict(scope='whole-repository'), files=[file], edges=[], exact_calls=[])


@pytest.mark.parametrize('fault', ['name', 'missing', 'extra', 'duplicate'])
def test_transport_requires_complete_named_owner_identity(fault):
    from run_layers import transport
    catalogue, doc = documents()
    if fault == 'name': catalogue[0]['owners'][0]['owner'][2] = 'forged'
    if fault == 'missing': catalogue[0]['owners'] = []
    if fault == 'extra': doc['files'][0]['owners'].append(dict(root=False, owner=['method', 9, 12, 'b'], spans=[]))
    if fault == 'duplicate': catalogue[0]['owners'] *= 2
    with pytest.raises(ValueError, match='owner'): transport(catalogue, doc)


@pytest.mark.parametrize('disk', [False, True])
def test_projection_rejects_same_range_wrong_owner_name(tmp_path, disk):
    from compare_layers import observation_files
    from stream_layers import compare_paths
    catalogue, doc = documents()
    paths = [observation(tmp_path/n, doc) for n in ('base', 'candidate', 'arm')]
    catalogue[0]['owners'][0]['owner'][2] = 'forged'
    policy = dict(schema=1, mode='replace-files', selected=['a.c'], files=copy.deepcopy(catalogue))
    for name, data in [('catalogue.json', dict(files=catalogue)), ('intervention.json', policy)]:
        (paths[2]/name).write_text(json.dumps(data))
    with pytest.raises(ValueError, match='owner'):
        if disk: compare_paths(*paths, dict(accepted=True, ledger=[]), [], tmp_path/'ledger.json')
        else: list(observation_files(paths[2]))


def test_transport_distinct_same_name_owners_and_zero_spans():
    from run_layers import transport
    catalogue, doc = documents()
    second = copy.deepcopy(catalogue[0]['owners'][0]); second.update(owner=[10, 18, 'a'], spans=[], allowed=[])
    catalogue[0]['owners'].append(second)
    doc['files'][0]['owners'].append(dict(root=False, owner=['function_definition', 10, 18, 'a'], spans=[]))
    assert [o['spans'] for o in transport(catalogue, doc)['files'][0]['owners']] == [[], []]


def test_complete_static_l2_owner_sweep():
    from corpus_manifest import sha
    from fixture_root import fixture_root
    path=os.environ.get('XREAD_L2_OWNER_SWEEP')
    if not path:pytest.skip('static grammar sweep receipt required')
    result=json.loads(Path(path).read_text());rows=result['files'];root=fixture_root()
    actual={str(p.relative_to(root)) for lang in ('c','cpp','java') for p in (root/lang).iterdir() if p.is_file()}
    assert len(rows)==134 and {r['path'] for r in rows}==actual
    assert result['counts']==dict(C=55,Cpp=46,Java=33)
    assert all(sha((root/r['path']).read_bytes())==r['sha256'] for r in rows)
    assert all(sha((Path(__file__).resolve().parents[2]/f).read_bytes())==h for f,h in result['source_rule_sha256'].items())
    collisions=[c for r in rows for c in r['collisions']]
    assert [c['disposition'] for c in collisions].count('template-pair')==7
    assert [c['disposition'] for c in collisions].count('byte-disjoint')==1
    assert not any(c['disposition']=='AMBIGUOUS' for c in collisions)
    assert sum(r['zero_byte_owners'] for r in rows)==0
    assert [r['path'] for r in rows if r['parse_error']]==['c/m075_gnu_attribute_decl.c']


@pytest.mark.parametrize('source,names', [
    ('class T { static { int x=1; } { int y=2; } T(){} }',['T']),
    ('class T { void f(){ Runnable r=()->{}; Object o=new Object(){ void g(){} }; } }',['f','g']),
    ('class T { int f(){return 1;} int f(int x){return x;} }',['f','f']),
])
def test_static_java_owner_forms(source,names):
    import ctypes
    folder=os.environ.get('XREAD_SWEEP_GRAMMARS')
    if not folder:pytest.skip('cached grammar libraries required')
    from tree_sitter import Language
    from sweep_l2_owners import inspect
    lib=ctypes.CDLL(str(Path(folder)/'java.dylib'));entry=lib.tree_sitter_java;entry.restype=ctypes.c_void_p
    row=inspect(source.encode(),'java',Language(entry()),'(method_declaration) @func (constructor_declaration) @func')
    assert [o['name'] for o in row['owners']]==names
