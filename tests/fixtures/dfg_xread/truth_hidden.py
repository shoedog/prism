"""Recover expressions clang's JSON hides in type operands and array bounds.

Reparse a copy in the same enclosing scope, then map only the copied expression
back to the original bytes. No fixture or product source is modified.
"""
import re
import tempfile
from pathlib import Path

from truth_clang import CClassifier, clang_ast, loc_off, qt
from truth_lex import lex_ranges, tokens, KEYWORDS


def geometry(n):
    r = n.get('range', {})
    return loc_off(r.get('begin', {})), loc_off(r.get('end', {}), True)


def delimiters(src):
    masked = bytearray(src)
    for s, e, _ in lex_ranges(src):
        masked[s:e] = b' ' * (e-s)
    stack, pairs = [], {}
    for i, c in enumerate(masked):
        if c in b'([{':
            stack.append((i, c))
        elif c in b')]}':
            if stack and b'([{'.index(stack[-1][1]) == b')]}'.index(c):
                j, _ = stack.pop()
                pairs[j] = i
    return bytes(masked), pairs


def merge_hidden(occs, recovered):
    """An explicit type-operand context replaces an exposed but contextless AST leaf."""
    replaced = {(o['start'], o['end']) for o in recovered}
    return [o for o in occs if (o['start'], o['end']) not in replaced] + recovered


def recover_hidden(src, path, chunks, occs, defines=(), window=None):
    """Classify omitted bounds/typeof/decltype with the ordinary AST classifier."""
    masked, pairs = delimiters(src)
    nodes, insertions, subscripts, lambdas, stacks = [], [], [], [], []
    context = CClassifier(src, path)
    context.run(chunks, defines)

    def visit(n, stack):
        stack = stack + [n]
        b, e = geometry(n)
        if b is not None and e is not None:
            nodes.append((b, e, n))
            stacks.append((b, e, stack))
            # Overloaded operator[] is a CXXOperatorCallExpr; its closing
            # bracket is still a subscript, including in array initialisers.
            if n.get('kind') in ('ArraySubscriptExpr', 'CXXOperatorCallExpr') and masked[e-1:e] == b']':
                subscripts.append((b, e))
            if n.get('kind') == 'LambdaExpr':
                lambdas.append(b)
        if n.get('kind') == 'CompoundStmt':
            for child in n.get('inner', []):
                cb, ce = geometry(child)
                if cb is not None and ce is not None:
                    insertions.append((cb, ce))
        for child in n.get('inner', []):
            visit(child, stack)
    for n in chunks:
        visit(n, [])

    regions = []  # start, end, forced unevaluation or evaluated bound
    types = []
    for m in re.finditer(rb'\b(typeof|__typeof__|decltype)\s*\(', masked):
        opening = m.end()-1
        if opening in pairs:
            types.append((opening+1, pairs[opening], m.group(1).decode()))
    for b, e, word in types:
        # Type operands with array bounds are handled below, one bound at a time.
        # An expression operand (including a statement expression) is recovered whole.
        first = masked[b:e].lstrip()
        type_operand = re.match(rb'(?:const\s+|volatile\s+)*(?:void|char|short|int|long|float|double|struct|union|unsigned|signed)\b', first)
        if not type_operand:
            vm = any(s <= b and e <= t and qt(n).startswith('typeof') and
                     re.search(r'\[(?!\d+\])[^\]]+\]', (n.get('type') or {}).get('desugaredQualType', ''))
                     for s, t, n in nodes if n.get('kind') in ('VarDecl', 'TypedefDecl', 'TypeAliasDecl'))
            regions.append((b, e, None if vm and word != 'decltype' else
                            'decltype' if word == 'decltype' else 'typeof'))

    for opening, closing in sorted(pairs.items()):
        if masked[opening:opening+1] != b'[' or opening in lambdas:
            continue
        # Exclude only the subscript's own brackets. Its index can contain a
        # cast/sizeof/statement expression with genuine hidden type bounds.
        if any(closing == e-1 for _, e in subscripts):
            continue
        owners = [n for b, e, n in nodes if b <= opening and closing < e and
                  (n.get('kind') == 'ParmVarDecl' or '[' in qt(n) or '[' in (n.get('argType') or {}).get('qualType', '')) and
                  n.get('kind') in ('VarDecl', 'ParmVarDecl', 'TypedefDecl', 'TypeAliasDecl',
                                    'CStyleCastExpr', 'CXXStaticCastExpr', 'UnaryExprOrTypeTraitExpr')]
        if owners and not any(b <= opening and closing < e for b, e, _ in regions):
            regions.append((opening+1, closing, None))

    covered = {(o['start'], o['end']) for o in occs}
    recovered = []
    for b, e, uneval in sorted(regions):
        if window and not (window[0] <= b and e <= window[1]):
            continue
        enclosing = [st for s, t, st in stacks if s <= b and e <= t]
        if enclosing:
            uneval = context.unevaluated(max(enclosing, key=len) + [{}]) or uneval
        if not uneval:
            # Typedef and sizeof type nodes sometimes expose the bound AST.
            # Give their reads the same role as reparsed bound reads without
            # replacing ordinary WRITE/ESCAPE/declaration/UNEVAL classifications.
            recovered.extend(dict(o, role='vla-bound') for o in occs
                             if b <= o['start'] and o['end'] <= e and
                             o['label'] == 'READ' and o['role'] != 'vla-bound')
        leaves = [(s, t, name) for s, t, name in tokens(src[b:e], lex_ranges(src[b:e])) if name not in KEYWORDS]
        if not leaves or (not uneval and all((b+s, b+t) in covered for s, t, _ in leaves)):
            continue
        # The nearest enclosing statement supplies local variables and template context.
        containers = [(s, t) for s, t in insertions if s <= b and e <= t]
        insertion = max(containers, key=lambda p: p[0])[0] if containers else len(src)
        prefix = b'(void)('
        suffix = b'); '
        if not containers:
            # A definition's parameter bounds precede every statement; copying
            # them into a separate function loses the parameter declarations.
            functions = [n for s, t, n in nodes if s <= b and e <= t and
                         n.get('kind') in ('FunctionDecl', 'CXXMethodDecl')]
            function = min(functions, key=lambda n: geometry(n)[1]-geometry(n)[0]) if functions else None
            body = next((n for n in (function or {}).get('inner', []) if n.get('kind') == 'CompoundStmt'), None)
            if body:
                insertion = geometry(body)[0]+1
            elif function:
                # A prototype has the same parameter scope in a synthetic body.
                insertion = geometry(function)[1]
                prefix, suffix = b' { (void)(', b'); }'
            else:
                prefix = b'\nvoid __xread_truth_probe(void) { (void)('
                suffix = b'); }\n'
        clone = src[:insertion] + prefix + src[b:e] + suffix + src[insertion:]
        with tempfile.TemporaryDirectory(prefix='xread-hidden-') as temp:
            p = Path(temp)/Path(path).name
            p.write_bytes(clone)
            cl = CClassifier(clone, str(p), recovering=True)
            clone_chunks = clang_ast(str(p), defines)
            cl.run(clone_chunks, defines)
            cb = insertion+len(prefix)
            cl.occs = merge_hidden(cl.occs, recover_hidden(clone, str(p), clone_chunks, cl.occs, defines, (cb, cb+e-b)))
        for o in cl.occs:
            if cb <= o['start'] and o['end'] <= cb+e-b:
                o = dict(o, start=b+o['start']-cb, end=b+o['end']-cb)
                if uneval and (o['label'] != 'NONVAR' or o['role'].startswith('decl-name')):
                    o.update(inner=o.get('inner', o['label']), label='UNEVAL', role='uneval-operand',
                             uneval=uneval, basis=f'clang:recovered-{uneval}')
                else:
                    # Preserve the established policy role for an ordinary bound read.
                    if not uneval and o['label'] == 'READ':
                        o['role'] = 'vla-bound'
                    prefix = f'clang:recovered-{uneval}:' if uneval else 'clang:recovered-bound:'
                    o['basis'] = prefix + o['basis'].removeprefix('clang:')
                if uneval or (o['start'], o['end']) not in covered:
                    recovered.append(o)
                    covered.add((o['start'], o['end']))
    return recovered
