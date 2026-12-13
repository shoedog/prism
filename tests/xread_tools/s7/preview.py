"""Prospective manifests only. The controller publishes after a fresh receipt."""
from pathlib import Path
import sys

if not __package__:
    sys.path.insert(0,str(Path(__file__).resolve().parents[1]))
from compare_layers import require
from corpus_manifest import write_new
from s0b_locks import load_lock
from s2_controls import staging


def preview():
    manifest=load_lock('completed_slices.json')
    require(manifest['completed']==['S1a','S1m','S2','S3a','S3b','S4a','S4b','S5','S6']
            and manifest['required_before_admission']==['S7'] and 'admission_s7' not in manifest,
            'wrong pre-admission state')
    manifest['completed'].append('S7')
    manifest['required_before_admission']=[]
    previous=load_lock('l2_routes.json')
    require(previous==staging('S6w') and previous['rows']['S135']=='main','stale S6w routes')
    previous['completed'].append('S7')
    previous['rows']['S135']='fixed'
    require(staging('S7')==previous,'unexpected S7 route change')
    return manifest,previous


if __name__=='__main__':
    manifest,route=preview()
    run=Path(sys.argv[1])
    write_new(run/'candidate-completed_slices.json',manifest)
    write_new(run/'candidate-l2_routes.json',route)
