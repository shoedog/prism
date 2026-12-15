"""Positive non-variable truth. Missing labels and known spellings prove nothing.

Only exact clang lexer tokens already in the frozen geometry can earn evidence.
Type/function names require token-local AST resolution, never a name dictionary.
"""
from bisect import bisect_left
from truth_cindex import annotated_tokens

TYPES = {'StructDecl', 'UnionDecl', 'ClassDecl', 'EnumDecl', 'TypedefDecl',
         'TypeAliasDecl', 'TemplateTypeParameter', 'ClassTemplate',
         'ClassTemplatePartialSpecialization', 'TypeAliasTemplateDecl'}
FUNCTIONS = {'FunctionDecl', 'CXXMethod', 'Constructor', 'Destructor',
             'ConversionFunction', 'FunctionTemplate'}
VARIABLES = {'VarDecl', 'ParmDecl', 'FieldDecl', 'BindingDecl', 'DecompositionDecl'}


def classify_token(token, text):
    """Return a positive class, or None (an evidence refusal)."""
    if token['macro']: return None
    kind, ref = token['cursor_kind'], token['reference_kind']
    if token['token_kind'] == 1 and text not in ('override', 'final'):
        return 'KEYWORD'  # CXToken_Keyword: dialect-aware clang lexer result
    if token['token_kind'] == 3:
        return 'LITERAL'  # CXToken_Literal, including string/char prefixes/raw strings
    if token['token_kind'] != 2: return None  # CXToken_Identifier
    if kind in VARIABLES or ref in VARIABLES: return None
    if token['cursor_offset'] != token['start']: return None
    if kind in TYPES or kind in ('TypeRef', 'TemplateRef') and ref in TYPES:
        return 'TYPE'
    if kind in FUNCTIONS or kind in ('DeclRefExpr', 'MemberRefExpr') and ref in FUNCTIONS:
        return 'FUNCTION'
    return None


def namespace_scope_operator(src, rows, index):
    token = rows[index]
    if (token['cursor_kind'] != 'NamespaceRef' or token['reference_kind'] != 'Namespace'
            or token['token_kind'] != 2 or token['cursor_offset'] != token['start'] or token['macro']):
        return None
    # A using-directive or alias RHS can have exactly the same cursor pair.
    # Require the next non-comment clang token to be an original scope operator.
    index += 1
    while index < len(rows) and rows[index]['token_kind'] == 4:  # CXToken_Comment
        index += 1
    if index < len(rows):
        op = rows[index]
        if op['token_kind'] == 0 and not op['macro'] and src[op['start']:op['end']] == b'::':
            return [op['start'], op['end']]
    return None


def supplement(src, path, tu, argv, cwd, compiler, tree, mapped, existing):
    rows, receipt = annotated_tokens(path, tu, argv, cwd, compiler, len(src))
    # Existing variable truth (even NONVAR parameter/no-init roles) wins. Also
    # protect an overlapping variable occurrence, not just exact matches.
    occupied = sorted((o['start'], o['end']) for o in existing)
    starts, ends = [], []
    for a, b in occupied:
        starts.append(a); ends.append(max(b, ends[-1] if ends else b))
    mapped = set(map(tuple, mapped))
    attributes = set()
    def visit(n):
        if n.get('kind') in ('OverrideAttr', 'FinalAttr'):
            r = n.get('range', {}); a, b = r.get('begin', {}), r.get('end', {})
            if 'offset' in a and 'offset' in b:
                attributes.add((a['offset'], b['offset'] + b.get('tokLen', 0)))
        for ch in n.get('inner', []) + n.get('array_filler', []): visit(ch)
    visit(tree)
    result = []
    cpp = argv[1:3] == ['-x', 'c++']
    for index, token in enumerate(rows):
        a, b = token['start'], token['end']
        if (a, b) not in mapped: continue
        i = bisect_left(starts, b) - 1
        if i >= 0 and ends[i] > a: continue
        text = src[a:b].decode()
        label = classify_token(token, text)
        # Contextual specifiers are identifiers, including in C++ variable
        # declarations. Only clang's exact attribute node grants this evidence.
        if not token['macro'] and (a, b) in attributes and text in ('override', 'final'):
            label = 'CONTEXTUAL'
        if label:
            result.append(dict(start=a, end=b, text=text, label='NONVAR_' + label,
                role='positive-nonvariable', basis='clang:token+cursor', evidence=token))
        elif cpp:
            operator = namespace_scope_operator(src, rows, index)
            if operator:
                result.append(dict(start=a, end=b, text=text, label='NONVAR', role='other-name',
                    basis='clang:namespace-qualifier', evidence=dict(token, scope_operator=operator)))
    return result, receipt
