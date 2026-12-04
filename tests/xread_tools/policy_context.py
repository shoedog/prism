"""Syntactic facts for policy qualification; never changes semantic truth.

Facts use clang source geometry and operand categories for decision 11.3.
Missing evidence is left missing. The generator adds Prism's parse-disagreement fact.
"""
from pathlib import Path
import re

from truth_clang import (ASSIGN_OPS, CClassifier, ast_children, clang_ast,
                         loc_off, method_body_boundary, qt)

WRAPPERS = {'ImplicitCastExpr', 'ParenExpr', 'ExprWithCleanups'}
BUILTINS = {'void', 'char', 'short', 'int', 'long', 'float', 'double', 'signed',
            'unsigned', 'bool', '_Bool', 'auto'}


def callee_name(node):
    while node.get('inner') and node.get('kind') != 'DeclRefExpr':
        node = node['inner'][0]
    return (node.get('referencedDecl') or {}).get('name', '')


def unwrap(node):
    while node.get('kind') in WRAPPERS and node.get('inner'):
        node = node['inner'][0]
    return node


def bare_member(node):
    child = (node.get('inner') or [{}])[0]
    return node.get('kind') == 'MemberExpr' and child.get('kind') == 'CXXThisExpr' and child.get('implicit', False)


def type_dependent_operand(node):
    operand = (node.get('inner') or [{}])[0]
    typ = (operand.get('type') or {}).get('desugaredQualType', qt(operand))
    return (node.get('kind') == 'CXXTypeidExpr' and operand.get('valueCategory') in ('lvalue', 'xvalue') or
            node.get('kind') == 'UnaryExprOrTypeTraitExpr' and node.get('name') == 'sizeof' and
            not node.get('argType') and '(*' not in typ and bool(re.search(r'\[(?!\d+\])[^\]]+\]', typ)))


def facts(src, stack):
    node = stack[-1]
    start = loc_off(node.get('range', {}).get('begin', {}))
    end = loc_off(node.get('range', {}).get('end', {}), True)
    if node.get('kind') in ('VarDecl', 'BindingDecl'):
        start = loc_off(node.get('loc', {}))
    # An explicit method body is an owner boundary. Lambda bodies inherit the
    # declaration carrier for decision 11.1 (contract 11's initializer lambda).
    cut = max((i for i in range(len(stack)-1) if method_body_boundary(stack, i)), default=-1)
    active = stack[cut+1:]
    ctx = {'declaration': any(n.get('kind') == 'VarDecl' for n in active[:-1]),
           'target': CClassifier.in_assign_lhs(stack)}
    if any(type_dependent_operand(n) for n in active[:-1]):
        ctx['type_dependent_operand'] = True
    for i in range(len(active)-2, -1, -1):
        n, child = active[i], active[i+1]
        k, inner = n.get('kind'), n.get('inner', [])
        op = callee_name(inner[0]) if k == 'CXXOperatorCallExpr' and inner else ''
        if k in ('BinaryOperator','CompoundAssignOperator') and n.get('opcode') in ASSIGN_OPS and inner[0] is child or op.removeprefix('operator') in ASSIGN_OPS and len(inner)>1 and inner[1] is child:
            ctx['target'] = True
            if 'form' not in ctx:
                lhs = unwrap(inner[1] if op else inner[0])
                ctx['form'] = 'assignment' if lhs.get('kind') == 'DeclRefExpr' or bare_member(lhs) else 'partial-write'
            break
        if k == 'UnaryOperator' and n.get('opcode') in ('++','--') or op in ('operator++','operator--'):
            operand = unwrap(inner[1] if op else inner[0])
            # Only the base of a path is the update operand; its indices remain reads.
            base = operand
            while base.get('kind') in ('MemberExpr','ArraySubscriptExpr','UnaryOperator') and base.get('inner'):
                base = unwrap(base['inner'][0])
            bs = loc_off(base.get('range', {}).get('begin', {}))
            be = loc_off(base.get('range', {}).get('end', {}), True)
            if bare_member(operand) or start is not None and bs is not None and bs <= start and end <= be:
                ctx['form'] = 'plain-update' if operand.get('kind') == 'DeclRefExpr' or bare_member(operand) else 'path-update'
            break
    if node.get('kind') == 'MemberExpr':
        ctx['bare_member'] = bare_member(node)
    if node.get('kind') == 'VarDecl':
        b = loc_off(node.get('range', {}).get('begin', {}))
        if b is not None and start is not None:
            words = re.findall(rb'[A-Za-z_][A-Za-z_0-9]*', src[b:start])
            words = [w.decode() for w in words if w not in (b'const',b'volatile',b'static',b'extern',b'register',b'constexpr')]
            if words:
                ctx['decl_type'] = 'builtin' if words[0] in BUILTINS else 'type-dependent'
    return ctx


def contexts(path):
    src = Path(path).read_bytes()
    out = {}
    dependent_regions = []
    def visit(n, stack):
        stack = stack+[n]
        k = n.get('kind')
        if type_dependent_operand(n):
            r = n.get('range', {})
            dependent_regions.append((loc_off(r.get('begin', {})), loc_off(r.get('end', {}), True)))
        if k in ('DeclRefExpr','MemberExpr','VarDecl','BindingDecl'):
            name = (n.get('referencedDecl') or {}).get('name') if k == 'DeclRefExpr' else n.get('name')
            if name:
                # Use the same identifier geometry as the truth labeller.
                rng = cl.decl_range(n) if k in ('VarDecl','BindingDecl') else cl.name_range(n,name)
                if rng:
                    out[rng] = facts(src,stack)
        for child in ast_children(n): visit(child,stack)
    cl=CClassifier(src,str(path))
    chunks = clang_ast(str(path))
    for chunk in chunks: visit(chunk,[])
    if b'typeof' in src:
        from truth_hidden import recover_hidden
        cl.run(chunks)
        for o in recover_hidden(src, str(path), chunks, cl.occs):
            if fact := o.get('typeof_operand'):
                ctx = out.setdefault((o['start'], o['end']), {})
                ctx['typeof_operand'] = fact
                if fact == 'vm':
                    ctx['type_dependent_operand'] = True
    # Clang omits cast-type bounds from inner: qualify their hidden tokens by
    # the positively observed containing expression, without replacing facts
    # at ordinary occurrences or crossing an observed method boundary.
    for s, e, _ in cl.identifiers:
        if (s, e) not in out and any(b is not None and t is not None and b <= s and e <= t for b,t in dependent_regions):
            out[(s,e)] = {'type_dependent_operand': True}
    return out


def java_member_context(occ, leaves):
    """Bare Java member names follow the same syntax as local names (12.3).

    Explicit field_access names and field declarations never match these slots.
    """
    if occ['role'] != 'member-name':
        return {}
    declaration = any('declaration' in r['root'] for r in leaves)
    if any(r['parent'] == 'assignment_expression' and r['field'] == 'left' for r in leaves):
        return {'bare_member': True, 'target': True, 'form': 'assignment', 'declaration': declaration}
    if any(r['parent'] == 'update_expression' for r in leaves):
        return {'bare_member': True, 'form': 'plain-update', 'declaration': declaration}
    return {}
