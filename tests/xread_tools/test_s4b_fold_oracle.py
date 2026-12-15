"""Round-one regressions at the compiler truth and certification entry points."""
from pathlib import Path

import pytest

from gen_positions import truth_subrole
from policy_context import contexts
from test_s0e import certify, inputs
from truth import label_file, lookup
from verdict import policy_key


def classify(tmp_path, source, token, *, lang='c', dialect=None):
    p = tmp_path / ('probe.' + lang)
    p.write_text(source)
    offset = source.index(token)
    # Omit the optional argument for genuine ambient-mode controls.
    options = {'dialect': dialect} if dialect else {}
    occ, = lookup(label_file(p, **options), offset, offset + 1)
    ctx = contexts(p, **options).get((offset, offset+1), {})
    return occ, ctx, policy_key(occ['label'], occ['role'], truth_subrole(occ), ctx)


@pytest.mark.parametrize('decl,outer_vla', [
    ('int (*(*p)[n])[4]', True),
    ('int (*(*p)[n])(void)', True),
    ('int (*p)[n]', True),
    ('int (**p)[n]', False),
    ('typedef int (*Element)[4]; Element (*p)[n]', True),
    ('typedef int (*Element)(void); Element (*p)[n]', True),
    ('typedef int V[n]; V *p', True),
    ('typedef int V[n]; V **p', False),
])
def test_sizeof_outer_type(tmp_path, decl, outer_vla):
    source = f'int f(int n){{ {decl}; return sizeof(*p++); }}'
    occ, ctx, key = classify(tmp_path, source, 'p++')
    assert (occ['label'], bool(ctx.get('type_dependent_operand'))) == (
        ('WRITE', True) if outer_vla else ('UNEVAL', False)), key
    # An unavailable operand kind can also retain. Require affirmative
    # canonical array/pointer evidence for every member of this table.
    from truth_clang import clang_ast, ast_children
    def sizes(n):
        if n.get('name') == 'sizeof' and n.get('kind') == 'UnaryExprOrTypeTraitExpr':
            yield n.get('runtime_size')
        for child in ast_children(n):
            yield from sizes(child)
    assert [v for n in clang_ast(str(tmp_path/'probe.c')) for v in sizes(n)] == [outer_vla]



def test_executing_array_of_pointers_cannot_certify(tmp_path):
    src = 'int f(int n,int (*(*p)[n])[4]){return sizeof(*p++);}\nint seed(int o){int n=o;return n;}\n'
    campaign, lane, coverage, _, item = inputs(tmp_path, src)
    lock = campaign.prepare([item(src.index('p++'), 'fixed-evaluation')], [lane], {'test':coverage}, 818)
    result = certify(campaign, lock, [lane], {'test':coverage})
    assert not result['accepted']
    assert all(r['disposition'] != 'certified' for r in result['ledger'])


@pytest.mark.parametrize('body', [
    'int (*p)[n]=q, a[sizeof(__typeof__(*p++))];',
    'int (*p)[n]=q, (*a)[sizeof(__typeof__(*p++))];',
    'int (*p)[n]=q, a=sizeof(__typeof__(*p++));',
    'int (*p)[n]=q, a[sizeof(int[sizeof(__typeof__(*p++))])];',
])
def test_hidden_same_declaration_binding(tmp_path, body):
    o,c,_ = classify(tmp_path, 'int *p; void f(int n,int (*q)[n]){'+body+'}', 'p++')
    assert o['label'] in ('UNKNOWN','WRITE') and c.get('typeof_operand') != 'fixed'


def test_hidden_prototype_later_parameter(tmp_path):
    src='int (*p)[3]; void f(int n, int a[sizeof(__typeof__(*p++))], int (*p)[n]);'
    o,c,_ = classify(tmp_path, src, 'p++')
    assert c.get('typeof_operand') != 'vm'
    assert o['label'] in ('UNKNOWN','UNEVAL')


@pytest.mark.parametrize('lang,src', [
    ('c','struct F{int (*typeof_unqual)(int);};void f(struct F a,int n){a.typeof_unqual(n++);}'),
    ('cpp','struct F{void typeof_unqual(int);};void f(F a,int n){a.typeof_unqual(n++);}'),
    ('cpp','struct F{void typeof_unqual(int);};void f(F *a,int n){a->typeof_unqual(n++);}'),
    ('cpp','namespace N{void typeof_unqual(int);}void f(int n){N::typeof_unqual(n++);}'),
    ('cpp','void typeof_unqual(int);void f(int n){::typeof_unqual(n++);}'),
    ('cpp','struct F{void operator()(int);};F typeof_unqual;void f(int n){typeof_unqual(n++);}'),
    ('c','int typeof_unqual(int);void f(int n){typeof_unqual(n++);}'),
])
def test_ordinary_callee_extent(tmp_path, lang, src):
    o,c,_ = classify(tmp_path, src, 'n++', lang=lang)
    assert o['label']=='WRITE' and 'typeof_operand' not in c


@pytest.mark.parametrize('decl,expr,fact', [('int p','p++','fixed'),('int (*p)[n]','*p++','vm')])
def test_admitted_c23_dialect(tmp_path, decl, expr, fact):
    src=f'void f(int n,{decl}){{typeof_unqual({expr}) result;}}'
    o,c,_ = classify(tmp_path,src,'p++',dialect='c23')
    assert (o['label'],c.get('typeof_operand')) == ('UNEVAL' if fact=='fixed' else 'WRITE',fact)


def test_unadmitted_dialect_has_no_operator_authority(tmp_path):
    o,c,_=classify(tmp_path,'void f(int n){typeof_unqual(n++) result;}','n++')
    assert o['label']=='UNKNOWN' and c.get('typeof_operand')=='unknown'


@pytest.mark.parametrize('body,deferred', [
    ('auto l=[](){g=7;};',True), ('struct L{int a=(g=7);};',True),
    ('struct L{void f(int=(g=7));};',True), ('struct L{int f(){g=7;return 0;}};',True),
    ('[](){g=7;}();',False), ('[](this auto&& self){g=7;}();',True),
])
def test_hidden_deferred_edge(tmp_path, body, deferred):
    src='int g;void f(){[[assume(true)]];__typeof__(({'+body+'0;})) x;}'
    o,c,_=classify(tmp_path,src,'g=7',lang='cpp')
    assert (o['label'],c.get('typeof_operand')) == (('WRITE',None) if deferred else ('UNEVAL','fixed'))
