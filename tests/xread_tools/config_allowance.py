"""Owner 2026-11-22 (option 1): S0c configuration outputs lost to a /tmp purge, not byte-reproducible.

Each listed artifact is skipped only at its exact frame hash; include closures and the label TU are
never exempt. This module is in the oracle module closure, and the ledger is pinned by hash below,
so the allowance is part of the oracle identity.
"""
import hashlib
import json
from pathlib import Path

LEDGER = Path(__file__).resolve().parent / 's2' / 'config_purge_allowance.json'
LEDGER_SHA256 = 'd794fceb2c7165381ec4db376e8e3d663ed9cd632b13d384e0d46de9360d6fa4'


def _load():
    data = LEDGER.read_bytes()
    if hashlib.sha256(data).hexdigest() != LEDGER_SHA256:
        raise ValueError('config purge allowance ledger changed')
    return {p: a['sha256'] for p, a in json.loads(data)['artifacts'].items()}


ALLOWANCE = _load()


def allowed(path, expected):
    return ALLOWANCE.get(str(path)) == expected
