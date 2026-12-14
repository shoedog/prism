"""Survey memory topology guards (static only) and unchanged Python wire compatibility."""
import copy
import json
import os
from pathlib import Path
import pytest
from arm_transport import build, validate
from stream_json import events
from test_arm_transport import fixture

# S7 can run from a detached fold directory without the usual sibling checkout.
ARM = Path(os.environ.get('XREAD_S0F_REFARM', Path(__file__).resolve().parents[3] / 'prism-818-refarm'))
ARM = ARM / 'src/data_flow/build/xread_survey.rs'


@pytest.mark.parametrize('forbidden', [
    'files: Option<Value>', 'serde_json::from_slice(&std::fs::read',
    'let base = inventory(files,census)', 'serde_json::to_vec(&base)',
    'candidates.iter().filter', '.iter().find(|b| b["file"]',
    '.iter().find(|f| f["file"]', '.iter().find(|o| o["owner"]',
])
def test_no_whole_scope_or_linear_owner_state(forbidden):
    # This catches the inherited implementation shape, not a measured RSS bound.
    assert forbidden not in ARM.read_text()


@pytest.mark.parametrize('reverse', [False, True])
@pytest.mark.parametrize('fault', [None, 'missing-owner', 'unknown-span', 'duplicate-file', 'selection'])
def test_v1_transport_stream_compatibility(tmp_path, reverse, fault):
    rows = fixture()
    doc = build(rows, rows, [])
    if fault == 'missing-owner': doc['files'][0]['owners'] = []
    if fault == 'unknown-span': doc['files'][0]['owners'][0]['spans'][0]['text'] = 'forged'
    if fault == 'duplicate-file': doc['files'].append(copy.deepcopy(doc['files'][0]))
    if fault == 'selection': doc['selected'].reverse()
    if reverse: doc = dict(reversed(list(doc.items())))
    path = tmp_path / 'v1.json'
    path.write_text(json.dumps(doc, ensure_ascii=True))
    actual = {}
    for key, kind, value in events(path):
        if kind == 'array': actual[key] = []
        elif kind == 'item': actual[key].append(value)
        else: actual[key] = value
    assert actual == doc
    if fault:
        with pytest.raises(ValueError): validate(actual, rows)
    else:
        assert validate(actual, rows) == doc
