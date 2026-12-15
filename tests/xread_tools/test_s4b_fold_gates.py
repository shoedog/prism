"""Inject faults into the same archive and replay verifiers as the campaign."""
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys

import pytest
from s4b.check_witnesses import check
from test_s4b import T

CAMPAIGN=Path(os.environ.get('XREAD_S4B_REPLAY','/private/tmp/xread-s4b/attempt-03'))


@pytest.mark.parametrize('fault',['emitter','cover','omit','duplicate','both-missing','whole-owner','intact'])
def test_retained_selections(tmp_path, monkeypatch, fault):
    from s4b import check_witnesses as verifier
    monkeypatch.setattr(verifier,'T',tmp_path)
    manifest=tmp_path/'s4b'
    manifest.mkdir()
    (tmp_path/'slice_allocation.json').write_text(json.dumps({'allocations':{f'c/f@{i}':'S4b' for i in range(11)}}))
    (manifest/'additions.json').write_text('{}')
    (manifest/'retain-regions.json').write_text('{"c/operands@228":[200,236]}')
    (manifest/'controls.json').write_text('{"c/operands@228":["p","present","vm"]}')
    source=b' '*300
    (manifest/'operands.c').write_bytes(source)
    rows=[]
    for route in ('Manual','Query'):
        prefix=f'c/operands@228 {route} 0..300'
        selection='[[228,229,"p",1,"update",[228,231],0,1],[220,231,"d[]",1,"decl",[218,232],0,0]]'
        rows += [f'witness {prefix} exact=1 covering=2',f'selection {prefix} {selection}',
                 f'bundle {prefix} {selection}']
    lines='\n'.join(rows)
    if fault!='whole-owner': lines+='\n'+lines.replace('0..300','12..280')
    baseline=verifier.selections(lines, 'selection')
    (manifest/'witness-owners.json').write_text(json.dumps({'c/operands':{
        'sha256':hashlib.sha256(source).hexdigest(), 'owners':['0..300','12..280'],
        'base_selections_sha256':verifier.baseline_digest('c/operands', baseline)}}))
    candidate=lines
    selected=rows[1]
    if fault=='emitter': candidate=candidate.replace('"update"','"other"')
    if fault=='cover': candidate=candidate.replace('[220,231,"d[]",1,"decl"','[221,230,"other",1,"decl"')
    if fault in ('omit','both-missing'): candidate=candidate.replace(selected+'\n','')
    if fault=='both-missing': lines=lines.replace(selected+'\n','')
    if fault=='duplicate': candidate+='\n'+selected
    failures='\n'.join(f'c/f@{i} {r} 0..300' for i in range(11) for r in ('Manual','Query'))
    (tmp_path/'base-red.txt').write_text(f'{failures}\n{lines}\n0 passed; 2 failed\n')
    (tmp_path/'candidate-witnesses.txt').write_text(candidate+'\n2 passed; 0 failed\n')
    if fault=='intact': check(tmp_path,True)
    else:
        with pytest.raises((AssertionError, ValueError)): check(tmp_path,True)


def corrupt_w032(src,dest):
    target=Path('cpp/w32_noexcept_update/base/edges.jsonl')
    def overlay(folder,relative):
        (dest/relative).mkdir()
        for p in folder.iterdir():
            rel=relative/p.name
            if rel==target:
                raw=p.read_bytes().splitlines(keepends=True)
                def keep(line):
                    e=json.loads(line)
                    return (e['from']['start_byte'],e['to']['start_byte']) != (10,107)
                kept=[line for line in raw if keep(line)]
                assert len(kept)==len(raw)-1
                (dest/rel).write_bytes(b''.join(kept))
            elif rel in target.parents: overlay(p,rel)
            else: (dest/rel).symlink_to(p)
    overlay(src,Path())


def run_l2(replays,out):
    r=CAMPAIGN
    env=dict(os.environ, XREAD_READER_INDEX=str(r/'reader-custody/index.json'),
             XREAD_READER_SHA256=(r/'reader-index.sha256').read_text().strip(),
             XREAD_STRICT_PROOFS=str(r/'strict-proofs.json'),
             XREAD_STRICT_PROOFS_SHA256=(r/'strict-proofs.sha256').read_text().strip())
    p=subprocess.run([sys.executable,T/'run_layers.py','l2','--lock-sha256',(r/'lock.sha256').read_text().strip(),
                      '--product-slice','S4b','--observations',replays,'--evidence',r/'evidence','--out',out],env=env)
    return p.returncode,json.loads((out/'ledger.json').read_bytes())


@pytest.mark.skipif(not (CAMPAIGN/'replays').is_dir(),reason='archived S4a/S4b replay pair required')
def test_l2_w032_immediate_base_fault(tmp_path):
    overlay=tmp_path/'replays'
    corrupt_w032(CAMPAIGN/'replays',overlay)
    status,ledger=run_l2(overlay,tmp_path/'l2')
    assert {r[0] for r in ledger['errors']}=={'W032'}
    assert status!=0


@pytest.mark.parametrize('missing',[None,'summary','ledger','equality'])
def test_archive_retains_lane_evidence(tmp_path,missing):
    script=(T/'s4b/controller.sh').read_text()
    fn=re.search(r'    archive_receipts\(\) \{.*?\n    \}',script,re.S)[0]
    r=tmp_path/'run'; durable=tmp_path/'archive'; durable.mkdir()
    for d in ('logs','l2','l3-redis/redis','replays/redis','l3-cpython/cpython','replays/cpython'):
        (r/d).mkdir(parents=True,exist_ok=True)
    (r/'l2/ledger.json').write_text('L2')
    expected=set()
    for lane in ('redis','cpython'):
        for key,file in [('summary',r/f'l3-{lane}/summary.json'),('ledger',r/f'replays/{lane}/ledger.json'),
                         ('equality',r/f'l3-{lane}/{lane}/ledger-equality.json')]:
            if lane=='redis' and key==missing: continue
            file.write_text(lane+' '+key); expected.add(lane+' '+key)
    trap=re.search(r'^    trap .* EXIT$',script,re.M)[0]
    result=subprocess.run(['bash','-ec',fn+'\nlanes=(redis cpython)\n'+trap+'\nexit 0'],
                          env=dict(os.environ,R=str(r),durable=str(durable)),capture_output=True)
    if missing:
        assert result.returncode and b'redis' in result.stderr
    else:
        assert result.returncode==0, result.stderr
    assert expected <= {p.read_text() for p in durable.rglob('*.json')}
