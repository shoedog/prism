"""Family-reachable census inputs, including foreign-only manifest drift."""
import pytest
from family_scope import validate_census
from test_s0f_r1 import scope_proof


def census(family):
    identity=dict(lane='test',frame='f',driver='d',family=family,family_inventory='i')
    c=scope_proof(identity)['census']
    for side in ('full_inputs','family_inputs'):
        c[side].update(manifest_hashes={'c-census:aggregate':'same','js_paths_occupancy':'same'},
                       excluded_manifest_entries=['js_paths_occupancy'] if family==['C','Cpp'] else
                       ['c-census:aggregate','js_paths_occupancy'])
    return identity,c


@pytest.mark.parametrize('family',[['C','Cpp'],['Java']])
@pytest.mark.parametrize('change',['js-value','js-added','js-removed','scope'])
def test_foreign_manifest_drift_accepted(family,change):
    identity,c=census(family);full=c['full_inputs']
    if change=='js-value':full['manifest_hashes']['js_paths_occupancy']='different'
    if change=='js-added':
        full['manifest_hashes']['js_paths_config']='added'
        full['excluded_manifest_entries']=sorted(full['excluded_manifest_entries']+['js_paths_config'])
    if change=='js-removed':
        del full['manifest_hashes']['js_paths_occupancy']
        full['excluded_manifest_entries'].remove('js_paths_occupancy')
    if change=='scope':full['census_digest'][0]='foreign-manifest-derived-scope'
    assert validate_census(identity,c,c['family_inputs']['census_digest'])==([],[])


@pytest.mark.parametrize('change',['c-value','c-added','c-removed','macro','include','binding',
                                   'missing-exclusions','wrong-exclusions','bad-digest','bad-manifests'])
def test_relevant_drift_refused(change):
    identity,c=census(['C','Cpp']);full=c['full_inputs']
    if change=='c-value':full['manifest_hashes']['c-census:aggregate']='different'
    if change=='c-added':full['manifest_hashes']['c-census:other']='added'
    if change=='c-removed':del full['manifest_hashes']['c-census:aggregate']
    if change=='macro':full['census_digest'][1]='different'
    if change=='include':full['include_texts']=[['header.h','different']]
    if change=='missing-exclusions':del full['excluded_manifest_entries']
    if change=='wrong-exclusions':full['excluded_manifest_entries']+=['c-census:aggregate']
    if change=='bad-digest':full['census_digest']=[]
    if change=='bad-manifests':full['manifest_hashes']=[]
    expected=['scope','macros'] if change!='binding' else ['stale','macros']
    with pytest.raises(ValueError):validate_census(identity,c,expected)


@pytest.mark.parametrize('change',['manifest','macro','include'])
def test_java_excludes_c_inputs(change):
    identity,c=census(['Java'])
    if change=='manifest':c['full_inputs']['manifest_hashes']['c-census:aggregate']='foreign C drift'
    if change=='macro':c['full_inputs']['census_digest'][1]='foreign C drift'
    if change=='include':c['full_inputs']['include_texts']=[['foreign.h','different']]
    assert validate_census(identity,c,c['family_inputs']['census_digest'])==([],[])
