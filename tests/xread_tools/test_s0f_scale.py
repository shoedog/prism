"""Optional local scale fixture supplied by the controller; never invokes Prism."""
import json
import os
from pathlib import Path
import resource
import sys
import time
import pytest


def test_controller_redis_streaming():
    root=Path(os.environ.get('XREAD_S0F_SCALE_RECEIPTS','/private/tmp/xread-s0f/controller/redis/redis'))
    if not (root/'candidate/flow.jsonl').exists():pytest.skip('controller Redis observations unavailable')
    out=Path(os.environ.get('XREAD_S0F_SCALE_OUT','/private/tmp/xread-s0f/fold1/redis-ledger.json'))
    if out.exists():pytest.skip('immutable scale receipt exists; choose fresh XREAD_S0F_SCALE_OUT to rerun')
    from stream_layers import compare_paths
    start=time.monotonic()
    result=compare_paths(root/'base',root/'candidate',root/'candidate',dict(accepted=True,ledger=[]),[],out)
    peak=resource.getrusage(resource.RUSAGE_SELF).ru_maxrss*(1 if sys.platform=='darwin' else 1024)
    receipt=dict(elapsed_seconds=time.monotonic()-start,peak_rss_bytes=peak,scope='Python comparator only; controller-produced identical-input observations',**result)
    out.with_suffix('.measurement.json').write_text(json.dumps(receipt,indent=2)+'\n')
    assert result['ledger']==[] and result['owners']>0 and result['exact_call_parity']=='pass'
    assert peak<1_500_000_000


def test_controller_redis_compact_projection():
    from functools import lru_cache
    from stream_layers import rows,compare_paths
    from compare_layers import encoded
    from corpus_manifest import KEY
    root=Path(os.environ.get('XREAD_S0F_SCALE_RECEIPTS','/private/tmp/xread-s0f/controller/redis/redis'))
    if not (root/'candidate/flow.jsonl').exists():pytest.skip('controller Redis observations unavailable')
    out=Path(os.environ.get('XREAD_S0F_COMPACT_OUT','/private/tmp/xread-s0f/fold1/redis-compact-ledger.json'))
    if out.exists():pytest.skip('immutable compact scale receipt exists; choose fresh XREAD_S0F_COMPACT_OUT')
    dest=Path(str(out)+'.fixture');dest.mkdir();source=root/'candidate';ids={}
    for name in ('run.json','owners.jsonl','exact-calls.json'):(dest/name).symlink_to(source/name)
    with (dest/'owner-table.jsonl').open('x') as table:
        for f in rows(source/'owners.jsonl'):
            for o in f['owners'] or []:
                key={k:o['owner'] if k=='owner' else f[k] for k in KEY};i=len(ids);ids[encoded(key)]=i
                table.write(encoded(dict(id=i,key=key))+'\n')
    @lru_cache(maxsize=4096)
    def owner(key):return ids[key]
    with (dest/'flow.jsonl').open('x') as flow:
        for edge in rows(source/'flow.jsonl'):
            edge['owners']=[owner(encoded(k)) for k in edge['owners']];flow.write(encoded(edge)+'\n')
    old=(source/'flow.jsonl').stat().st_size
    compact=sum((dest/n).stat().st_size for n in ('flow.jsonl','owner-table.jsonl'))
    assert compact<old*.45
    start=time.monotonic()
    result=compare_paths(root/'base',dest,dest,dict(accepted=True,ledger=[]),[],out)
    peak=resource.getrusage(resource.RUSAGE_SELF).ru_maxrss*(1 if sys.platform=='darwin' else 1024)
    out.with_suffix('.measurement.json').write_text(json.dumps(dict(elapsed_seconds=time.monotonic()-start,peak_rss_bytes=peak,legacy_flow_bytes=old,compact_flow_bytes=(dest/'flow.jsonl').stat().st_size,owner_table_bytes=(dest/'owner-table.jsonl').stat().st_size,scope='Python format projection and comparison; not Rust emitter execution',**result),indent=2)+'\n')
    assert result['ledger']==[] and result['owners']==12451 and result['cross_owner_edges']==57902
    assert peak<1_500_000_000
