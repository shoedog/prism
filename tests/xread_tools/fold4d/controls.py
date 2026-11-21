"""Pin historical overlays and check failure mechanisms as well as pytest totals."""
from hashlib import sha256
from pathlib import Path
import sys
from tempfile import TemporaryDirectory
import xml.etree.ElementTree as ET

ROOT = Path('/private/tmp/xread-s1a')
TOOLS = Path(__file__).resolve().parents[1]
PINS = {
    'fold4/certify_families.py': '913cd288d7270ff6f8297cca4be230a24a243a1a050aef967cbefdc0acbd654d',
    'fold4/frame_labeller.py': '3ac472eaa277f30d7a1cc758c49c0fcf387d7084d89203ce38d7c026a66926b9',
    'fold4b/pre4b/tests/xread_tools/certify_families.py': 'd86e53bf5bfcf09df03669d1595b3ab7483065643b099f4f7f02f578a1979862',
    'fold4b/pre4b/tests/xread_tools/profile_certify.py': '76e0f95320356e7414fb677fad05df4b987f48033415670dd2b859432101eec1',
    'fold4b/post-4b-tooling.tgz': 'e9146858d3267bec969e14bf59154575c6f3a159021a1c47d925e78ff73a44c8',
    'fold4c/post-4c-tooling.tgz': 'b9d6d873f30121a4605d940d63069ac35f0c2a0defc1a1df30bdf9fb1884fefe',
}
REASONS = {
    'red4': {'no_replay_or_deepcopy': 'unexpected population replay', 'java_strict_superset': 'B.java',
             'oracle_linear_row_visits': '285 <=', 'streams_before_advancing': 'unexpected population replay',
             'edited_unsampled_geometry': 'geometry eligibility/sample differs', 'refresh_visits_rows_once': '1224 <='},
    'red4b': {'invalid_jobs': 'unrecognized arguments: --jobs', 'pool_module_bound': 'oracle_pool.py'},
    'red4c': {'cli_cache_bytes': 'unrecognized arguments: --oracle-cache', 'cli_spools_population': 'retained the decoded population',
              'cache_authority_binds_modules': 'KeyError'},
    'red4d': {'warm_hit_no_native_calls': 'warm lookup dispatched native work',
              'unread_environment': 'unread environment fragmented the key', 'default_sample': 'fresh-sample default: 64',
              'constant_global': 'global visits per certificate:', 'one_comparison_authority': 'authority computations: 6'},
}


def red4(out):
    import pytest
    from profile_certify import snapshot_overlay, snapshot_tool
    old = ROOT/'fold4'
    with TemporaryDirectory(dir=out) as directory:
        overlay = Path(directory)
        snapshot_overlay(old/'certify_families.py', overlay)
        sys.path.insert(0, directory)
        tool = snapshot_tool(overlay)
        assert Path(tool.__file__).resolve() == old/'certify_families.py'
        assert Path(tool.frame_labeller.__file__).resolve() == old/'frame_labeller.py'
        sys.modules['certify_families'] = tool
        selector = ('no_replay_or_deepcopy or java_strict_superset or oracle_linear_row_visits or '
                    'refresh_visits_rows_once or streams_before_advancing or edited_unsampled_geometry')
        return pytest.main(['-q', '-p', 'no:cacheprovider', str(TOOLS/'test_s1a_fold4.py'), '-k', selector,
                            '--basetemp='+str(out/'red4-tmp'), '--junitxml='+str(out/'red4.xml')])


def check(xml, rc, expected):
    suite = ET.parse(xml).getroot().find('testsuite')
    tests, failures, errors, skipped = (int(suite.get(k)) for k in ('tests','failures','errors','skipped'))
    print(f'{xml.stem} tests={tests} failures={failures} errors={errors} skipped={skipped} exit={rc}')
    assert tests > skipped and errors == 0 and failures == expected and rc == int(expected > 0)
    if expected:
        assert tests == expected and skipped == 0
        for case in suite.findall('testcase'):
            fragment, = [v for k,v in REASONS[xml.stem].items() if k in case.get('name')]
            assert fragment in case.findtext('failure'), (case.get('name'), fragment)
    elif xml.stem == 'pre4d-bytes':
        assert (tests, skipped) == (2, 0)


if __name__ == '__main__':
    if sys.argv[1] == 'pins':
        for name, expected in PINS.items():
            assert sha256((ROOT/name).read_bytes()).hexdigest() == expected, name
    elif sys.argv[1] == 'red4':
        sys.exit(red4(Path(sys.argv[2])))
    else:
        check(Path(sys.argv[2]), int(sys.argv[3]), int(sys.argv[4]))
