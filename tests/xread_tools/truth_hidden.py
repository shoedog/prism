"""Recover expressions clang's JSON hides in type operands and array bounds.

Reparse a copy in the same enclosing scope, then map only the copied expression
back to the original bytes. No fixture or product source is modified.
"""
import re
import tempfile
from pathlib import Path

from truth_clang import CClassifier, clang_ast, loc_off, qt, ast_children, method_body_boundary
from truth_lex import lex_ranges, lexical_token, tokens, KEYWORDS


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


def ordinary_brackets(src, chunks):
    """AST-proven subscript/capture brackets, including overloaded subscripts."""
    masked, pairs = delimiters(src)
    by_end = {e: b for b, e in pairs.items() if masked[b:b+1] == b'['}
    ordinary = set()

    def visit(n):
        b, e = geometry(n)
        if n.get('kind') in ('ArraySubscriptExpr', 'CXXOperatorCallExpr') and e is not None and e-1 in by_end:
            ordinary.add(by_end[e-1])
        if n.get('kind') == 'LambdaExpr' and b in pairs:
            ordinary.add(b)
        for child in ast_children(n):
            visit(child)
    for n in chunks:
        visit(n)
    brackets = [(b, e) for b, e in pairs.items() if masked[b:b+1] == b'[']
    return brackets, ordinary


def complete_expression(chunks, src, b, e):
    """A complete copied expression permits ordinary unmatched-name handling.

    An enclosing function range or a RecoveryExpr is not evidence that a hidden
    leaf was parsed. Require the expression's own full range and no error node.
    """
    masked, _ = delimiters(src[b:e])
    start = b + len(masked) - len(masked.lstrip())
    end = b + len(masked.rstrip())

    def clean(n):
        return not n.get('containsErrors') and n.get('kind') != 'RecoveryExpr' and all(clean(c) for c in ast_children(n))

    def visit(n):
        if 'valueCategory' in n and geometry(n) == (start, end) and clean(n):
            return True
        return any(visit(c) for c in ast_children(n))
    return any(visit(n) for n in chunks)


def modification(typ):
    """Classify only an independently parsed, canonical operand type."""
    if not typ or 'dependent' in typ:
        return 'unknown'
    if re.search(r'\[(?!\d+\])[^\]]+\]', typ):
        return 'vm'
    if re.fullmatch(r'(?:(?:const|volatile|restrict|signed|unsigned|short|long|int|bool|_Bool|char|float|double|void)\b|\s|\*|[()]|\[\d+\])+', typ):
        return 'fixed'
    return 'unknown'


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
        for child in ast_children(n):
            visit(child, stack)
    for n in chunks:
        visit(n, [])

    regions = []  # start, end, forced unevaluation or evaluated bound
    types = []
    original_types = {}
    type_bounds = {}
    for m in re.finditer(rb'\b(typeof|__typeof__|typeof_unqual|decltype)\s*\(', masked):
        opening = m.end()-1
        # An ordinary function named typeof in an older dialect is evaluated.
        if opening in pairs and not any(start == m.start() and end == pairs[opening]+1
                and n.get('kind') in ('CallExpr','CXXMemberCallExpr') for start,end,n in nodes):
            types.append((opening+1, pairs[opening], m.group(1).decode()))
    for b, e, word in types:
        # Type operands with array bounds are handled below, one bound at a time.
        # An expression operand (including a statement expression) is recovered whole.
        first = masked[b:e].lstrip()
        type_operand = re.match(rb'(?:const\s+|volatile\s+)*(?:void|char|short|int|long|float|double|struct|union|unsigned|signed)\b', first)
        # Bind the written operand, not the type of its initializer or a
        # containing declaration with additional array/pointer declarators.
        if word != 'decltype':
            expr = re.sub(rb'\s+', b'', masked[b:e]).decode(errors='replace')
            names = ('typeof_unqual',) if word == 'typeof_unqual' else ('typeof', '__typeof__')
            spellings = {name+'('+expr+')' for name in names}
            for start,end,owner in sorted(nodes, key=lambda item:item[1]-item[0]):
                if not (start <= b and e <= end):
                    continue
                ty = owner.get('argType') or owner.get('type') or {}
                if re.sub(r'\s+', '', ty.get('qualType','')) in spellings:
                    original_types[b,e] = modification(ty.get('desugaredQualType',''))
                    break
            if type_operand:
                type_bounds[b,e] = original_types.get((b,e),'unknown')
        if not type_operand:
            regions.append((b, e, 'decltype' if word == 'decltype' else 'typeof'))

    def prototype_owner(n, opening):
        if n.get('kind') != 'VarDecl' or not re.match(r'^[^()[\]]*\(\s*\*[^)]*\)\s*\(', qt(n)):
            return False
        initializers = [geometry(c)[0] for c in n.get('inner', []) if geometry(c)[0] is not None]
        return not initializers or opening < min(initializers)

    for opening, closing in sorted(pairs.items()):
        if masked[opening:opening+1] != b'[' or opening in lambdas:
            continue
        # Exclude only the subscript's own brackets. Its index can contain a
        # cast/sizeof/statement expression with genuine hidden type bounds.
        if any(closing == e-1 for _, e in subscripts):
            continue
        owners = [n for b, e, n in nodes if b <= opening and closing < e and
                  (n.get('kind') == 'ParmVarDecl' or '[' in qt(n) or '[' in (n.get('argType') or {}).get('qualType', '') or
                   prototype_owner(n, opening)) and
                  n.get('kind') in ('VarDecl', 'ParmVarDecl', 'TypedefDecl', 'TypeAliasDecl',
                                    'CStyleCastExpr', 'CXXStaticCastExpr', 'UnaryExprOrTypeTraitExpr')]
        if owners and not any(b <= opening and closing < e for b, e, _ in regions):
            prototype = any(prototype_owner(n, opening) for n in owners)
            pointer_size = any(n.get('kind') == 'UnaryExprOrTypeTraitExpr' and n.get('name') == 'sizeof' and
                               re.match(r'^[^()[\]]*\(\s*\*[^()]*\)\s*\[', (n.get('argType') or {}).get('qualType', '')) for n in owners)
            regions.append((opening+1, closing, 'prototype-bound' if prototype else 'sizeof-pointer-bound' if pointer_size else None))

    covered = {(o['start'], o['end']) for o in occs}
    recovered = []
    for b, e, uneval in sorted(regions):
        if window and not (window[0] <= b and e <= window[1]):
            continue
        enclosing = [st for s, t, st in stacks if s <= b and e <= t]
        if enclosing:
            uneval = context.unevaluated(max(enclosing, key=len) + [{}]) or uneval
        bound_fact = next((fact for (start,end),fact in type_bounds.items()
                           if start <= b and e <= end), None) if not uneval else None
        if not uneval:
            # Typedef and sizeof type nodes sometimes expose the bound AST.
            # Give their reads the same role as reparsed bound reads without
            # replacing ordinary WRITE/ESCAPE/declaration/UNEVAL classifications.
            recovered.extend(dict(o, role='vla-bound') for o in occs
                             if b <= o['start'] and o['end'] <= e and
                             o['label'] == 'READ' and o['role'] != 'vla-bound')
        leaves = [(s, t, name) for s, t, name in tokens(src[b:e], lex_ranges(src[b:e])) if name not in KEYWORDS]
        if not leaves or (not uneval and not bound_fact and all((b+s, b+t) in covered for s, t, _ in leaves)):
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
            typeof_fact = bound_fact
            if uneval == 'typeof':
                # Preserve the original type across earlier declarators in this
                # statement. The copy only supplies omitted expression geometry.
                clean, _ = delimiters(clone[cb:cb+e-b])
                exact = cb+len(clean)-len(clean.lstrip()), cb+len(clean.rstrip())
                def operand_type(n):
                    if (geometry(n) == exact and 'valueCategory' in n and
                            n.get('kind') != 'ImplicitCastExpr' and not n.get('containsErrors')):
                        return (n.get('type') or {}).get('desugaredQualType', qt(n))
                    return next((t for child in ast_children(n) if (t := operand_type(child))), None)
                typ = next((t for n in clone_chunks if (t := operand_type(n))), '')
                typeof_fact = original_types.get((b,e), modification(typ)) if complete_expression(
                    clone_chunks, clone, cb, cb+e-b) else 'unknown'
                if typeof_fact != 'fixed':
                    uneval = None
            method_bodies = []
            def bodies(n, stack):
                stack = stack + [n]
                if len(stack) > 1 and method_body_boundary(stack, len(stack)-2):
                    s, t = geometry(n)
                    if s is not None and t is not None and cb <= s and t <= cb+e-b:
                        method_bodies.append((s, t))
                for child in ast_children(n):
                    bodies(child, stack)
            for chunk in clone_chunks:
                bodies(chunk, [])
            cl.occs = merge_hidden(cl.occs, recover_hidden(clone, str(p), clone_chunks, cl.occs, defines, (cb, cb+e-b)))
            if getattr(clone_chunks, 'reduced_requires', False):
                from truth_requires import recover_requirements
                cl.occs = merge_hidden(cl.occs, recover_requirements(clone, str(p), clone_chunks, defines))
            # The ordinary classifier deliberately omits designators, function
            # declarations and closure-internal names. Do not turn these holes
            # back into variable occurrences merely because they were copied
            # from a bound. Incomplete parses retain the explicit lexical guess.
            if complete_expression(clone_chunks, clone, cb, cb+e-b):
                clone_covered = {(o['start'], o['end']) for o in cl.occs}
                for s, t, name in leaves:
                    if (cb+s, cb+t) not in clone_covered and (b+s, b+t) not in covered:
                        candidate = lexical_token(src, b+s, b+t, name, context.var_names)
                        if candidate['basis'] != 'lexical:array-bound':
                            continue  # this repair only replaces array-bound guesses
                        recovered.append(lexical_token(src, b+s, b+t, name,
                                                       context.var_names, array_bound=False))
                        covered.add((b+s, b+t))
        for o in cl.occs:
            if cb <= o['start'] and o['end'] <= cb+e-b:
                own_scope = any(s <= o['start'] and o['end'] <= t for s, t in method_bodies)
                o = dict(o, start=b+o['start']-cb, end=b+o['end']-cb)
                if typeof_fact and not own_scope:
                    o['typeof_operand'] = typeof_fact
                if typeof_fact == 'unknown' and bound_fact is None and not own_scope and o['label'] not in ('NONVAR', 'UNEVAL'):
                    o.update(label='UNKNOWN', role='typeof-evidence', basis='unresolved:typeof-operand')
                elif o['basis'].startswith('lexical:'):
                    pass  # recursive mapping must not attest a lexical omission as clang
                elif uneval and not own_scope and (o['label'] != 'NONVAR' or o['role'].startswith('decl-name')):
                    o.update(inner=o.get('inner', o['label']), label='UNEVAL', role='uneval-operand',
                             uneval=uneval, basis=f'clang:recovered-{uneval}')
                else:
                    # Preserve the established policy role for an ordinary bound read.
                    if not uneval and not own_scope and o['label'] == 'READ':
                        o['role'] = 'vla-bound'
                    prefix = f'clang:recovered-{uneval}:' if uneval else 'clang:recovered-bound:'
                    o['basis'] = prefix + o['basis'].removeprefix('clang:')
                if uneval or typeof_fact or (o['start'], o['end']) not in covered:
                    recovered.append(o)
                    covered.add((o['start'], o['end']))
    return recovered
