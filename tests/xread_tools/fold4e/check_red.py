import sys
from xml.etree import ElementTree as ET

suite = ET.parse(sys.argv[1]).getroot().find('testsuite')
assert sys.argv[2] == '1'
assert [int(suite.attrib[k]) for k in ('tests','failures','errors','skipped')] == [2,2,0,0]
messages = {'test_failed_constant_attempt_is_replayed':'nonzero semantic attempt was inspected twice',
            'test_failed_attempt_lock_certificate_bytes':'failed-attempt certificate re-inspected labels'}
for case in suite.findall('testcase'):
    assert messages.pop(case.attrib['name']) in case.findtext('failure')
assert not messages
print('pre-4e: both expected cache misses reproduced')
