"""Closed #818 oracle corrections; snippets deliberately do not run Prism."""
import os
import re
import shutil
import tempfile
from pathlib import Path

import pytest
import truth

JAVA = os.environ.get('XREAD_TRUTH_JAVA', str(Path.home() / 'prism-evidence/x-read-818-tools/k1truth_java'))


def occurrence(body, ext, token='o', nth=1, pre=''):
    if ext == 'java':
        head = 'class T { static int f(int o, boolean b) { '
        src = head + body + ' return o; } }'
    else:
        head = pre + 'int f(int o, int q, void *ip, int (**dd)[q]) { '
        src = head + body + ' return o; }'
    with tempfile.TemporaryDirectory() as d:
        p = Path(d) / ('case.' + ext)
        p.write_text(src)
        occs = truth.label_file(p, JAVA if ext == 'java' else None)
    hits = list(re.finditer(r'\b' + token + r'\b', src[len(head):]))
    start = len(head) + hits[nth - 1].start()
    found = truth.lookup(occs, start, start + len(token))
    assert len(found) == 1, found
    return found[0]


TYPEINFO = 'namespace std { class type_info; }\n'
CASES = []


def case(item, ext, body, expected, token='o', nth=1, pre=''):
    CASES.append(pytest.param(body, ext, token, nth, pre, expected, id=f'item{item}-{ext}-{len(CASES)}'))


# 1: all declaration leaves and initialisers inherit the unevaluated context.
for ext in ('c', 'cpp'):
    for wrapper in ('sizeof', '__typeof__', 'typeof' if ext == 'c' else 'decltype', '__alignof__'):
        expr = '({ int d0, *u = &o; 0; })'
        stmt = f'{wrapper}({expr}) t;' if wrapper in ('typeof', '__typeof__', 'decltype') else f'(void){wrapper}({expr});'
        for tok in ('d0', 'u', 'o'):
            case(1, ext, stmt, 'UNEVAL', tok)
    case(1, ext, 'int n = ({ int d0, *u = &o; *u; });', 'ESCAPE')
    case(1, ext, 'int n = ({ int d0 = o; d0; });', 'WRITE', 'd0')
for wrapper in ('noexcept', 'typeid'):
    for tok in ('d0', 'u', 'o'):
        case(1, 'cpp', f'(void){wrapper}(({{ int d0, *u = &o; 0; }}));', 'UNEVAL', tok, pre=TYPEINFO)
case(1, 'cpp', '(void)sizeof(({ int a[1]={0}; auto [b] = a; b; }));', 'UNEVAL', 'b')

# 2: outer unevaluation crosses the lambda body, but ordinary lambda writes survive.
for wrapper in ('sizeof', 'noexcept', 'typeid', 'decltype'):
    expr = '[&]{ o = 1; return 0; }()'
    body = f'decltype({expr}) n;' if wrapper == 'decltype' else f'(void){wrapper}({expr});'
    case(2, 'cpp', body, 'UNEVAL', pre=TYPEINFO)
case(2, 'cpp', 'auto l = [&]{ o = 1; }; l();', 'WRITE')
case(2, 'cpp', '(void)sizeof([o]() mutable { o++; return 0; }());', 'UNEVAL', nth=2)

# 3: hidden bounds use the expression classifier, preserving nested unevaluation.
for ext in ('c', 'cpp'):
    case(3, ext, 'int a[({ int n = (*(&o) += 1); 1; })];', 'WRITE')
    case(3, ext, '(void)(int (*)[({ int n = (*(&o) += 1); 1; })])ip;', 'WRITE')
    case(3, ext, 'int a[sizeof(o++)];', 'UNEVAL')
    case(3, ext, 'int a[o + 1];', 'READ')
    case(3, ext, 'int a[(o = 2)];', 'WRITE')
    case(3, ext, 'int a[({ int *n = &o; 1; })];', 'ESCAPE')
case(3, 'c', 'int a[sizeof((int[]){ o })];', 'UNEVAL')
case(3, 'c', 'int (*p)[_Generic((o++), int: q, default: 1)];', 'UNEVAL')
case(3, 'c', '(void)sizeof(int[o++]);', 'WRITE')
case(3, 'c', 'int (*p)[_Generic((o++), int: q, default: 1)];', 'READ', 'q')

# 4: constant-selected and builtin unevaluated operands, including declarations.
for ext in ('c', 'cpp'):
    for expr in ('1 ? 0 : (o = 1)', '0 ? (o += 1) : 0', '(2-2) ? o++ : 0', '__builtin_constant_p(o = 1)'):
        case(4, ext, f'(void)({expr});', 'UNEVAL')
    for expr in ('1 ? (o = 1) : 0', 'q ? 0 : (o = 1)', 'q ? (o += 1) : 0'):
        case(4, ext, f'(void)({expr});', 'WRITE')
case(4, 'c', '(void)__builtin_choose_expr(1, 0, o = 1);', 'UNEVAL')
case(4, 'c', '(void)__builtin_choose_expr(0, o++, 0);', 'UNEVAL')
case(4, 'c', '(void)__builtin_choose_expr(1, o = 1, 0);', 'WRITE')
case(4, 'c', '(void)__builtin_choose_expr(1, 0, ({int n=1;n;}));', 'UNEVAL', 'n')

# 5: GNU typeof evaluates VM bounds, unlike scalar operands and decltype.
for ext in ('c', 'cpp'):
    for wrapper in ('typeof' if ext == 'c' else '__typeof__', '__typeof__'):
        case(5, ext, f'{wrapper}(int[o = 3]) a;', 'WRITE')
        case(5, ext, f'{wrapper}(int[(o += 2)]) a;', 'WRITE')
        case(5, ext, f'{wrapper}(o = 3) a;', 'UNEVAL')
        case(5, ext, f'{wrapper}(int[sizeof(o++)]) a;', 'UNEVAL')
case(5, 'cpp', 'decltype(o = 3) a = o;', 'UNEVAL')

# 6: requires bodies are unevaluated; runtime statements remain ordinary writes.
case(6, 'cpp', '(void)requires { o = 1; };', 'UNEVAL')
case(6, 'cpp', '(void)requires { { o++ } noexcept; };', 'UNEVAL')
case(6, 'cpp', '(void)requires { requires sizeof(o = 1) > 0; };', 'UNEVAL')
case(6, 'cpp', 'if (q) { o = 1; }', 'WRITE')

# 7: asm output constraints distinguish writes, read-writes, and inputs.
for ext in ('c', 'cpp'):
    case(7, ext, 'asm("" : "=r"(o));', 'WRITE')
    case(7, ext, '__asm__ volatile("" : [out] "+r"(o));', 'WRITE+read')
    case(7, ext, 'asm("" : : "r"(o));', 'READ')
    case(7, ext, 'asm("" : "=m"(*(int*)ip) : "r"(o));', 'READ')
    case(7, ext, 'asm("" : "=r"(q), "+m"(o));', 'WRITE+read')


@pytest.mark.skipif(not shutil.which('clang'), reason='clang unavailable')
@pytest.mark.parametrize('body,ext,token,nth,pre,expected', CASES)
def test_closed_cases(body, ext, token, nth, pre, expected):
    got = occurrence(body, ext, token, nth, pre)
    assert got['label'] == expected.split('+')[0], got
    if expected.endswith('+read'):
        assert 'read' in got.get('sub', ''), got


# 8: parser mode must admit constraints; dependent RHS forms cannot erase a LHS.
DEPENDENT = [
    'call(v)', 'v.call()', 'T(v)', 'T{v}', '(v.template call<T>())',
    '({ auto a = v; call(a); })', '(v + v)',
]


@pytest.mark.parametrize('rhs', DEPENDENT)
@pytest.mark.parametrize('constrained', [False, True])
def test_item8_dependent_assignment(rhs, constrained):
    prefix = 'template<class T> ' + ('requires (sizeof(T)>0) ' if constrained else '')
    src = prefix + f'int f(T v) {{ int x=1; x = {rhs}; return x; }}'
    with tempfile.TemporaryDirectory() as d:
        p = Path(d)/'case.cpp'
        p.write_text(src)
        occs = truth.label_file(p)
    start = src.index('x =')
    found = truth.lookup(occs, start, start+1)
    assert len(found) == 1 and (found[0]['label'], found[0]['role']) == ('WRITE', 'assign-target'), found


def test_item8_original_constraints_and_generic_lambda():
    pre = 'template<class T> concept Addable = requires(T t) { t+t; };\ntemplate<class T> concept Sized = sizeof(T)>0;\n'
    src = pre + '''template<class T> requires Addable<T> && Sized<T> int f(T v) {
int x=1;
auto call=[]<class U>(U u) requires Addable<U> || Sized<U> { return u+u; };
x = call(v);
return x;
}'''
    with tempfile.TemporaryDirectory() as d:
        p=Path(d)/'case.cpp'; p.write_text(src); occs=truth.label_file(p)
    s=src.index('x =')
    got = truth.lookup(occs,s,s+1)[0]
    assert (got['label'], got['role']) == ('WRITE', 'assign-target'), got


@pytest.mark.skipif(not Path(JAVA).is_file(), reason='Java truth binary unavailable')
@pytest.mark.parametrize('body,conditional', [
    ('assert (o = 1) > 0;', True), ('assert b : (o += 1);', True),
    ('assert o++ > 0;', True), ('o = 1;', False),
    ('if (false) { o = 1; }', False), ('int n = true ? 0 : (o = 1);', False),
])
def test_item9_java_assert(body, conditional):
    got = occurrence(body, 'java')
    assert got['label'] == 'WRITE', got
    assert (got.get('sub') == 'assert-conditional') == conditional, got


@pytest.mark.parametrize('ext', ['c', 'cpp'])
def test_item5_vm_expression_typeof(ext):
    assert occurrence('__typeof__(*(int(*)[o = 3])ip) a;', ext)['label'] == 'WRITE'


def test_item3_parameter_bound_write():
    src = 'int f(int o, int a[o++]) { return o; }'
    with tempfile.TemporaryDirectory() as d:
        p = Path(d)/'case.c'; p.write_text(src); occs = truth.label_file(p)
    s = src.index('o++')
    assert truth.lookup(occs, s, s+1)[0]['label'] == 'WRITE'


@pytest.mark.parametrize('body', ['(void)_Alignof(int[o++]);', '(void)__alignof__(int[o = 3]);'])
def test_item1_alignof_type_bound(body):
    assert occurrence(body, 'c')['label'] == 'UNEVAL'


def test_item2_polymorphic_typeid_remains_evaluated():
    pre = TYPEINFO + 'struct P { virtual ~P(); }; P& get(int);\n'
    assert occurrence('(void)typeid(get(o = 1));', 'cpp', pre=pre)['label'] == 'WRITE'


def test_item9_assert_lambda_body_is_ordinary_write():
    got = occurrence('assert ((java.util.function.IntSupplier) () -> { int n = 1; return n; }).getAsInt() > 0;', 'java', 'n')
    assert got['label'] == 'WRITE' and 'sub' not in got


@pytest.mark.parametrize('body,tok', [('int a[o]; (void)sizeof(a);', 'a'),
                                    ('int a[o]; int (*p)[o]=&a; (void)sizeof(*p);', 'p')])
def test_item1_sizeof_vla_operand_stays_evaluated(body, tok):
    # sizeof a VLA computes its runtime size; the array operand remains evaluated.
    got = occurrence(body, 'c', tok, 2)
    assert got['label'] != 'UNEVAL', got


def test_item3_nested_subscript_keeps_sizeof_context():
    got = occurrence('int a[sizeof(((int*)ip)[o])];', 'c')
    assert got['label'] == 'UNEVAL', got


@pytest.mark.parametrize('occ,expected', [
    ({'sub': 'assert-conditional'}, 'assert-conditional'),
    ({'sub': 'read-write'}, 'read-write'),
    ({'uneval': 'sizeof-or-alignof', 'inner': 'WRITE'}, 'sizeof-or-alignof:WRITE'),
    ({}, None),
])
def test_position_projection_preserves_subroles(occ, expected):
    import gen_positions
    assert gen_positions.truth_subrole(occ) == expected


@pytest.mark.parametrize('ext', ['c', 'cpp'])
@pytest.mark.parametrize('expr,pre,expected', [
    ('((unsigned)-1)>0 ? (o=1) : 0', '', 'WRITE'),
    ('(1 << 3) ? 0 : (o=1)', '', 'UNEVAL'),
    ('sizeof(int) ? 0 : (o=1)', '', 'UNEVAL'),
    ('E ? 0 : (o=1)', 'enum { E = 1 };\n', 'UNEVAL'),
    ('(4/2) ? 0 : (o=1)', '', 'UNEVAL'),
])
def test_item4_language_constant_semantics(ext, expr, pre, expected):
    assert occurrence('(void)('+expr+');', ext, pre=pre)['label'] == expected


def test_item3_nested_uneval_keeps_original_inner_label():
    got = occurrence('int a[sizeof(({ int (*p)[sizeof(o++)]; 0; }))];', 'c')
    assert got['label'] == 'UNEVAL' and got['inner'] == 'WRITE', got


def test_item2_qualified_polymorphic_typeid_remains_evaluated():
    pre = TYPEINFO + 'namespace ns { struct P { virtual ~P(); }; } using Alias=ns::P; Alias& get(int);\n'
    assert occurrence('(void)typeid(get(o = 1));', 'cpp', pre=pre)['label'] == 'WRITE'


@pytest.mark.parametrize('ext', ['c', 'cpp'])
def test_item4_defined_second_pass(ext):
    body = '\n#ifdef ACTIVE\n(void)(1 ? 0 : (o = 1));\n#endif\n'
    assert occurrence(body, ext)['label'] == 'UNEVAL'


@pytest.mark.parametrize('tok', ['n', 'o'])
def test_item1_typeof_inside_bound_keeps_own_context(tok):
    body = 'int a[__builtin_types_compatible_p(typeof(({ int *n = &o; 0; })), int)];'
    assert occurrence(body, 'c', tok)['label'] == 'UNEVAL'


@pytest.mark.parametrize('ext', ['c', 'cpp'])
@pytest.mark.parametrize('body,tok,pre', [
    ('__typeof__(g(o)) n;', 'g', 'int g(int);\n'),
    ('struct S s; __typeof__(s.field) n;', 'field', 'struct S { int field; };\n'),
    ('__typeof__(({ int helper(int proto); 0; })) n;', 'proto', ''),
    ('(void)sizeof(({ int helper(int proto); 0; }));', 'proto', ''),
])
def test_item1_nonvariable_names_remain_nonvar(ext, body, tok, pre):
    assert occurrence(body, ext, tok, pre=pre)['label'] == 'NONVAR'


def marked_bound_leaf(src, ext, condition_declaration=False):
    """One exact occurrence, including label/role rather than label alone."""
    start = src.index('/*leaf*/') + len('/*leaf*/')
    name = re.match(r'[A-Za-z_][A-Za-z0-9_]*', src[start:]).group()
    with tempfile.TemporaryDirectory() as d:
        p = Path(d) / ('case.' + ext)
        p.write_text(src)
        found = truth.lookup(truth.label_file(p), start, start + len(name))
    if condition_declaration:
        found = [o for o in found if o['role'] == 'decl-name-cond']
    assert len(found) == 1, found
    return found[0]


@pytest.mark.parametrize('pointer', [False, True], ids=['array-param', 'pointer-param'])
@pytest.mark.parametrize('definition', [False, True], ids=['prototype', 'definition'])
@pytest.mark.parametrize('expr,expected', [
    ('/*leaf*/o = 2', ('WRITE', 'assign-target')),
    ('/*leaf*/o += 2', ('WRITE', 'assign-target')),
    ('/*leaf*/o++', ('WRITE', 'update-nested-expr')),
    ('((void)&/*leaf*/o, 2)', ('ESCAPE', 'expr-operand')),
    ('/*leaf*/o + 1', ('READ', 'vla-bound')),
    ('sizeof(/*leaf*/o++)', ('UNEVAL', 'uneval-operand')),
])
def test_bound_recovery_parameter(pointer, definition, expr, expected):
    decl = f'(*a)[{expr}]' if pointer else f'a[{expr}]'
    tail = ' { return o; }' if definition else ';'
    got = marked_bound_leaf(f'int f(int o, int {decl})' + tail, 'c')
    assert (got['label'], got['role']) == expected, got
    if got['label'] == 'UNEVAL':
        assert got['inner'] == 'WRITE', got


BOUND_LEAVES = [
    pytest.param('/*leaf*/x = y', id='assignment'),
    pytest.param('arr[(/*leaf*/x=y)]', id='nested-subscript-assignment'),
    pytest.param('({int z=0;for(int n=x;n<y;++n){/*leaf*/z+=n;}z;})', id='loop-compound'),
    pytest.param('({int /*leaf*/z[2][2]={{x,y},{y,x}};z[0][0];})', id='array-declaration'),
    pytest.param('({int (*/*leaf*/proto)(int bound[x])=0;(void)proto;1;})', id='prototype-declaration'),
    pytest.param('({int /*leaf*/empty;1;})', id='noinit-declaration'),
    pytest.param('({int *p=&/*leaf*/x;1;})', id='escape'),
    pytest.param('sizeof(/*leaf*/x++)', id='unevaluated-update'),
    pytest.param('sizeof(({int /*leaf*/z=1;z;}))', id='unevaluated-declaration'),
    pytest.param('/*leaf*/x + 1', id='plain-read'),
]


@pytest.mark.parametrize('ext', ['c', 'cpp'])
@pytest.mark.parametrize('expr', BOUND_LEAVES)
@pytest.mark.parametrize('carrier', ['array', 'pointer', 'typedef', 'cast', 'sizeof-type'])
@pytest.mark.parametrize('nested', [False, True], ids=['direct', 'inside-subscript'])
def test_bound_recovery_matches_ordinary_classifier(ext, expr, carrier, nested):
    head = 'int f(int x,int y) { int arr[16]={0}; '
    tail = ' return x; }'
    ordinary_body = f'(void)({expr});'
    if nested:
        ordinary_body = f'arr[({{ {ordinary_body} 1; }})&7]=y;'
    ordinary = marked_bound_leaf(head + ordinary_body + tail, ext)
    bound = f'(({expr})&7)+1'
    if carrier == 'cast':
        body = f'(void)(int (*)[{bound}])0;'
    elif carrier == 'sizeof-type':
        body = f'(void)sizeof(int[{bound}]);'
    else:
        decl = '(*a)' if carrier == 'pointer' else 'a'
        body = ('typedef ' if carrier == 'typedef' else '') + f'int {decl}[{bound}];'
    if nested:
        body = f'arr[({{ {body} 1; }})&7]=y;'
    got = marked_bound_leaf(head + body + tail, ext)
    expected_role = 'vla-bound' if ordinary['label'] == 'READ' else ordinary['role']
    assert (got['label'], got['role']) == (ordinary['label'], expected_role), (ordinary, got)
    if ordinary['label'] == 'UNEVAL':
        assert got['inner'] == ordinary['inner'], (ordinary, got)


@pytest.mark.parametrize('ext', ['c', 'cpp'])
@pytest.mark.parametrize('expr', BOUND_LEAVES)
def test_bound_recovery_nested_bound(ext, expr):
    head = 'int f(int x,int y) { int arr[16]={0}; '
    tail = ' return x; }'
    ordinary = marked_bound_leaf(head + f'(void)({expr});' + tail, ext)
    body = f'int a[({{ int (*b)[(({expr})&7)+1]; 1; }})];'
    got = marked_bound_leaf(head + body + tail, ext)
    expected_role = 'vla-bound' if ordinary['label'] == 'READ' else ordinary['role']
    assert (got['label'], got['role']) == (ordinary['label'], expected_role), (ordinary, got)


def test_bound_recovery_typedef_control():
    got = marked_bound_leaf('int f(int x) { typedef int K1G[({ /*leaf*/x = 2; x; })]; return x; }', 'c')
    assert (got['label'], got['role']) == ('WRITE', 'assign-target'), got


@pytest.mark.parametrize('overloaded', [False, True], ids=['builtin', 'overloaded'])
@pytest.mark.parametrize('nested_bound', [False, True], ids=['ordinary-index', 'bound-in-index'])
def test_bound_recovery_subscript_brackets_are_not_bounds(overloaded, nested_bound):
    pre = 'struct S { int operator[](int); }; ' if overloaded else ''
    obj = 'S obj;' if overloaded else 'int obj[4]={0};'
    expr = '(int)sizeof(int[/*leaf*/x+1])' if nested_bound else '/*leaf*/x'
    src = pre + f'int f(int x) {{ {obj} int a[1] = {{ obj[{expr}] }}; return 0; }}'
    got = marked_bound_leaf(src, 'cpp')
    assert got['label'] == 'READ', got
    ordinary_role = 'init-list-element' if overloaded else 'init-member-subscript'
    assert got['role'] == ('vla-bound' if nested_bound else ordinary_role), got


# Round 3: hidden leaves must agree with the ordinary classifier, including names
# it deliberately leaves for NONVAR lexical handling. No policy/fixture changes.
LEXICAL_BOUND_SHAPES = [
    pytest.param('__alignof__(((S){./*leaf*/v=x}).v)', 'v', 'typedef struct S { int v; } S;', ['c', 'cpp'], id='field-designator'),
    pytest.param('([/*leaf*/v=x]{return v;}())', 'v', '', ['cpp'], id='init-capture'),
    pytest.param('([/*leaf*/z=(y=x),p=&y,x]{return z+*p+x;}())', 'z', '', ['cpp'], id='multiple-captures'),
    pytest.param('([](int /*leaf*/k=1){return k;}())', 'k', '', ['cpp'], id='lambda-parameter'),
    pytest.param('({ int /*leaf*/a(int fn()); 0; })', 'a', '', ['c', 'cpp'], id='function-declaration'),
    pytest.param('({ if (int */*leaf*/n = ip) use(*n); 1; })', 'n', 'void use(int);', ['cpp'], id='condition-declaration'),
    pytest.param('({ int /*leaf*/z[2][2]={{x,y},{y,x}}; 1; })', 'z', '', ['c', 'cpp'], id='initialized-array'),
    pytest.param('([&]{ S /*leaf*/q{}; q={x}; return 1; }())', 'q', 'struct S { int v; };', ['cpp'], id='lambda-declaration'),
    pytest.param('({ int n = (/*leaf*/arr[ns::g(1)] += 1); 1; })', 'arr', 'namespace ns { int g(int); }', ['cpp'], id='qualified-call-write'),
    pytest.param('({ /*leaf*/arr[({ long double operator"" _x(unsigned long long); 0; })] = 1; 1; })', 'arr', '', ['cpp'], id='literal-declaration-write'),
    pytest.param('({ asm volatile("" : "=r"(/*leaf*/x) : "r"(y)); 1; })', 'x', '', ['c', 'cpp'], id='asm-output'),
    pytest.param('({ asm volatile("" : "+r"(/*leaf*/x) : "r"(y)); 1; })', 'x', '', ['c', 'cpp'], id='asm-readwrite'),
    pytest.param('({ asm volatile("" : : "r"(/*leaf*/x)); 1; })', 'x', '', ['c', 'cpp'], id='asm-input'),
    pytest.param('/*leaf*/x+1', 'x', '', ['c', 'cpp'], id='plain-read'),
]


@pytest.mark.parametrize('expr,token,pre,ext', [
    pytest.param(*p.values[:3], ext, id=p.id+'-'+ext)
    for p in LEXICAL_BOUND_SHAPES for ext in p.values[3]
])
@pytest.mark.parametrize('carrier', ['declaration', 'cast', 'subscript'])
def test_lexical_bound_leaves_match_ordinary(expr, token, pre, ext, carrier):
    head = pre + ' int f(int x,int y,int *ip) { int arr[16]={0}; int v=0,z=0,k=0,a=0,n=0; '
    tail = ' return x; }'
    ordinary_src = head + f'(void)({expr});' + tail
    # Compare the AST classifier itself. The old lexical bracket heuristic can
    # also corrupt the ordinary control (notably an init-capture).
    from truth_clang import CClassifier, clang_ast
    start = ordinary_src.index('/*leaf*/') + len('/*leaf*/')
    with tempfile.TemporaryDirectory() as d:
        p = Path(d)/('ordinary.'+ext); p.write_text(ordinary_src)
        cl = CClassifier(ordinary_src.encode(), str(p), recovering=True)
        cl.run(clang_ast(str(p)))
    ordinary_hits = [o for o in cl.occs if o['start'] == start and o['end'] == start+len(token)]
    # Clang also spells the condition's implicit pointer read at its declaration
    # location. Preserve the ordinary declaration result; do not repair that
    # separate duplicate-source-location issue in this lexical-fallback task.
    ordinary = next((o for o in ordinary_hits if o['role'].startswith('decl-name')),
                    ordinary_hits[0] if ordinary_hits else {'label':'NONVAR', 'role':'decl-internal'})
    body = {'declaration': f'int lead, (*bound)[(({expr})&7)+1]=0;',
            'cast': f'(void)(int (*)[(({expr})&7)+1])ip;',
            'subscript': f'(void)arr[({expr})&7];'}[carrier]
    got = marked_bound_leaf(head + body + tail, ext, condition_declaration=token == 'n')
    role = 'vla-bound' if carrier != 'subscript' and ordinary['label'] == 'READ' else ordinary['role']
    assert (got['label'], got['role']) == (ordinary['label'], role), (ordinary, got)
    for key in ('inner', 'uneval', 'sub'):
        assert got.get(key) == ordinary.get(key), (ordinary, got)


@pytest.mark.parametrize('ext', ['c', 'cpp'])
@pytest.mark.parametrize('expr,label', [('/*leaf*/x + missing', 'READ'),
                                       ('(/*leaf*/x = missing)', 'WRITE')])
def test_lexical_bound_unparsed_guess_is_explicit(ext, expr, label):
    got = marked_bound_leaf(f'int f(int x) {{ int a[{expr}]; return x; }}', ext)
    assert (got['label'], got['role'], got['basis']) == (label, 'vla-bound-lexical', 'lexical:array-bound'), got


@pytest.mark.parametrize('expr', ['[/*leaf*/v=x]{return v;}()',
                                  '[/*leaf*/z=(y=x),p=&y,x]{return z+*p+x;}()'])
def test_lexical_bound_capture_without_any_bound(expr):
    got = marked_bound_leaf('int f(int x,int y) { int v=0,z=0; (void)('+expr+'); return x; }', 'cpp')
    assert (got['label'], got['role']) == ('NONVAR', 'decl-internal'), got


@pytest.mark.parametrize('ext', ['c', 'cpp'])
@pytest.mark.parametrize('name', ['v', 'S'])
def test_lexical_bound_nested_omission_keeps_lexical_provenance(ext, name):
    expr = '__alignof__(((S){.v=x}).v)'
    expr = expr.replace('.v=', './*leaf*/v=') if name == 'v' else expr.replace('(S)', '(/*leaf*/S)')
    src = 'typedef struct S { int v; } S; int f(int x,int v) {'
    src += f'int (*outer)[({{int (*inner)[{expr}];1;}})]; return x; }}'
    got = marked_bound_leaf(src, ext)
    assert got['label'] == 'NONVAR' and got['basis'] == 'lexical:unmatched-token', got


@pytest.mark.parametrize('ext', ['c', 'cpp'])
def test_lexical_bound_omissions_do_not_split_ast_identifiers(ext):
    src = 'int f(void) { int $d, o$d; int d0, (*dd)[sizeof(($d = 1))] = {0}; return 0; }'
    start = src.index('$d =') + 1
    with tempfile.TemporaryDirectory() as d:
        p = Path(d)/('case.'+ext); p.write_text(src)
        occs = truth.label_file(p)
    assert not any(o['start'] == start and o['end'] == start+1 for o in occs), occs


def test_lexical_bound_repair_leaves_typeof_fallback_unchanged():
    got = marked_bound_leaf('int f(int x) { __typeof__([/*leaf*/q=x]{return q;}()) sink; return x; }', 'cpp')
    assert (got['label'], got['role'], got['basis']) == ('NONVAR', 'other-name', 'lexical:unmatched-token'), got


@pytest.mark.parametrize('ext', ['c', 'cpp'])
@pytest.mark.parametrize('name', ['x', 'y'])
def test_lexical_bound_omission_inside_typeof_preserves_nonvar(ext, name):
    from truth_clang import CClassifier, clang_ast
    expr = '(((struct Outer){.i={.a={x,y}}}).i.a[0])'
    expr = expr.replace('{x,y}', '{/*leaf*/x,y}' if name == 'x' else '{x,/*leaf*/y}')
    head = 'struct Inner { int a[3]; }; struct Outer { struct Inner i; int b; }; int f(int x,int y) {'
    # The ordinary walker has no emitted leaf for these initializer elements.
    # This test preserves that contract; repairing its array_filler traversal is
    # separate work. Enclosing typeof must not promote NONVAR into UNEVAL.
    ordinary = head + f'__typeof__(({{int z=({expr});1;}})) sink; return x; }}'
    start = ordinary.index('/*leaf*/')+len('/*leaf*/')
    with tempfile.TemporaryDirectory() as d:
        p = Path(d)/('ordinary.'+ext);p.write_text(ordinary)
        cl = CClassifier(ordinary.encode(),str(p));cl.run(clang_ast(str(p)))
    assert not any(o['start']==start and o['end']==start+1 for o in cl.occs)
    src = head + f'__typeof__(({{int z=(((void)(int (*)[(({expr})&7)+1])0,1));1;}})) sink; return x; }}'
    got = marked_bound_leaf(src, ext)
    assert (got['label'], got['role'], got['basis']) == ('NONVAR', 'decl-internal', 'lexical:unmatched-token'), got
