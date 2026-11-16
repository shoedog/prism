"""Ask clang to evaluate ?: conditions in integer-constant-expression context.

Using clang preserves integer widths, unsigned conversions, enum/constexpr values
and sizeof semantics. Failure to produce a ConstantExpr value means unknown.
"""
import tempfile
from collections import defaultdict
from pathlib import Path


def constant_conditions(src, path, chunks, defines=()):
    from truth_clang import clang_ast, loc_off, ast_children

    def span(n):
        r = n.get('range', {})
        return loc_off(r.get('begin', {})), loc_off(r.get('end', {}), True)

    conditions, statements = [], []

    def visit(n):
        if n.get('kind') == 'ConditionalOperator':
            child = (n.get('inner') or [{}])[0]
            b, e = span(child)
            if b is not None and e is not None:
                conditions.append((n.get('id'), b, e))
        if n.get('kind') == 'CompoundStmt':
            for child in n.get('inner', []):
                b, e = span(child)
                if b is not None and e is not None:
                    statements.append((b, e))
        for child in ast_children(n):
            visit(child)
    for n in chunks:
        visit(n)
    if not conditions:
        return {}
    inserts, names = defaultdict(list), {}
    for i, (ident, b, e) in enumerate(conditions):
        name = f'__prism818_truth_condition_{i}'
        names[name] = ident
        containers = [s for s, t in statements if s <= b and e <= t]
        # Global conditions can refer to preceding globals and enumerators.
        top = [span(n)[0] for n in chunks if span(n)[0] is not None and span(n)[0] <= b < (span(n)[1] or 0)]
        at = max(containers) if containers else max(top, default=0)
        inserts[at].append(b'enum { ' + name.encode() + b' = !!(' + src[b:e] + b') }; ')
    clone = src
    for at, texts in sorted(inserts.items(), reverse=True):
        clone = clone[:at] + b''.join(texts) + clone[at:]
    with tempfile.TemporaryDirectory(prefix='xread-constant-') as temp:
        p = Path(temp)/Path(path).name
        p.write_bytes(clone)
        ast = clang_ast(str(p), defines)
    result = {}

    def values(n):
        if n.get('kind') == 'EnumConstantDecl' and n.get('name') in names:
            pending = list(n.get('inner', []))
            while pending:
                value = pending.pop()
                if value.get('kind') == 'ConstantExpr' and 'value' in value:
                    raw = value['value']
                    result[names[n['name']]] = int(raw == 'true') if raw in ('true', 'false') else int(raw)
                    break
                pending.extend(value.get('inner', []))
        for child in ast_children(n):
            values(child)
    for n in ast:
        values(n)
    return result
