"""Recover simple requirements when clang's JSON lambda dumper crashes.

Only a complete, independently dumped expression is admitted. Clones erase the
original requires expressions before exposing one requirement in its local scope.
All surviving identifier bytes keep their original spelling and byte positions.
"""
import re
import tempfile
from pathlib import Path


def requirements(src):
    from truth_hidden import delimiters
    masked, pairs = delimiters(src)
    result = []
    for m in re.finditer(rb'\brequires\s*\{', masked):
        opening = m.end()-1
        if opening not in pairs:
            continue
        end = pairs[opening]
        # Split only top-level simple requirements. Nested blocks, lambda bodies
        # and statement expressions own their semicolons.
        i, start, parts = opening+1, opening+1, []
        while i < end:
            if i in pairs:
                i = pairs[i]+1
                continue
            if masked[i:i+1] == b';':
                b = start + len(masked[start:i])-len(masked[start:i].lstrip())
                e = len(masked[:i].rstrip())
                if b < e:
                    parts.append((b, e))
                start = i+1
            i += 1
        result.append((m.start(), end+1, parts))
    return result


def erase_requirements(src, regions):
    clone = bytearray(src)
    for b, e, _ in regions:
        clone[b:e] = b'true' + bytes(10 if x == 10 else 32 for x in src[b+4:e])
    return bytes(clone)


def dump_without_requirements(src, path, defines, dialect=None):
    from truth_clang import clang_ast
    regions = requirements(src)
    if not regions:
        return []
    with tempfile.TemporaryDirectory(prefix='xread-requires-scope-') as temp:
        p = Path(temp)/Path(path).name
        p.write_bytes(erase_requirements(src, regions))
        return clang_ast(str(p), defines, dialect)


def recover_requirements(src, path, chunks, defines=(), dialect=None):
    from truth_clang import CClassifier, ast_children, clang_ast
    from truth_hidden import complete_expression, geometry
    regions = requirements(src)
    if not regions:
        return []
    statements = []
    def visit(n):
        if n.get('kind') == 'CompoundStmt':
            statements.extend(geometry(c) for c in n.get('inner', []))
        for c in ast_children(n):
            visit(c)
    for n in chunks:
        visit(n)
    reduced = erase_requirements(src, regions)
    result = []
    for rb, re_, parts in regions:
        containers = [b for b, e in statements if b is not None and e is not None and b <= rb and re_ <= e]
        if not containers:
            continue
        at = max(containers)
        for b, e in parts:
            # Type and nested requirements are not expression statements.
            if re.match(rb'(typename|requires)\b', src[b:e]):
                continue
            prefix = b'(void)('
            clone = reduced[:at]+prefix+src[b:e]+b'); '+reduced[at:]
            cb = at+len(prefix)
            with tempfile.TemporaryDirectory(prefix='xread-requires-expression-') as temp:
                p = Path(temp)/Path(path).name
                p.write_bytes(clone)
                ast = clang_ast(str(p), defines, dialect)
                if not complete_expression(ast, clone, cb, cb+e-b):
                    continue
                cl = CClassifier(clone, str(p), recovering=True, dialect=dialect)
                cl.run(ast, defines)
                # The ordinary walker skips the implicit closure class. Its
                # call operator is nevertheless a real AST route to lambda
                # parameters, including generic parameter packs.
                def parameters(n):
                    if n.get('kind') == 'CXXMethodDecl' and n.get('name') == 'operator()':
                        for param in n.get('inner', []):
                            if param.get('kind') == 'ParmVarDecl':
                                cl.walk(param, [n])
                    for child in ast_children(n):
                        parameters(child)
                for node in ast:
                    parameters(node)
            for o in cl.occs:
                if cb <= o['start'] and o['end'] <= cb+e-b:
                    o = dict(o, start=b+o['start']-cb, end=b+o['end']-cb)
                    if o['label'] != 'NONVAR' or o['role'].startswith('decl-name'):
                        o.update(inner=o.get('inner', o['label']), label='UNEVAL', role='uneval-operand',
                                 uneval='requires', basis='clang:recovered-requires')
                    result.append(o)
    return result
