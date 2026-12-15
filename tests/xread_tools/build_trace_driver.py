"""Candidate-only trace companion. No product edits or observer identity waiver.

Compile a copy of the bound observer, renaming inventory and appending a metadata
writer. The canonical four observation source files stay literal snapshots.
The companion has its own build/binary receipt; it is never an acceptance driver.
"""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
from corpus_manifest import digest, write_new
from compare_layers import require, read
from observer_identity import bundle
from observer_parity import compare_outputs
from run_layers import execute
from stream_layers import file_hash

HERE=Path(__file__).resolve().parent


def traced_source(raw, writer):
    anchor=b'fn inventory(p: &ParsedFile, census: &CMacroCensus) -> Value {'
    require(raw.count(anchor)==1,'trace inventory anchor drift')
    return raw.replace(anchor,anchor.replace(b'fn inventory',b'fn original_inventory'))+b'\n'+writer


def build(observer,out):
    bound=bundle(observer);require(bound['bridge'] is None,'trace requires candidate, not arm')
    out.mkdir(parents=True,exist_ok=False)
    origin=Path(bound['binary']).parent
    source=out/'driver-source';shutil.copytree(origin/'driver-source',source)
    writer=(HERE/'contribution_trace.rs').read_bytes()
    (source/'trace_main.rs').write_bytes(traced_source((source/'corpus_driver.rs').read_bytes(),writer))
    command=list(bound['inputs']['commands'][-1])
    command[command.index(str(origin/'driver-source'/'corpus_driver.rs'))]=str(source/'trace_main.rs')
    binary=out/'xread_contribution_trace';command[command.index('-o')+1]=str(binary)
    libraries=bound['inputs']['libraries']
    require(all(file_hash(v['path'])==v['sha256'] for v in libraries.values()),'trace dependency drift')
    inputs=dict(observer={k:v for k,v in bound.items() if k!='inputs'},command=command,libraries=libraries,
        source={p.name:file_hash(p) for p in source.iterdir()},writer_sha256=file_hash(HERE/'contribution_trace.rs'))
    inputs['build']=digest(inputs)
    write_new(out/'trace-inputs.json',inputs)
    subprocess.run(command,env={**os.environ,**bound['inputs']['build_env'],'XREAD_OBSERVER_BUILD_ID':inputs['build']},check=True)
    require(bundle(observer)['build']==bound['build'],'candidate changed while compiling trace')
    require(all(file_hash(v['path'])==v['sha256'] for v in libraries.values()),'trace dependency drift during compile')
    require(inputs['source']=={p.name:file_hash(p) for p in source.iterdir()},'trace source drift during compile')
    write_new(out/'trace-outputs.json',dict(binary=file_hash(binary)))


def trace_bundle(binary):
    binary=Path(binary).resolve(strict=True);folder=binary.parent
    inputs=read(folder/'trace-inputs.json');body={k:v for k,v in inputs.items() if k!='build'}
    require(digest(body)==inputs['build'],'trace build identity drift')
    require(file_hash(binary)==read(folder/'trace-outputs.json')['binary'],'trace binary drift')
    require(inputs['source']=={p.name:file_hash(p) for p in (folder/'driver-source').iterdir()},'trace source drift')
    require(all(file_hash(v['path'])==v['sha256'] for v in inputs['libraries'].values()),'trace dependency drift')
    current=bundle(inputs['observer']['binary'])
    require({k:v for k,v in current.items() if k!='inputs'}==inputs['observer'],'trace candidate binding drift')
    return inputs


def run_trace(binary,capture,out):
    inputs=trace_bundle(binary);capture=Path(capture)
    invocation=read(capture/'capture.json');candidate=capture/'candidate'
    from observer_identity import validate_run
    validate_run(candidate,inputs['observer'])
    # Reverify original manifest and complete family source inputs before replay.
    from corpus_manifest import verify_lane
    lane=next(l for l in read(invocation['manifest'])['lanes'] if l['lane']==invocation['lane'])
    verify_lane(lane)
    if (capture/'family-scope.json').exists():
        from family_scope import verify_sources
        verify_sources(read(capture/'family-scope.json'),lane['root'])
    out.mkdir(parents=True,exist_ok=False);trace=out/'contributions.jsonl';trace.touch(exist_ok=False)
    env={k:v for k,v in os.environ.items() if not k.startswith('PRISM_XREAD_SURVEY_')}
    env.update(PRISM_EDGES_BYTES='1',XREAD_CONTRIBUTION_TRACE=str(trace.resolve()))
    dest=out/'observation'
    execute([binary,invocation['mode'],'--manifest',invocation['manifest'],'--lane',invocation['lane'],'--out',dest],dest,env)
    receipt=read(dest/'observer-build.json')
    require(receipt==dict(schema=1,build=inputs['build'],driver=inputs['observer']['driver'],contract=inputs['observer']['contract']),'executed trace build mismatch')
    # Family proof is runner evidence, not a native semantic output.
    if (candidate/'family-scope.json').exists():
        shutil.copyfile(candidate/'family-scope.json',dest/'family-scope.json')
    parity=compare_outputs(candidate,dest)
    write_new(out/'parity.json',parity);require(parity['equal'],'trace companion semantic drift')
    require(trace_bundle(binary)==inputs,'trace binding changed during observation')
    write_new(out/'trace.json',dict(acceptance=False,inputs=inputs,capture=str(capture.resolve()),
        contributions_sha256=file_hash(trace),candidate_owners_sha256=file_hash(candidate/'owners.jsonl')))


def main():
    p=argparse.ArgumentParser(description=__doc__);sub=p.add_subparsers(dest='mode',required=True)
    b=sub.add_parser('build');b.add_argument('--observer',type=Path,required=True)
    r=sub.add_parser('run');r.add_argument('--driver',type=Path,required=True);r.add_argument('--capture',type=Path,required=True)
    for s in (b,r):s.add_argument('--out',type=Path,required=True)
    a=p.parse_args()
    if a.mode=='build':build(a.observer,a.out)
    else:run_trace(a.driver,a.capture,a.out)


if __name__=='__main__':main()
