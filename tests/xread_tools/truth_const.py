"""Ask clang to evaluate ?: conditions in integer-constant-expression context.

Using clang preserves integer widths, unsigned conversions, enum/constexpr values
and sizeof semantics. Failure to produce a ConstantExpr value means unknown.
"""
import tempfile
import json
import subprocess
from collections import defaultdict
from pathlib import Path


class RecordedFailure(ValueError):
    """A recorded compiler exit or a missing probe in a completed AST."""


def condition_offset(loc, end=False):
    from truth_clang import loc_off
    if 'constant_offset' in loc:
        return loc['constant_offset']+(loc['constant_length'] if end else 0)
    return loc_off(loc,end)


def constant_conditions(src, path, chunks, defines=(), *, dialect=None, argv=None, cwd=None, receipt=None, cache_audit=None):
    from truth_clang import clang_ast, ast_children

    def span(n):
        r = n.get('range', {})
        return condition_offset(r.get('begin', {})), condition_offset(r.get('end', {}), True)

    conditions, statements, result = [], [], {}

    def visit(n):
        if argv is not None and n.get('kind') == 'BinaryConditionalOperator':
            # GNU omitted-middle selection is unsupported on the locked frame.
            # Refuse its arms for geometry and labels, never credit a dead update.
            result[n.get('id')] = None
        if n.get('kind') == 'ConditionalOperator':
            child = (n.get('inner') or [{}])[0]
            b, e = span(child)
            if b is not None and e is not None:
                conditions.append((n.get('id'), b, e))
            elif argv is not None:
                result[n.get('id')] = None  # unavailable source; refuse only its arms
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
        return result
    probes, names = [], {}
    for i, (ident, b, e) in enumerate(conditions):
        name = f'__prism818_truth_condition_{i}'
        names[name] = ident
        containers = [s for s, t in statements if s <= b and e <= t]
        # Global conditions can refer to preceding globals and enumerators.
        top = [span(n)[0] for n in chunks if span(n)[0] is not None and span(n)[0] <= b < (span(n)[1] or 0)]
        at = max(containers) if containers else max(top, default=0)
        texts = []
        expression=b'!!(' + src[b:e] + b')'
        if argv is not None:
            # A nonconstant condition must compile too, and remains unknown.
            expression=b'__builtin_constant_p(' + src[b:e] + b') ? (' + expression + b') : -1'
            if 'c++' in argv:
                local=name.encode()+b'_value'
                texts.append(b'constexpr int '+local+b' = '+expression+b'; ')
                expression=local
        texts.append(b'enum { ' + name.encode() + b' = ' + expression + b' }; ')
        probes.append((name, at, b''.join(texts)))

    def evaluate(batch):
        inserts = defaultdict(list)
        for name, at, text in batch: inserts[at].append(text)
        clone = src
        for at, texts in sorted(inserts.items(), reverse=True):
            clone = clone[:at] + b''.join(texts) + clone[at:]
        with tempfile.TemporaryDirectory(prefix='xread-constant-') as temp:
            p = Path(temp)/Path(path).name
            p.write_bytes(clone)
            if argv is None:
                ast = clang_ast(str(p), defines, dialect)
            else:
                # Overlay only this source in the unchanged, configured TU.
                overlay=Path(temp)/'overlay.json'
                overlay.write_text(json.dumps({'version':0,'roots':[{'type':'file','name':str(Path(path).resolve()),'external-contents':str(p),'use-external-name':False}]}))
                command=[*argv[:-1],'-ivfsoverlay',str(overlay),argv[-1]]
                proc=subprocess.run(command,cwd=cwd,capture_output=True,text=True)
                if receipt is not None:
                    attempts=receipt.setdefault('constant_attempts',[])
                    attempts.append(dict(conditions=[names[n] for n,_,_ in batch],argv=command,diagnostics=proc.stderr,returncode=proc.returncode))
                    receipt.update(constant_argv=attempts[0]['argv'],constant_diagnostics='\n'.join(a['diagnostics'] for a in attempts),constant_returncode=max(a['returncode'] for a in attempts))
                    if hasattr(cache_audit, 'check_inputs') and (attempts[0]['returncode'] or cache_audit.req['classify']):
                        cache_audit.check_inputs(argv, ('-ivfsoverlay', str(overlay)), attempts[-1])
                if proc.returncode: raise RecordedFailure('constant pass compiler error; partial AST refused')
                tree=json.loads(proc.stdout)
                if tree.get('kind')!='TranslationUnitDecl': raise ValueError('constant pass partial AST')
                ast=tree.get('inner',[])
        found = {}
        def values(n):
            if n.get('kind') == 'EnumConstantDecl' and n.get('name') in names:
                pending = list(n.get('inner', []))
                while pending:
                    value = pending.pop()
                    if value.get('kind') == 'ConstantExpr' and 'value' in value:
                        raw = value['value']
                        found[names[n['name']]] = int(raw == 'true') if raw in ('true', 'false') else int(raw)
                        break
                    pending.extend(value.get('inner', []))
            for child in ast_children(n): values(child)
        for n in ast: values(n)
        if argv is not None and any(names[n] not in found for n,_,_ in batch):
            raise RecordedFailure('constant pass missing probe result')
        return found

    try:
        found = evaluate(probes)
    except (ValueError, OSError) as error:
        if cache_audit is not None and not isinstance(error, RecordedFailure):
            cache_audit.append('constant pass ' + type(error).__name__)
        if argv is None: raise
        # A failed batch provides no constant truth. Retry from pristine source
        # per condition so malformed macro slices/scope cannot poison neighbours.
        found = {}
        for probe in probes:
            ident = names[probe[0]]
            try:
                found.update(evaluate([probe]))
            except (ValueError, OSError) as error:
                if cache_audit is not None and not isinstance(error, RecordedFailure):
                    cache_audit.append('constant retry ' + type(error).__name__)
                result[ident] = None
    result.update({ident:value for ident,value in found.items() if value in (0,1)})
    return result


def refused_arm_ranges(tree, constants):
    """Original-byte extents only; missing/foreign/macro locations are no wildcard."""
    from truth_clang import ast_children, loc_off
    ranges = []
    def arm(n):
        rng=n.get('range',{})
        b=loc_off(rng.get('begin',{})); e=loc_off(rng.get('end',{}),True)
        if b is not None and e is not None and b<e: ranges.append((b,e))
        for loc in [n.get('loc',{}),*rng.values()]:
            b=loc_off(loc); e=loc_off(loc,True)
            if b is not None and e is not None and b<e: ranges.append((b,e))
        for child in ast_children(n): arm(child)
    def visit(n):
        if n.get('kind') in ('ConditionalOperator','BinaryConditionalOperator') and n.get('id') in constants and constants[n['id']] is None:
            for child in n.get('inner',[])[1:]: arm(child)
        for child in ast_children(n): visit(child)
    visit(tree)
    return ranges
