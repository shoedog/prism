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


def deferred_edge(stack):
    parent, child = stack[-2:]
    kind = parent.get('kind')
    if method_body_boundary(stack, len(stack)-2):
        return True
    if kind in ('FieldDecl', 'ParmVarDecl') and parent.get('hasInClassInitializer', parent.get('init')):
        return True
    if kind != 'LambdaExpr' or child.get('kind') not in ('CompoundStmt', 'CoroutineBodyStmt'):
        return False
    # Only a direct, ordinary invocation shares the outer evaluation context.
    current = parent
    for ancestor in reversed(stack[:-2]):
        if ancestor.get('kind') in ('ParenExpr','MaterializeTemporaryExpr','ImplicitCastExpr','ExprWithCleanups'):
            current = ancestor
            continue
        args = ancestor.get('inner', [])
        if ancestor.get('kind') != 'CXXOperatorCallExpr' or len(args) < 2 or args[1] is not current:
            return True
        def call_operator(n):
            if n.get('kind') == 'CXXMethodDecl' and n.get('name') == 'operator()':
                yield n
            elif n.get('kind') in ('CXXRecordDecl','FunctionTemplateDecl'):
                for member in ast_children(n):
                    if member.get('kind') in ('CXXMethodDecl','FunctionTemplateDecl'):
                        yield from call_operator(member)
        def refers_to_call(n):
            return ((n.get('referencedDecl') or {}).get('name') == 'operator()'
                    or any(refers_to_call(c) for c in ast_children(n)))
        closure = next((c for c in ast_children(parent) if c.get('kind') == 'CXXRecordDecl'), {})
        return (not refers_to_call(args[0]) or any(p.get('explicitObjectParameter')
                for method in call_operator(closure) for p in ast_children(method)))
    return True


def recover_hidden(src, path, chunks, occs, defines=(), window=None, dialect=None):
    """Classify omitted bounds/typeof/decltype with the ordinary AST classifier."""
    masked, pairs = delimiters(src)
    nodes, insertions, subscripts, lambdas, stacks = [], [], [], [], []
    context = CClassifier(src, path, dialect=dialect)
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
    operator_starts = {}
    original_types = {}
    ambiguous_calls = set()
    type_bounds = {}
    for m in re.finditer(rb'\b(typeof|__typeof__|typeof_unqual|decltype)\s*\(', masked):
        opening = m.end()-1
        if opening not in pairs:
            continue
        def ordinary_callee(n):
            children = n.get('inner', [])
            # For overloaded operator(), the object is the first implicit argument.
            slots = children[:2] if n.get('kind') == 'CXXOperatorCallExpr' else children[:1]
            return any(s is not None and t is not None and s <= m.start() < t
                       for s,t in map(geometry, slots))
        calls = [n for _,end,n in nodes if end == pairs[opening]+1 and
                 n.get('kind') in ('CallExpr','CXXMemberCallExpr','CXXOperatorCallExpr') and ordinary_callee(n)]
        if calls:
            if getattr(chunks, 'clean', True) or not re.match(rb'\s*[a-zA-Z_]\w*\s*;', masked[pairs[opening]+1:]):
                continue
            ambiguous_calls.add((opening+1, pairs[opening]))
        operator_starts[opening+1, pairs[opening]] = m.start()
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
                printed = re.sub(r'\s+', '', ty.get('qualType',''))
                # Clang may simplify a written VLA bound in its type spelling.
                # Bind a bare declarator by its source range in that case.
                bare = (owner.get('kind') == 'VarDecl' and start == operator_starts[b,e]
                        and re.fullmatch(rb'\s*'+re.escape(owner.get('name','').encode()), masked[e+1:end])
                        and any(printed.startswith(name+'(') and printed.endswith(')') for name in names))
                if printed in spellings or bare:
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
        # Moving across a declaration can change the meaning of a copied name,
        # even in a recursively recovered bound. Refuse that entire transfer.
        lo, hi = sorted((insertion, b))
        crossed = {n.get('name') for _,_,n in nodes if n.get('kind','').endswith('Decl')
                   and (pos := loc_off(n.get('loc', {}))) is not None and lo <= pos < hi}
        # A prototype/body transfer has no common statement scope. A crossed
        # directive, block or completed declaration can import names without
        # spelling them. Neither admits a type fact for copied tokens.
        prefix_changes_scope = (re.search(rb'[{};\\]|\busing\b', masked[lo:hi]) or
                                any(k == 'directive' for _,_,k in lex_ranges(src[lo:hi])))
        unsafe_binding = not containers or prefix_changes_scope or any(name in crossed for _,_,name in leaves)
        clone = src[:insertion] + prefix + src[b:e] + suffix + src[insertion:]
        with tempfile.TemporaryDirectory(prefix='xread-hidden-') as temp:
            p = Path(temp)/Path(path).name
            p.write_bytes(clone)
            cl = CClassifier(clone, str(p), recovering=True, dialect=dialect)
            clone_chunks = clang_ast(str(p), defines, dialect)
            cl.run(clone_chunks, defines)
            cb = insertion+len(prefix)
            typeof_fact = bound_fact
            if uneval == 'typeof':
                # Preserve the original type across earlier declarators in this
                # statement. The copy only supplies omitted expression geometry.
                typeof_fact = original_types.get((b,e), 'unknown')
                clean_copy = complete_expression(clone_chunks, clone, cb, cb+e-b)
                if not clean_copy or (b,e) in ambiguous_calls:
                    typeof_fact = 'unknown'
                elif ((b,e) not in original_types and containers and not unsafe_binding
                      and getattr(chunks, 'clean', False)
                      and not re.search(rb'[{};,#=\\]|\busing\b', masked[insertion:b])):
                    # Some builtins omit their type arguments entirely in JSON.
                    # A type-name at the original operand bytes distinguishes a
                    # type-taking operator from a call. Only infer the hidden
                    # type across a binding-equivalent prefix in this block.
                    probe = Path(temp)/('type-use'+p.suffix)
                    probe.write_bytes(src[:b] + b'int' + src[e:])
                    if getattr(clang_ast(str(probe), defines, dialect), 'clean', False):
                        clean, _ = delimiters(clone[cb:cb+e-b])
                        exact = cb+len(clean)-len(clean.lstrip()), cb+len(clean.rstrip())
                        def copied_types(n):
                            if (geometry(n) == exact and 'valueCategory' in n and
                                    n.get('kind') != 'ImplicitCastExpr' and not n.get('containsErrors')):
                                yield modification((n.get('type') or {}).get('desugaredQualType', qt(n)))
                            for child in ast_children(n):
                                yield from copied_types(child)
                        facts = {fact for chunk in clone_chunks for fact in copied_types(chunk)}
                        if len(facts) == 1:
                            typeof_fact = facts.pop()
                if typeof_fact != 'fixed':
                    uneval = None
            deferred_ranges = []
            def bodies(n, stack):
                stack = stack + [n]
                if len(stack) > 1 and deferred_edge(stack):
                    s, t = geometry(n)
                    if s is not None and t is not None and cb <= s and t <= cb+e-b:
                        deferred_ranges.append((s, t))
                for child in ast_children(n):
                    if n.get('kind') != 'LambdaExpr' or child.get('kind') != 'CXXRecordDecl':
                        bodies(child, stack)
            for chunk in clone_chunks:
                bodies(chunk, [])
            cl.occs = merge_hidden(cl.occs, recover_hidden(clone, str(p), clone_chunks, cl.occs, defines, (cb, cb+e-b), dialect))
            if getattr(clone_chunks, 'reduced_requires', False):
                from truth_requires import recover_requirements
                cl.occs = merge_hidden(cl.occs, recover_requirements(clone, str(p), clone_chunks, defines, dialect))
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
                own_scope = any(s <= o['start'] and o['end'] <= t for s, t in deferred_ranges)
                o = dict(o, start=b+o['start']-cb, end=b+o['end']-cb)
                if unsafe_binding and (uneval == 'typeof' or typeof_fact or o.get('typeof_operand')
                                       or b'typeof' in src[b:e]):
                    o.update(label='UNKNOWN', role='typeof-evidence', basis='unresolved:copied-binding',
                             typeof_operand='unknown')
                    recovered.append(o)
                    covered.add((o['start'], o['end']))
                    continue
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
