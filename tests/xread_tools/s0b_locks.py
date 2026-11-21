"""S0b immutable inputs. Updating a digest requires a recorded review reason."""
import hashlib
import json
from collections import Counter
from pathlib import Path

PLAN_SHA256 = '25cf28b5bcee33e4a06a973d9be246ef7f4b9861bcd2c2f466a201d598f7e379'
HASHES = {
    # Decision 19: the exact three authored PINs, owner-local removals and state pairs.
    's1a_l2_decision19.v1.json': '1b90c9c196fa3ebc573bf22c69ce81958ab681b24dde320de44a145dee1ee81e',
    # Decision 18: exactly two macro obligations move S1a -> S1m; total stays 249.
    'slice_allocation.json': '697b734094126bc7f0b3a03747a1dfe3bcf7f7172e5a46fd94a7e1ca5b783293',
    # S1p fold 2: authorized owner-line observation correction; see baseline provenance.
    'positions_baseline.json': 'f45b24427f04f87052cbc6c687360cb529839a199e7a9c883d119b8e2049c3c8',
    'l2_allocation.json': 'f811943f7bd901b9eba5a5b9b4a9e04e4bb58cc35586ed67a6c8242325a8733b',
}
# Decision 18 amends the pinned historical plan; all 249 obligations remain allocated.
COUNTS = dict(S1a=76, S1m=2, S2=71, S3a=16, S3b=53, S4a=13, S4b=11, S5=5, S6=1, S7=1)


def validate_allocation(doc):
    if doc['plan_sha256'] != PLAN_SHA256 or Counter(doc['allocations'].values()) != COUNTS:
        raise ValueError('allocation PLAN hash or slice counts changed')


def validate_lock(name, raw):
    if name in HASHES and hashlib.sha256(raw).hexdigest() != HASHES[name]:
        raise ValueError(f'{name}: frozen SHA-256 changed; record reason before updating lock')
    doc = json.loads(raw)
    if name == 'slice_allocation.json': validate_allocation(doc)
    return doc


def load_lock(name):
    return validate_lock(name, Path(__file__).with_name(name).read_bytes())
