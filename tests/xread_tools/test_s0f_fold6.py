"""DFG range source guard and identity transport of raw keyword/ancestor spans."""
import copy
import json
import os
from pathlib import Path
import pytest
from test_s0f_fold5 import documents


def test_inventory_uses_producer_owner_lines():
    source = Path(__file__).with_name('corpus_driver.rs').read_text()
    inventory = source.split('fn inventory(')[1].split('fn forced(')[0]
    assert 'p.node_line_range(&n)' in inventory
    assert 'if i==0' in inventory  # root remains a separate whole-file observation


@pytest.mark.parametrize('text', ['obj', 'new', 'Object', 'int', 'return'])
def test_transport_raw_keyword_and_ancestor_multiset(text):
    from run_layers import transport
    catalogue, doc = documents()
    owner = catalogue[0]['owners'][0]
    owner['owner'] = [20, 80, 'm']
    raw = dict(start_byte=10, end_byte=10+len(text), line=1, text=text,
               path=dict(base=text, fields=[]))
    owner.update(allowed=[raw], spans=[raw, raw])
    observed = doc['files'][0]['owners'][0]
    observed.update(owner=['method_declaration', 20, 80, 'm'], spans=[
        dict(start=10, end=10+len(text), line=1, text=text, path=text, ordinal=i)
        for i in range(2)])
    assert transport(catalogue, doc)['files'][0]['owners'][0]['spans'] == [raw, raw]
    # Baseline union authorizes raw spans; arbitrary text/path/ranges still refuse.
    bad = copy.deepcopy(doc)
    bad['files'][0]['owners'][0]['spans'][0]['text'] = 'forged'
    with pytest.raises(ValueError, match='unknown arm span/path'):
        transport(catalogue, bad)


def test_complete_span_capture_sweep():
    from corpus_manifest import sha
    from fixture_root import fixture_root
    path = os.environ.get('XREAD_SPAN_SWEEP')
    if not path: pytest.skip('static assignment-capture sweep receipt required')
    result = json.loads(Path(path).read_text()); root = fixture_root()
    actual = {str(p.relative_to(root)) for lang in ('c', 'cpp', 'java')
              for p in (root/lang).iterdir() if p.is_file()}
    assert len(result['files']) == 134 and {r['path'] for r in result['files']} == actual
    assert result['counts'] == dict(c=55, cpp=46, java=33)
    assert all(sha((root/r['path']).read_bytes()) == r['sha256'] for r in result['files'])
    assert all(sha((Path(__file__).resolve().parents[2]/f).read_bytes()) == h
               for f, h in result['source_rule_sha256'].items())
    differences = [(r['path'], o['name'], o['line'], o['end_line'], c['line'])
                   for r in result['files'] for o in r['owners'] for c in o['excluded_ancestor_captures']]
    assert differences == [('java/w50_anonymous_class_method_body.java', 'm', 5, 8, 4)]


@pytest.mark.parametrize('lang,source,form,different', [
    ('java', 'class T {int f(){\n Object o=new Object(){\n int m(){return 1;}\n };return 0;}}', 'anonymous-class', True),
    ('java', 'class T {int f(){Object o=new Object(){int m(){return 1;}};return 0;}}', 'anonymous-class', False),
    ('java', 'class T {int f(){\n class L {int m(){return 1;}}\n return 0;}}', 'local-class', False),
    ('java', 'class T {void f(){Runnable r=()->{int x=1;};}}', 'lambda', False),
    ('cpp', 'int f(){\n struct L {\n int m(){return 1;}\n } l;return 0;}', 'local-class', True),
    ('cpp', 'int f(){auto l=[](){int x=1;return x;};return l();}', 'lambda', False),
    ('cpp', 'struct T {T() try {int z=1;} catch(...) {}};', 'function-try-block', False),
    ('cpp', 'struct T {int x; T(int y):x(y){int z=y;}};', 'member-initializer-list', False),
    ('c', 'int f(){\n int g(){int x=1;return x;}\n return g();}', 'nested-function', False),
])
def test_nested_capture_classes(lang, source, form, different):
    folder = os.environ.get('XREAD_SWEEP_GRAMMARS')
    if not folder: pytest.skip('cached grammar libraries required')
    from sweep_l2_owners import languages
    from sweep_owner_spans import inspect_spans, queries
    row = inspect_spans(source.encode(), lang, languages(folder)[lang],
                        *queries(Path(__file__).resolve().parents[2])[lang])
    assert not row['parse_error']
    assert form in {f['form'] for f in row['forms']}
    assert any(o['excluded_ancestor_captures'] for o in row['owners']) == different
    if form == 'lambda': assert len(row['owners']) == 1
    if form == 'anonymous-class' and '\n' not in source:
        assert next(o for o in row['owners'] if o['name'] == 'm')['same_line_ancestor_captures']
