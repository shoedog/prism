"""Replay the original arm control and inspect the admitted S5 gain on both arms."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys

T = Path(__file__).resolve().parents[1]
FIXTURE = T.parent/'fixtures/xread_arm'


def verify(run):
    # check_arm.py's full mode tests the S0d premises on main (a.c line 2 `sizeof(o = 1)` defining o),
    # which S4a fixed on purpose; on the S6 base only its identity and rejection checks apply.
    probes = {}
    for side in ('base','arm','candidate'):
        receipt = json.loads((run/(side+'-driver')/'build-inputs.json').read_bytes())
        command = list(receipt['commands'][-1])
        source, = (i for i,v in enumerate(command) if v.endswith('/corpus_driver.rs'))
        probe = run/(side+'-arm-probe')
        command[source], command[command.index('-o')+1] = str(T/'arm_probe.rs'), str(probe)
        subprocess.run(command,check=True,env=dict(os.environ,**receipt['build_env']))
        probes[side] = probe
    subprocess.run([sys.executable,T/'check_arm.py','--base',probes['base'],'--arm',probes['arm'],
                    '--out',run/'arm-fixture','--repo',FIXTURE,'--identity-only'],check=True)
    byte = (FIXTURE/'b.c').read_bytes().index(b'o++')
    for side, count in (('base',1),('candidate',1)):
        doc = json.loads(subprocess.check_output([probes[side],FIXTURE],env=dict(os.environ,PRISM_EDGES_BYTES='1')))
        found = [s for path,start,end,spans in doc['spans'] if path == 'b.c' for s in spans
                 if s[:3] == [3,byte,byte+1] and s[3] == dict(base='o',fields=[])]
        if len(found) != count:
            raise ValueError(f'{side} b.c line 3: {found}')
        print(side, 'b.c', byte, found)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('run',type=Path)
    verify(parser.parse_args().run)
