"""Owner decisions 11/12: syntax-qualified policy and negative controls."""
import json
from pathlib import Path

import pytest
import verdict
import truth


@pytest.mark.parametrize('role', ['lambda-write-copy', 'lambda-write-ref'])
@pytest.mark.parametrize('form,decl,want', [
    ('assignment', False, 'must-define'), ('partial-write', True, 'keep-as-today'),
    ('plain-update', True, 'must-define'), ('plain-update', False, 'keep-as-today'),
    ('path-update', True, 'keep-as-today'),
])
def test_capture_mode_does_not_decide_write(role, form, decl, want):
    key = verdict.policy_key('WRITE', role, context={'form': form, 'declaration': decl})
    assert verdict.decision(verdict.load_policy(), key) == want


@pytest.mark.parametrize('label', ['READ', 'ESCAPE'])
@pytest.mark.parametrize('target,want', [(True, 'keep-as-today'), (False, 'must-not-define')])
def test_callee_object_syntax(label, target, want):
    key = verdict.policy_key(label, 'callee-object', context={'target': target})
    assert verdict.decision(verdict.load_policy(), key) == want


@pytest.mark.parametrize('kind', ['sizeof-or-alignof','decltype','typeof','noexcept',
                                '_Generic-controlling','builtin-constant-p','requires'])
@pytest.mark.parametrize('label', ['READ','ESCAPE','WRITE','NONVAR'])
def test_never_evaluated_defines_nothing(kind, label):
    assert verdict.decision(verdict.load_policy(), 'UNEVAL|uneval-operand|'+kind+':'+label) == 'must-not-define'


def test_type_dependent_and_unsettled_controls():
    t = verdict.load_policy()
    for label in ('READ','ESCAPE','WRITE','NONVAR'):
        assert verdict.decision(t,'UNEVAL|uneval-operand|typeid-glvalue:'+label) == 'keep-as-today'
    assert verdict.decision(t, 'UNEVAL|uneval-operand|sizeof-pointer-bound:WRITE') == 'must-not-define'
    for key in ('WRITE|lambda-write-copy', 'WRITE|lambda-write-ref'):
        assert verdict.decision(t,key) == 'undecided'


def test_inventory_has_explicit_entries():
    # Frozen inventory keys are vendored as data so this check needs no evidence repo.
    keys = json.loads((verdict.HERE/'policy_inventory_keys.json').read_text())
    assert set(keys) <= verdict.load_policy().keys()


@pytest.mark.parametrize('body,token,want', [
    ('int n=++x;', 'x', 'must-define'),
    ('++x;', 'x', 'keep-as-today'),
    ('int n=++arr[x];', 'arr', 'keep-as-today'),
    ('int n=++arr[x];', 'x', 'must-not-define'),
    ('int n=({++x;1;});', 'x', 'must-define'),
    ('auto l=[&]{++x;};', 'x', 'must-define'),
    ('run([&]{++x;});', 'x', 'keep-as-today'),
    ('auto l=[x]()mutable{x=2;};', 'x', 'must-define'),
    ('auto l=[&arr,x]()mutable{++arr[x];};', 'arr', 'keep-as-today'),
    ('S s; s[1]=x;', 's', 'keep-as-today'),
    ('S s; int n=s.get();', 's', 'must-not-define'),
    ('S s; s+=x;', 's', 'keep-as-today'),
    ('int (*pa)[x]=0;', 'pa', 'must-define'),
    ('T (z)=x;', 'z', 'keep-as-today'),
])
def test_syntax_facts_drive_lookup(body, token, want, tmp_path):
    from policy_context import contexts
    # Mark the last relevant occurrence, except captures whose body occurrence is last too.
    pre='struct S{int& operator[](int); void operator+=(int)const; int get()const;}; typedef int T; template<class F> void run(F f){f();} '
    src=pre+'void f(int x){int arr[4]={0};'+body+'}'
    p=tmp_path/'case.cpp';p.write_text(src)
    occs=[o for o in truth.label_file(p) if o['text']==token and o['start']>=len(pre)+len('void f(int x){int arr[4]={0};')]
    o=occs[-1]
    ctx=contexts(p).get((o['start'],o['end']),{})
    # T(z)=x has an assignment-shaped Prism parse, which is the supplied cell fact.
    if token=='z': ctx['misparsed']=True
    key=verdict.policy_key(o['label'],o['role'],context=ctx)
    assert verdict.decision(verdict.load_policy(),key)==want,(o,ctx,key)


def test_bare_member_write_and_explicit_member_control(tmp_path):
    from policy_context import contexts
    p=tmp_path/'case.cpp';p.write_text('struct S{int m;void f(){m=1;this->m=2;}};')
    occs=[o for o in truth.label_file(p) if o['role']=='member-name']
    facts=contexts(p)
    got=[verdict.decision(verdict.load_policy(),verdict.policy_key(o['label'],o['role'],context=facts.get((o['start'],o['end']),{}))) for o in occs]
    assert got==['must-define','must-not-define']


def test_exit_property_compares_targets_and_preserves_unknown():
    from test_verdict import tok
    table = verdict.load_policy()
    pin = dict(tok('NONVAR|decl-name-noinit-later', 'exact', ['o']), truth='NONVAR')
    absent_read = tok('READ|init-value', 'none', [])
    defined_read = tok('READ|init-value', 'exact', ['o'])
    defined_write = tok('WRITE|decl-name', 'exact', ['o'])
    unknown = tok('WRITE|lambda-write-copy', 'none', [])
    assert verdict.cell_consistent(table, [pin, defined_write]) is False
    assert verdict.cell_consistent(table, [pin, absent_read]) is True
    assert verdict.cell_consistent(table, [pin, defined_read]) is True
    assert verdict.cell_consistent(table, [pin, unknown]) is None


@pytest.mark.parametrize('parent,field,root,want', [
    ('assignment_expression','left','assignment_expression.left','must-define'),
    ('field_access','field','assignment_expression.left','must-not-define'),
    ('variable_declarator','name','field_declaration.declarator','must-not-define'),
    ('update_expression','argument','update_expression.argument','keep-as-today'),
    ('update_expression','argument','local_variable_declaration.declarator','must-define'),
])
def test_java_bare_member_slots(parent, field, root, want):
    from policy_context import java_member_context
    o = {'role':'member-name'}
    ctx = java_member_context(o,[{'parent':parent,'field':field,'root':root}])
    assert verdict.decision(verdict.load_policy(),verdict.policy_key('NONVAR','member-name',context=ctx)) == want


@pytest.mark.parametrize('expr,token,label,want', [
    ('typeid(*p)', 'p', 'READ', 'keep-as-today'),
    ('typeid(*(++p))', 'p', 'WRITE', 'keep-as-today'),
    ('sizeof(*(int(*)[++i])0)', 'i', 'WRITE', 'keep-as-today'),
    ('sizeof(*(int(*)[i])0)', 'i', 'READ', 'keep-as-today'),
    ('sizeof(int[++i])', 'i', 'WRITE', 'must-define'),
    ('sizeof(++i)', 'i', 'UNEVAL', 'must-not-define'),
])
def test_evaluated_type_dependent_operand_policy(expr, token, label, want, tmp_path):
    from policy_context import contexts
    src='#include <typeinfo>\nstruct P{virtual ~P();}; void f(P*p,int i){int n='+expr+';}' if not expr.startswith('typeid') else '#include <typeinfo>\nstruct P{virtual ~P();}; void f(P*p,int i){(void)'+expr+';}'
    p=tmp_path/'dependent.cpp';p.write_text(src)
    occs=[o for o in truth.label_file(p) if o['text']==token]
    o=occs[-1]
    ctx=contexts(p).get((o['start'],o['end']),{})
    if 'form' not in ctx and o['role'].startswith('update-'):
        ctx.update(form='plain-update',declaration=o['role']=='update-nested-init')
    from gen_positions import truth_subrole
    key=verdict.policy_key(o['label'],o['role'],truth_subrole(o),ctx)
    assert o['label']==label,o
    assert verdict.decision(verdict.load_policy(),key)==want,(o,ctx,key)
