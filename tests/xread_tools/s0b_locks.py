"""S0b immutable inputs. Updating a digest requires a recorded review reason."""
import hashlib
import json
from collections import Counter
from pathlib import Path

PLAN_SHA256 = '25cf28b5bcee33e4a06a973d9be246ef7f4b9861bcd2c2f466a201d598f7e379'
HASHES = {
    # S5 round 1 binds both Guava use-line collapses and their three gains.
    'use_line_witnesses.v1.json': '65345bffac7c947a15d9dfeab76cb5b47e756da3c478b93ba4a43df811e30b03',
    # S5 profile installation binds the 22 CPython loop-kill witnesses in s5/UNEXPLAINED.md.
    'loop_kill_witnesses.v1.json': '48bf9192d021315f038705104dc7514fe495878ef4b3ad6efdf33117f23e8a6d',
    # Decision 33 binds 18 C-family source occurrences and both owners of each.
    's5_c_frame_allowance.v1.json': '3fc28969dacb66a5e6ec536c59afcaa4b17b5d6bbcd336078a7bc6dfe2102c2b',
    's5_l2_t064.v1.json': 'b23e61debf0d9db2a03ddd96013039c12fda5cac9bd3644090da48786b8197f6',
    # Decision 28 preserves S071's main edge and binds the replacement parameter edge.
    's4a_l2_decision28.v1.json': '958b666240706bfeaeb4766299adc68027e7b2539284c57005b34388bf7a5125',
    's4a_l2_w032.v1.json': '5a439167161c08640e4dc7d294d4bd2a7bf208e621b9c4735badbc0efdc55b50',
    # S4b applies decision 28 to S073B at the same two pointer endpoints.
    's4b_l2_s073b.v1.json': '09ec40e05c6e6818f0e0bcac1e3c3d4dae37232c38caa0b4ad1568e264b6d8ad',
    # Decision 19: the exact three authored PINs, owner-local removals and state pairs.
    's1a_l2_decision19.v1.json': '1b90c9c196fa3ebc573bf22c69ce81958ab681b24dde320de44a145dee1ee81e',
    # Decision 25 binds the anonymous-field reads and their two Java PIN transitions.
    's3b_l2_decision25.v1.json': '44bc9fbc9841340b2a8e3978e05da8b027488ee6c8f7c40c00a17ef5ad9d20b6',
    # Decisions 18 and 20 preserve all 249 historical RED IDs, including the four deferrals.
    'slice_allocation.json': '65915c0750c55fd7b9d650ad1b9c15d7c8f03e159b05180d41d3f7addff0affb',
    # S1p fold 2: authorized owner-line observation correction; see baseline provenance.
    'positions_baseline.json': 'f45b24427f04f87052cbc6c687360cb529839a199e7a9c883d119b8e2049c3c8',
    'l2_allocation.json': 'f811943f7bd901b9eba5a5b9b4a9e04e4bb58cc35586ed67a6c8242325a8733b',
}
# The deferred bucket is outside the deliverable slices.
COUNTS = dict(S1a=76, S1m=2, S2=67, S3a=16, S3b=53, S4a=13, S4b=11, S5=5, S6=1, S7=1)
COUNTS['DEFERRED-818-REF'] = 4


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


def w032_record(root=None):
    # The verifier can receive an original-main fixture inventory that predates
    # the decision. Its own versioned obligation still authenticates both states.
    if root is None:
        root = Path(__file__).resolve().parents[1] / 'fixtures' / 'dfg_xread'
    name = 's4a_l2_w032.v1.json'
    return validate_lock(name, (root / name).read_bytes())['rows']['W032']


def historical_w032_source(root, source):
    """Reverse the one authored comment amendment and verify both full-file digests."""
    record = w032_record(root)
    new = ('exact:GREEN/control:' + record['authored']['why']).encode()
    old = ('killed:PIN/pin:' + record['annotation']['why']).encode()
    if (hashlib.sha256(source).hexdigest() != record['source_sha256']
            or len(new) != len(old) or source.count(new) != 1):
        raise ValueError('W032 source amendment drift')
    historical = source.replace(new, old)
    if hashlib.sha256(historical).hexdigest() != record['historical_source_sha256']:
        raise ValueError('W032 historical source amendment drift')
    return historical
