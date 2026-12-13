"""The only changed contributions are the root and function copies of S135."""
from copy import deepcopy
from compare_layers import require
from observer_overlay import S7_BASE

CASE = 'cpp/s02_scope'
OWNERS = [('translation_unit',0,1276,None), ('function_definition',100,473,'s135')]
# Query discovery at capture 205..220, independently pinned by both adapter arms.
DISCOVERY = {'7dd3e6bbeb45b462aee8d8d519323ad5a815927a': {OWNERS[0]: 5, OWNERS[1]: 3}}
SPAN = dict(start=206,end=207,line=10,path='o')


def check_removals(before, after, rows):
    moved = [r for r in rows if r['before'] != r['after']]
    if before['lane'] != CASE:
        require(not moved, 'unexpected S7 change')
        return
    require(before['language']=='Cpp' and before['path']=='s02_scope.cpp'
            and before['sha256']=='13451623d16a62ce6574d70e0e751a4aec614c86dadafee81ac3bc16cdead04f'
            and [tuple(r['key']['owner']) for r in moved] == OWNERS, 'S135 owners or source')
    for row in moved:
        trace=row['candidate_trace']
        bid=trace['baseline_id']
        require(row['before']==dict(SPAN,duplicate=0) and row['after'] is None
                and row['family']=='builtin-conditional' and row['product']=='Resolved'
                and row['census_incomplete'] is False and trace['macro_calls']==[]
                and type(trace['version']) is int and trace['version']==1
                and bid['owner']==row['key']['owner'][1:3] and bid['capture']==[205,220]
                and bid['emitter']=='query.assign' and bid['emission']==0
                and type(bid['discovery']) is int and bid['discovery']==DISCOVERY[S7_BASE][tuple(row['key']['owner'])], 'invalid S135 record')
    expected=deepcopy(before)
    for owner in expected['owners']:
        if tuple(owner['owner']) in OWNERS:
            kept=[s for s in owner['spans'] if s['start']!=206]
            require(len(kept)+1==len(owner['spans']), 'S135 multiplicity')
            for i,s in enumerate(kept):
                if 'ordinal' in s:
                    s['ordinal']=i
            owner['spans']=kept
    require(expected==after,'other span or owner drift at S135')
