"""14 frozen fixtures and all five S0c pinned corpora; no capture/rebaseline mode."""
import argparse
import os
from pathlib import Path
import subprocess
from compare_layers import compare_write,load,read,require
from corpus_manifest import sha,verify_lane,write_new
from stream_layers import same_bytes,file_hash
import verify_parity
from observer_identity import verify_observers, validate_run

LANES={'excalidraw-ts','excalidraw-js','ripgrep','caddy','black'}


def byte_parity(base,candidate):
    result={}
    for name in ('edges.jsonl','call-stats.json','exact-calls.json'):
        a=base/name;b=candidate/name
        require(a.stat().st_size>0 and b.stat().st_size>0,'empty '+name)
        require(same_bytes(a,b),'byte parity '+name)
        result[name]=file_hash(a)
    return result


def main():
    p=argparse.ArgumentParser(description=__doc__)
    for name in ('manifest','base-driver','candidate-driver','prism','out'):p.add_argument('--'+name,type=Path,required=True)
    mode=p.add_mutually_exclusive_group()
    mode.add_argument('--repeatability-control',action='store_true',help='S0g only: base and candidate may be the same driver')
    mode.add_argument('--product-slice','--slice',choices=('S2','S3a','S3b','S4a','S4b','S5','S6','S6w','S7'))
    a=p.parse_args();a.out.mkdir(parents=True,exist_ok=False)
    frame=read(a.manifest);lanes=[l for l in frame['lanes'] if l['lane'] in LANES]
    require(len(lanes)==5 and {l['lane'] for l in lanes}==LANES,'missing/duplicate parity selection')
    require(any(f['language']=='Tsx' for l in lanes if l['lane']=='excalidraw-ts' for f in l['files']),'missing TSX stratum')
    binaries={k:v.resolve(strict=True) for k,v in vars(a).items() if k in ('base_driver','candidate_driver','prism')}
    observers=verify_observers({k:v for k,v in binaries.items() if k != 'prism'})
    write_new(a.out/'observers.json',observers)
    hashes={k:sha(v.read_bytes()) for k,v in binaries.items()}
    mode='repeatability-control' if a.repeatability_control else 'product-slice'
    require(a.repeatability_control or hashes['base_driver']!=hashes['candidate_driver'],'INADMISSIBLE identical base/candidate drivers outside --repeatability-control')
    write_new(a.out/'inputs.json',dict(executables={k:dict(path=str(v),sha256=hashes[k]) for k,v in binaries.items()},manifest_sha256=sha(a.manifest.read_bytes()),mode=mode))
    fixtures=read_fixture_rows();summary={'mode':mode,'fixtures':{},'corpora':{}}
    if a.product_slice:summary['product_slice']=a.product_slice
    for row in fixtures:
        values=verify_parity.collect(str(binaries['prism']),row['fixture'])
        require(all(data==(verify_parity.HERE/row[key]).read_bytes() for key,data in zip(('edges','calls'),values)),'fixture parity '+row['id'])
        summary['fixtures'][row['id']]='PASS'
    env={k:v for k,v in os.environ.items() if not k.startswith('PRISM_XREAD_SURVEY_')};env['PRISM_EDGES_BYTES']='1'
    for lane in lanes:
        verify_lane(lane);folder=a.out/lane['lane'];folder.mkdir()
        for side in ('base','candidate'):
            binary=binaries[side+'_driver'];dest=folder/side
            require(sha(binary.read_bytes())==hashes[side+'_driver'],'executable changed')
            proc=subprocess.run([str(binary),'whole-observe','--manifest',str(a.manifest.resolve()),'--lane',lane['lane'],'--out',str(dest.resolve())],stdin=subprocess.DEVNULL,env=env,capture_output=True)
            (folder/(side+'.stdout')).write_bytes(proc.stdout);(folder/(side+'.stderr')).write_bytes(proc.stderr)
            require(proc.returncode==0,'INADMISSIBLE '+side+' observation')
            validate_run(dest,observers[side+'_driver'])
        base=folder/'base';candidate=folder/'candidate'
        bytes_=byte_parity(base,candidate)
        result=compare_write(load(base),load(candidate),load(candidate),dict(accepted=True,ledger=[]),[],folder/'ledger.json')
        summary['corpora'][lane['lane']]=dict(bytes=bytes_,owners=result['owners'],changes=result['changes'],ledger_sha256=result['ledger_sha256'])
        write_new(folder/'parity.json',summary['corpora'][lane['lane']])
    write_new(a.out/'summary.json',summary)


def read_fixture_rows():
    import json
    rows=[json.loads(s) for s in (verify_parity.HERE/'parity_rows.jsonl').read_text().splitlines() if s]
    require(len(rows)==14 and len({r['id'] for r in rows})==14,'incomplete fixture selection')
    return rows


if __name__=='__main__':main()
