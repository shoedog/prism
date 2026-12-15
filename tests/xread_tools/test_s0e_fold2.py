"""Closed round-two regressions: label-free eligibility and GNU arm refusal."""
import pytest
from test_s0e import fixture, inputs
from test_s0e_fold1 import certified


@pytest.mark.parametrize('suffix', ['.c', '.cc'])
@pytest.mark.parametrize('source,arms', [
    ('int f(int o,int q){int n=sizeof(n)?o:q; int m=o; return n+m;}', ('?o', ':q')),
    ('int f(int o,int q,int n){int s=0; for(int i=0;i<n;i++) s+= i<3 ? o : q; int plain=o; return s+plain;}', ('? o', ': q'))])
def test_refused_geometry_is_label_free_and_matches_certify(tmp_path, monkeypatch, suffix, source, arms):
    lab,lane,f,cov=fixture(tmp_path,suffix,source)
    classifier=lab.CClassifier
    def forbidden(*args, **kwargs):
        pytest.fail('geometry must not read correctness labels')
    monkeypatch.setattr(lab,'CClassifier',forbidden)
    geometry=lab.inspect(lane,f,cov,False)
    assert geometry['status']=='valid' and geometry['labels']==[]
    assert geometry.get('refused_conditions')
    assert all((source.index(arm)+len(arm)-1,source.index(arm)+len(arm)) not in geometry['mapped'] for arm in arms)
    assert (source.index('=o')+1,source.index('=o')+2) in geometry['mapped']
    monkeypatch.setattr(lab,'CClassifier',classifier)
    labelled=lab.inspect(lane,f,cov,True)
    assert labelled['status']=='valid' and geometry['mapped']==labelled['mapped']
    assert any(o['start']==source.index('=o')+1 and o['label']=='READ' for o in labelled['labels'])


@pytest.mark.parametrize('full', [False, True])
@pytest.mark.parametrize('source,arm', [
    ('int f(int o,int q){int n=sizeof(n)?o:q; int m=o; return n+m;}', '?o'),
    ('int f(int o,int q,int n){int s=0; for(int i=0;i<n;i++) s+= i<3 ? o : q; int plain=o; return s+plain;}', '? o')])
def test_refused_removal_does_not_fail_passing_family(tmp_path, full, source, arm):
    c,lane,cov,rows,item=inputs(tmp_path,source)
    refused=item(source.index(arm)+len(arm)-1,'c-value')
    ordinary=item(source.index('=o')+1,'c-value')
    lock=c.prepare([refused,ordinary],[lane],{'test':cov},818)
    assert lock['eligibility'][c.identity(refused)]['labellable'] is False
    assert lock['eligibility'][c.identity(ordinary)]['labellable'] is True
    if full:
        lock=c.prepare([refused,ordinary],[lane],{'test':cov},818,full=['c-value'],escalation_of=lock['sha256'])
    out=certified(c,lock,lane,cov)
    assert out['accepted'] and out['groups'][0]['gate']=='pass'
    assert out['groups'][0]['N']==out['groups'][0]['n']==1
    assert out['groups'][0]['refusals']==0
    assert [r['disposition'] for r in out['ledger']]==['rule-certified, unsampled','certified']


@pytest.mark.parametrize('condition', ['1', '0', 'c', 'sizeof(n)'])
def test_gnu_unsupported_arms_cannot_certify_update_gain(tmp_path, condition):
    source=f'int f(int o,int c){{int m=o;int n={condition}?:o++;return n+m;}}'
    c,lane,cov,rows,item=inputs(tmp_path,source)
    gain=item(source.index('o++'),'plain-update',False)
    lock=c.prepare([gain],[lane],{'test':cov},818)
    out=certified(c,lock,lane,cov)
    assert not out['accepted']
    assert lock['eligibility'][c.identity(gain)]['labellable'] is False
    assert out['ledger'][0]['disposition']=='invalid-oracle'
    assert out['ledger'][0]['oracle']['labels']==[]


@pytest.mark.parametrize('fail', [False, True])
@pytest.mark.parametrize('suffix', ['.c', '.cc'])
def test_gnu_refusal_is_arm_local_even_on_probe_exception(tmp_path, monkeypatch, fail, suffix):
    source='int f(int o,int c){int m=o;int n=c?:o++;int live=c?o:o++;return n+m+live;}'
    lab,lane,f,cov=fixture(tmp_path,suffix,source)
    if fail:
        def unavailable(*args, **kwargs):
            raise OSError('constant compiler unavailable')
        monkeypatch.setattr(lab,'constant_conditions',unavailable)
    geometry=lab.inspect(lane,f,cov,False)
    labelled=lab.inspect(lane,f,cov,True)
    assert geometry['status']==labelled['status']=='valid'
    assert geometry['mapped']==labelled['mapped']
    assert (source.index('o++'),source.index('o++')+1) not in geometry['mapped']
    assert not any(o['start']==source.index('o++') for o in labelled['labels'])
    assert any(o['start']==source.index('=o')+1 and o['label']=='READ' for o in labelled['labels'])
    if not fail:
        assert any(o['start']==source.rindex('o++') and o['label']=='WRITE' for o in labelled['labels'])
