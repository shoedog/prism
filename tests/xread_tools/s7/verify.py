"""Compare complete span multisets for every witness, root and function union."""
from collections import Counter
from pathlib import Path
import subprocess
import sys

if __package__:
    from .check_witnesses import HERE, inventory, read, require, source
else:
    from check_witnesses import HERE, inventory, read, require, source

EXTRA = {
    'p33':'dfg_xread/cpp/p33_call_shaped_targets.cpp',
    'w35':'dfg_xread/cpp/w35_reference_returning_call_target.cpp',
    'class':'dfg_prune/cpp/fold2/op_assign_cond_both.cc',
    'compound':'dfg_prune/cpp/07_fold2.cc',
    'w31':'dfg_xread/cpp/w31_reference_to_array.cpp',
}


def files_to_probe():
    files={f:source(f) for f in read('witness-owners.json')}
    files.update({k:HERE.parents[1]/'fixtures'/path for k,path in EXTRA.items()})
    for lane in ['s6','s6w']:
        for path in (HERE.parent/lane).iterdir():
            if path.suffix in ('.cpp','.c','.h'):
                files[lane+'-'+path.name]=path
    require(len(files)==270,'span replay inventory drift')
    return files


def verify(guard, folder, probes):
    inventory()
    frames=read('witness-owners.json')
    removals=read('removals.json')
    files=files_to_probe()
    folder.mkdir()
    errors=[]
    for fixture,path in sorted(files.items()):
        label=fixture.replace('/','-')
        if path.suffix=='.cc':
            # span_probe recognizes C++ only by .cpp.
            copy=folder/(label+'.cpp')
            copy.write_bytes(path.read_bytes())
            path=copy
        if fixture in ('cpp/keyword', 'cpp/headerhead', 'cpp/headerfield'):
            # File-local probe. Supply the header prefix explicitly here.
            # The real two-file census is required separately in both native tests.
            copy=folder/path.name
            header = 'keyword.h' if fixture=='cpp/keyword' else 'fieldref.h'
            copy.write_bytes((HERE/header).read_bytes()+path.read_bytes())
            path=copy
        src=path.read_bytes()
        for mode,scope in [('root',['--root']),('functions',[])]:
            results=[]
            for side,probe in zip(('base','candidate'),probes):
                log=folder/f'{label}.{mode}.{side}'
                with log.open('xb') as out:
                    subprocess.run([*guard,probe,*scope,path],stdout=out,check=True)
                results.append(Counter(log.read_text().splitlines()))
            old,new=results
            expected=Counter()
            for ident,(token,_) in removals.items():
                name,byte=ident.split('@')
                if name!=fixture:
                    continue
                start=int(byte)
                end=start+len(token.encode())
                line=src[:start].count(b'\n')+1
                key=f'{line}\t{start}\t{end}\t"{token}"\t"{token}"'
                owners=frames[name]['owners']
                count=sum(int(lo)<=start<end<=int(hi) for lo,hi in
                          (o.split('..') for o in (owners[:1] if scope else owners[1:])))
                if count==0 or old[key]!=count:
                    errors.append(f'{fixture} {mode} base {key}: {old[key]} expected {count}')
                expected[key]=count
            if new+expected!=old:
                errors.append(f'{fixture} {mode} unexpected losses {old-(new+expected)}, excess {new+expected-old}')
            print(label,mode,sum(old.values()),sum(new.values()),sum(expected.values()))
    require(not errors,'\n'.join(errors))
    print('verified',len(files),'files at both scopes')


if __name__=='__main__':
    verify([sys.argv[1],'8'],Path(sys.argv[2]),sys.argv[3:5])
