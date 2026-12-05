"""Independent byte control against the pre-edit native labeller in its own process."""
import json
from pathlib import Path
import sys

import frame_labeller
import oracle_cache
import truth_const

root = Path(sys.argv[1]).resolve()
for module in (frame_labeller, oracle_cache, truth_const):
    assert Path(module.__file__).resolve().parent == root
req = json.load(sys.stdin)
result = frame_labeller.inspect(req['lane'], req['file'], req['coverage'], req['classify'],
                                coverage_row=req['coverage_row'])
print(json.dumps({k:result[k] for k in (*oracle_cache.FIELDS, 'constant_attempts') if k in result}))
