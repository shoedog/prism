"""Reduced identity must account for excluded edges before granting authority."""
import copy
import json
import pytest
from family_scope import identity_check
from corpus_manifest import digest
from test_s0f_stream import observation


def audit(family, foreign=0):
    return dict(schema=1, family=family, target_files=1, foreign_files=foreign,
                dataflow=dict(target=2, foreign_only=foreign, cross_family=0),
                calls=dict(target=0, foreign_only=foreign, cross_family=0),
                cpg_calls=dict(target=0, foreign_only=foreign, cross_family=0))


def document(family=('C','Cpp')):
    file=dict(lane='test',path='target.c',sha256='a'*64,language=family[0],grammar='g',
              config='c',census_scope='s',census_digest=['scope','macros'],status='parsed',
              owners=[dict(owner=['function_definition',0,40,'run'],root=False,spans=[])])
    inventory=[{k:file[k] for k in ('path','sha256','language')}]
    key={k:v for k,v in file.items() if k not in ('status','owners')}
    key['owner']=file['owners'][0]['owner']
    edge=dict(owners=[key,key],from_node={'Variable':{'file':file['path']}},
              to_node={'Variable':{'file':file['path']}},label='Exact')
    doc=dict(identity=dict(scope='whole-family',family=list(family),family_inventory=digest(inventory),
             driver='test-driver',lane='test',frame='frame',forced=False),
             files=[file],edges=[edge,copy.deepcopy(edge)],exact_calls=[])
    return doc,inventory


def reduced(tmp_path,family=('C','Cpp')):
    doc, inventory = document(family)
    full = copy.deepcopy(doc)
    full['identity']['scope'] = 'reduced-mixed-repository'
    paths = [observation(tmp_path/n, d, True) for n, d in [('full', full), ('family', doc)]]
    for i, p in enumerate(paths):
        (p/'family-files.jsonl').write_text(''.join(json.dumps(f)+'\n' for f in inventory))
        (p/'family-exact-calls.json').write_text('[]')
        (p/'observer-scope.json').write_text(json.dumps(audit(doc['identity']['family'], 1-i)))
        (p/'scope-edges.jsonl').write_text('')
    return paths


@pytest.mark.parametrize('kind', ['dataflow', 'calls', 'cpg_calls'])
@pytest.mark.parametrize('direction', ['target-to-foreign', 'foreign-to-target'])
def test_cross_family_record_refuses_identity(tmp_path, kind, direction):
    paths = reduced(tmp_path)
    summary = json.loads((paths[0]/'observer-scope.json').read_text())
    summary[kind]['cross_family'] = 1
    (paths[0]/'observer-scope.json').write_text(json.dumps(summary))
    # No foreign owner binding is necessary to preserve the offending endpoints.
    row = dict(kind=kind, direction=direction, from_file='a.c', to_file='other.py')
    (paths[0]/'scope-edges.jsonl').write_text(json.dumps(row)+'\n')
    with pytest.raises(ValueError, match='cross-family'):
        identity_check(*paths, tmp_path/'identity')


@pytest.mark.parametrize('fault', ['missing-summary', 'missing-records', 'negative-count', 'wrong-family',
                                  'unrecorded-edge','target-files','target-flows','family-foreign'])
def test_scope_audit_fails_closed(tmp_path, fault):
    paths = reduced(tmp_path)
    p = paths[0]
    if fault == 'missing-summary': (p/'observer-scope.json').unlink()
    elif fault == 'missing-records': (p/'scope-edges.jsonl').unlink()
    elif fault == 'unrecorded-edge': (p/'scope-edges.jsonl').write_text('{"kind":"calls"}\n')
    else:
        summary = json.loads((p/'observer-scope.json').read_text())
        if fault == 'negative-count': summary['dataflow']['foreign_only'] = -1
        if fault == 'wrong-family': summary['family'] = ['Java']
        if fault == 'target-files': summary['target_files'] += 1
        if fault == 'target-flows': summary['dataflow']['target'] += 1
        if fault == 'family-foreign':
            p=paths[1];summary=json.loads((p/'observer-scope.json').read_text());summary['foreign_files']=1
        (p/'observer-scope.json').write_text(json.dumps(summary))
    with pytest.raises(ValueError, match='scope|cross-family'):
        identity_check(*paths, tmp_path/'identity')


@pytest.mark.parametrize('family',[('C','Cpp'),('Java',)])
def test_foreign_only_edges_counted_and_excluded(tmp_path,family):
    paths = reduced(tmp_path,family)
    result = identity_check(*paths, tmp_path/'identity')
    assert result['byte_identity'] == 'pass'
    assert result['excluded_foreign_edges'] == dict(dataflow=1, calls=1, cpg_calls=1)
    assert 'observer-scope.json' in result['inputs'][str(paths[0])]
    assert 'scope-edges.jsonl' in result['inputs'][str(paths[0])]


def test_native_refusal_retains_identity_reason(tmp_path,monkeypatch):
    import run_layers as r
    from test_s0f_r1 import scope_proof
    doc,_=document();proof=scope_proof(doc['identity'],True)
    folder=tmp_path/'lane';folder.mkdir()
    def execute(argv,out,env):
        out.mkdir()
        if argv[1]=='family-census':r.write_new(out/'scope-census.json',proof['census']);return
        summary=audit(doc['identity']['family'],1);summary['calls']['cross_family']=1
        r.write_new(out/'observer-scope.json',summary)
        (out/'scope-edges.jsonl').write_text('{"kind":"calls"}\n')
        raise ValueError('INADMISSIBLE command; see full.stderr')
    monkeypatch.setattr(r,'execute',execute)
    with pytest.raises(ValueError,match='cross-family'):
        r.family_authority(tmp_path/'manifest','test',tmp_path/'binary',folder,{})
    assert 'cross-family' in r.read(folder/'scope/refusal.json')['reason']
    assert not (folder/'family-scope.json').exists()


def test_loader_skipped_target_stays_in_inventory(tmp_path):
    paths=reduced(tmp_path)
    for p in paths:
        inventory=[json.loads(line) for line in (p/'family-files.jsonl').read_text().splitlines()]
        skipped=dict(inventory[0],path='z-bad.c');inventory.append(skipped)
        (p/'family-files.jsonl').write_text(''.join(json.dumps(f)+'\n' for f in inventory))
        identity=json.loads((p/'run.json').read_text());identity['family_inventory']=digest(inventory)
        (p/'run.json').write_text(json.dumps(identity))
        file=json.loads((p/'owners.jsonl').read_text().splitlines()[0])
        file.update(skipped,status='unparsed: production loader skipped',owners=None)
        with (p/'owners.jsonl').open('a') as stream:stream.write(json.dumps(file)+'\n')
    assert identity_check(*paths,tmp_path/'identity')['byte_identity']=='pass'
