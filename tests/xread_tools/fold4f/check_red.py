"""Accept only the specified behavioral failures on the selected RED snapshot."""
import sys
import xml.etree.ElementTree as ET

cases = ET.parse(sys.argv[1]).findall('.//testcase')
expected = {f'test_{name}[{disk}]': reason
            for disk in ('False', 'True')
            for name, reason in [('location_independent_v2', 'assert None == 2'),
                                 ('generator_never_retains_prior_entries', 'prior entries retained')]}
if sys.argv[2] == 'red':
    expected = {'test_full_lane_size_receipt': "KeyError: 'changes'",
                'test_certificate_indices_preserve_order': 'certificate IDs still stored',
                'test_skip_identical_comparison': 'identical inputs reran comparator',
                'test_single_mismatch_runs_both_comparisons[passed]': 'full comparison missing',
                'test_single_mismatch_runs_both_comparisons[lane]': 'full comparison missing'}
elif sys.argv[2] == 'red-round1':
    expected = {'test_delta_neutral_cross_owner_drift': 'accepted delta-neutral cross-owner drift'}
    for fault in ('missing-root', 'v1', 'missing-disabled', 'missing-lane'):
        expected[f'test_reference_preflight[{fault}]'] = 'observer ran before reference refusal'
    for field in ('owner_ledger_sha256', 'certificates_sha256', 'attributions_sha256',
                  'ledger_sha256', 'disabled_ledger_sha256'):
        expected[f'test_replay_digest_drift[{field}]'] = 'accepted replay digest drift'
    for disk in ('False', 'True'):
        expected[f'test_sidecar_digest_and_header[{disk}]'] = 'unbound sidecar'
assert len(cases) == len(expected)
for case in cases:
    reason = expected.pop(case.attrib['name'])
    assert reason in case.findtext('failure', ''), case.attrib['name']
assert not expected
