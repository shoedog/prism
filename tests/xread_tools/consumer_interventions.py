"""Native graph sensitivity on the existing survey-only whole-file replacement seam."""
import argparse
import os
from pathlib import Path
import subprocess
from arm_transport import build
from compare_layers import compare_write,load,read,require
from corpus_manifest import freeze_lane,sha,write_new
from consumer_parity import byte_parity
from stream_layers import same_bytes


def policies(files):
    owner=next(o for f in files for o in f['owners'] if o['owner'][2]=='f')
    file=next(f for f in files if owner in f['owners'])
    removed=[s for s in owner['spans'] if s['text']=='x' and s['line']==3]
    gain=next(s for s in owner['allowed'] if s['text']=='b' and s['line']==4)
    require(removed and gain not in owner['spans'],'intervention baseline changed')
    result={'PIN':build(files,files,[])}
    for name,after in [('deletion',[s for s in owner['spans'] if s not in removed]),('gain',owner['spans']+[gain])]:
        result[name]=build(files,files,[dict(file=file['file'],owner=owner['owner'],before=owner['spans'],after=after)])
    return result


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--arm-driver',type=Path,required=True);p.add_argument('--out',type=Path,required=True);p.add_argument('--language',choices=['C','Cpp','Java'],required=True)
    p.add_argument('--product-slice', '--slice', choices=['S2', 'S3a', 'S3b','S4a','S4b','S5','S6','S6w','S7'])
    a=p.parse_args()
    a.out=a.out.resolve();a.out.mkdir(parents=True,exist_ok=False);root=a.out/'source';root.mkdir()
    path,prefix,gain,suffix=('T.java','class T {','int c=0, b=1;','}') if a.language=='Java' else ('a.c' if a.language=='C' else 'a.cpp','// control','int b [[maybe_unused]]=1;','')
    source = f'{prefix}\n int f(int x) {{\n  int a=x;\n  {gain}\n  return a+b+x;\n }}\n{suffix}\n'
    if (a.product_slice in ('S2', 'S3a', 'S3b','S4a','S4b','S5','S6','S6w','S7') and a.language == 'C'
            or a.product_slice in ('S3a','S3b','S4a','S4b','S5','S6','S6w','S7') and a.language == 'Cpp'):
        # On the S1a base the original read has gone and the attributed name exists.
        # Delete a real store and add a definition at a represented read instead.
        source = "// control\n int f(int x, int b) {\n  x=1;\n  int a=b;\n  return a+b+x;\n }\n"
    if a.product_slice in ('S3b','S4a','S4b','S5','S6','S6w','S7') and a.language == 'Java':
        source = "class T {\n int f(int x,int b) {\n  x=1;\n  use(b);\n  return x+b;\n }\n}\n"
    (root/path).write_text(source)
    lane=freeze_lane(dict(lane='sensitivity',root=str(root),scope='.',extensions=[Path(path).suffix]),a.out/'blobs',sha(Path('Cargo.lock').read_bytes()))
    manifest=a.out/'manifest.json';write_new(manifest,dict(schema=1,lanes=[lane]))
    binary=a.arm_driver.resolve(strict=True);binary_hash=sha(binary.read_bytes());write_new(a.out/'executable.json',dict(path=str(binary),sha256=binary_hash))
    env={k:v for k,v in os.environ.items() if not k.startswith('PRISM_XREAD_SURVEY_')};env['PRISM_EDGES_BYTES']='1'
    def run(name,**extra):
        require(sha(binary.read_bytes())==binary_hash,'executable changed');dest=a.out/name
        proc=subprocess.run([str(binary),'fixture-observe','--manifest',str(manifest),'--lane','sensitivity','--out',str(dest)],env=dict(env,**extra),stdin=subprocess.DEVNULL,capture_output=True)
        (a.out/(name+'.stdout')).write_bytes(proc.stdout);(a.out/(name+'.stderr')).write_bytes(proc.stderr);require(proc.returncode==0,'INADMISSIBLE '+name);return dest
    catalogue=a.out/'catalogue.json';base=run('base',PRISM_XREAD_SURVEY_FILES_DUMP=str(catalogue));summary={}
    for name,policy in policies(read(catalogue)['files']).items():
        path=a.out/(name+'.json');write_new(path,policy);actual=run(name,PRISM_XREAD_SURVEY_FILES=str(path))
        require(same_bytes(base/'exact-calls.json',actual/'exact-calls.json'),'exact-call change')
        if name=='PIN':
            byte_parity(base,actual);compare_write(load(base),load(actual),load(actual),dict(accepted=True,ledger=[]),[],a.out/'PIN-ledger.json',fixture=True)
        else:
            require(not same_bytes(base/'edges.jsonl',actual/'edges.jsonl'),'no graph consequence '+name)
            try:compare_write(load(base),load(actual),load(actual),dict(accepted=True,ledger=[]),[],a.out/(name+'-ledger.json'),fixture=True)
            except ValueError as error:require('unchanged-owner' in str(error) or 'unaccounted' in str(error),'wrong rejecting gate: '+str(error))
            else:raise ValueError('graph comparator missed '+name)
        summary[name]='PASS'
    write_new(a.out/'summary.json',summary)


if __name__=='__main__':main()
