"""Exact signed S135, W01 and W02 edge differences and cache invalidation."""
from collections import Counter
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys

if not __package__:
    sys.path.insert(0,str(Path(__file__).resolve().parents[1]))
from compare_layers import multiset, require
from s7.compiler import source

CASES={
    'cpp/s02_scope':(26,113,299,206,100,10),
    'cpp/rf':(12,34,108,66,24,5),
    'cpp/alias':(20,48,115,83,40,5),
}


def fixture_edges(case,base,candidate):
    old,new=multiset(base),multiset(candidate)
    if case not in CASES:
        require(old==new, 'unexpected edge movement '+case)
        return
    total,definition,use,condition,entry,line=CASES[case]
    def key(edge):
        return (edge['from']['path']['base'],edge['from']['start_byte'],edge['to']['start_byte'],
                edge['confidence'],edge['doubt'],edge.get('kill_line'))
    losses=[('o',definition,use,'nameonly','killed',line),
            ('o',condition,entry,'nameonly','cfg_incomplete',None),
            ('o',condition,use,'exact',None,None)]
    if case=='cpp/alias':
        losses.extend([('p',83,107,'nameonly','alias_unstable',None),
                       ('p',83,40,'nameonly','cfg_incomplete',None),
                       ('p',83,17,'nameonly','cfg_incomplete',None)])
    removed=[json.loads(e) for e in (old-new).elements()]
    require(len(base)==total and Counter(map(key,removed))==Counter(losses),f'{case} lost {removed}')
    for e in removed:
        require(e['from']['file']==e['to']['file']==case.split('/')[1]+'.cpp'
                and e['from']['path']==e['to']['path']==dict(base=key(e)[0],fields=[])
                and e['from']['access']=='def' and e['to']['access']=='use','edge endpoints')
    changed=next(e for e in removed if key(e)==losses[0])
    del changed['kill_line']
    changed.update(confidence='exact',doubt=None)
    require(new-old==multiset([changed]),f'{case} wrong relabel or extra gain')


def witnesses(folder,base,candidate):
    folder.mkdir()
    for case in CASES:
        path=source(case)
        repo=folder/path.stem
        repo.mkdir()
        shutil.copyfile(path,repo/path.name)
        def observe(side,bin,command,flags):
            result=subprocess.run([bin,'nav',*flags,*command,'--repo',repo],check=True,capture_output=True,
                                  env=dict(os.environ,PRISM_EDGES_BYTES='1'))
            (folder/f'{path.stem}.{side}.{command[0]}').write_bytes(result.stdout)
            (folder/f'{path.stem}.{side}.{command[0]}.log').write_bytes(result.stderr)
            return result
        def edges(side,bin,flags=('--no-cache',)):
            out=observe(side,bin,['dfg-stats','--edges'],flags)
            return list(map(json.loads,out.stdout.splitlines())),out.stderr
        old,_=edges('base',base)
        new,_=edges('candidate',candidate)
        fixture_edges(case,old,new)
        if case=='cpp/s02_scope':
            flags=['--cache-dir',folder/'cache']
            cached,_=edges('cold',base,flags)
            rebuilt,log=edges('rebuilt',candidate,flags)
            require(cached==old and rebuilt==new and b'Cache version mismatch (cached: 203, current: 204)' in log,
                    'v203 cache was not rejected and rebuilt')
        else:
            a,b=[json.loads(observe(side,bin,['call-stats'],['--no-cache']).stdout)
                 for side,bin in [('base',base),('candidate',candidate)]]
            if case=='cpp/rf':
                keys=['return_flow_skipped_arity_mismatch','return_flow_skipped_non_simple_lhs',
                      'return_flow_suppression_void_incomplete_returns','return_flow_edges']
                require([[d['return_flow'][k] for k in keys] for d in (a,b)]==[[1,0,1,0],[0,1,0,0]],'W01')
            else:
                require([d['dfg_labels']['dfg_label_nameonly_alias_unstable'] for d in (a,b)]==[2,1],'W02')
        print(case,len(old),len(new))


if __name__=='__main__':
    witnesses(Path(sys.argv[1]),*sys.argv[2:])
