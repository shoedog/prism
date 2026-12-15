"""Run S0g consumer commands serially, with explicit nonempty libtest evidence."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess

HERE=Path(__file__).resolve().parent
# Row PASS covers only the cargo commands; these gates run separately and must be reported beside it.
SUPPLEMENTAL=['verify_cache.py','consumer_parity.py','consumer_interventions.py','verify_downstream.py (T073)']


def assess(output,code,required):
    tests=re.findall(r'^test (\S+) \.\.\. (ok|FAILED|ignored)(?:[ ,].*)?$',output,re.M)
    summaries=re.findall(r'^test result: \w+\. (\d+) passed; (\d+) failed; (\d+) ignored;',output,re.M)
    totals=dict(zip(('passed','failed','ignored'),map(sum,zip(*(map(int,s) for s in summaries))))) if summaries else {}
    names=[n for n,_ in tests];observed={n:s for n,s in tests}
    missing=sorted(n for n in set(required) if observed.get(n) not in ('ok','FAILED'))
    admissible=bool(required and tests and summaries and totals.get('passed',0)+totals.get('failed',0)) and len(names)==len(set(names)) and totals==dict(passed=sum(s=='ok' for _,s in tests),failed=sum(s=='FAILED' for _,s in tests),ignored=sum(s=='ignored' for _,s in tests))
    # A witnessed assertion failure is FAIL; absence/ignored controls never earn credit.
    status='INADMISSIBLE' if not admissible or missing else 'FAIL' if code or totals['failed'] else 'PASS'
    return dict(status=status,tests=[dict(name=n,result=s) for n,s in tests],totals=totals,missing=missing,returncode=code)


def run_row(row,checkout,binaries,out):
    out.mkdir(parents=True,exist_ok=False);results=[]
    for i,command in enumerate(row['commands']):
        argv=command['argv'];target='lib' if '--lib' in argv else argv[argv.index('--test')+1]
        actual=list(argv)+['--','--test-threads=1'];binary=None
        if binaries:
            binary=Path(binaries[target]).resolve(strict=True)
            actual=[str(binary),argv[-1],'--test-threads=1']
        env={k:v for k,v in os.environ.items() if not k.startswith('PRISM_XREAD_SURVEY_')}
        proc=subprocess.run(actual,cwd=checkout,stdin=subprocess.DEVNULL,capture_output=True,text=True,env=dict(env,CARGO_TERM_COLOR='never'))
        (out/f'{i}.stdout').write_text(proc.stdout);(out/f'{i}.stderr').write_text(proc.stderr)
        result=assess(proc.stdout,proc.returncode,command['witnesses']+command['negative_controls'])
        if 'expected_tests' in command and sum(result['totals'].values())!=command['expected_tests']:result.update(status='INADMISSIBLE',error=f"selected {sum(result['totals'].values())} tests, expected {command['expected_tests']}")
        result.update(argv=actual,requested_argv=argv,binary_sha256=hashlib.sha256(binary.read_bytes()).hexdigest() if binary else None)
        results.append(result)
    return dict(id=row['id'],status='PASS' if all(r['status']=='PASS' for r in results) and results else 'INADMISSIBLE' if any(r['status']=='INADMISSIBLE' for r in results) or not results else 'FAIL',commands=results)


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--checkout',type=Path,required=True);p.add_argument('--out',type=Path,required=True)
    p.add_argument('--matrix',type=Path,default=HERE/'consumer_matrix.json');p.add_argument('--row',action='append')
    p.add_argument('--binaries',type=Path,help='JSON map: lib/ast/integration/reasoning/navigation/mcp -> test executable')
    p.add_argument('--product-slice','--slice',choices=('S2','S3a','S3b','S4a','S4b','S5','S6','S6w','S7'))
    a=p.parse_args();matrix=json.loads(a.matrix.read_text())['rows']
    selected=[r for r in matrix if not a.row or r['id'] in a.row]
    if not selected or (a.row and set(a.row)!={r['id'] for r in selected}):p.error('empty/unknown row selection')
    a.out.mkdir(parents=True,exist_ok=False)
    (a.out/'run.json').write_text(json.dumps(dict(checkout=str(a.checkout.resolve(strict=True)),matrix=str(a.matrix.resolve()),matrix_sha256=hashlib.sha256(a.matrix.read_bytes()).hexdigest(),row_pass_excludes=SUPPLEMENTAL,
        **({'product_slice':a.product_slice} if a.product_slice else {})),indent=2)+'\n')
    binaries=json.loads(a.binaries.read_text()) if a.binaries else {}
    results=[]
    for row in selected:
        try:result=run_row(row,a.checkout.resolve(strict=True),binaries,a.out/row['id'])
        except (OSError,ValueError,KeyError) as error:result=dict(id=row['id'],status='INADMISSIBLE',error=str(error))
        results.append(result)
        (a.out/'consumers.json').write_text(json.dumps(results,indent=2)+'\n')
        print(row['id'],result['status'],flush=True)
    return int(any(r['status']!='PASS' for r in results))


if __name__=='__main__':raise SystemExit(main())
