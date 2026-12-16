//! S2 fixtures, second file (groups `read_*` and `chain_*`); GENERATED with `read_fixtures.rs`.

pub(super) const READ_BARE_RETURN: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q\n";
pub(super) const READ_ASSIGN: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    v = q\n    return v\n";
pub(super) const READ_CALL_ARGUMENT: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return use(q)\n";
pub(super) const READ_KEYWORD_ARGUMENT: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return use(k=q)\n";
pub(super) const READ_KEYWORD_NAME_ONLY: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return use(q=1)\n";
pub(super) const READ_ATTRIBUTE_NAME_ONLY: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return other.q\n";
pub(super) const READ_SUBSCRIPT_INDEX: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return table[q]\n";
pub(super) const READ_SUBSCRIPT_BASE: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q[0]\n";
pub(super) const READ_DICT_LITERAL: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return {q: q}\n";
pub(super) const READ_LIST_LITERAL: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return [q, 1]\n";
pub(super) const READ_STARRED: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return use(*q)\n";
pub(super) const READ_DICT_SPLAT: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return {**q}\n";
pub(super) const READ_FSTRING: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return f\"{q}\"\n";
pub(super) const READ_FSTRING_NESTED: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return f\"{1:{q}}\"\n";
pub(super) const READ_FSTRING_DEBUG: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return f\"{q=}\"\n";
pub(super) const READ_COMPARE_BOOL: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q == 1 and not q\n";
pub(super) const READ_CONDITIONAL: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q if q else 1\n";
pub(super) const READ_IF_CONDITION: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    if q:\n        return 1\n    return 2\n";
pub(super) const READ_ELIF_CONDITION: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    if x:\n        return 1\n    elif q:\n        return 2\n    return 3\n";
pub(super) const READ_WHILE_CONDITION: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    while q:\n        break\n    return 2\n";
pub(super) const READ_FOR_ITER: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    for x in q:\n        use(x)\n    return 1\n";
pub(super) const READ_WITH_ITEM: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    with q:\n        pass\n    return 1\n";
pub(super) const READ_WITH_ITEM_ALIAS: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    with q as w:\n        use(w)\n    return 1\n";
pub(super) const READ_ASSERT: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    assert q, q\n    return 1\n";
pub(super) const READ_RAISE: &str =
    "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    raise q\n";
pub(super) const READ_DELETE_OTHER: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    del q.x\n    return 1\n";
pub(super) const READ_YIELD_VALUE: &str =
    "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    yield q\n";
pub(super) const READ_LAMBDA_BODY: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return lambda: q\n";
pub(super) const READ_LAMBDA_DEFAULT: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return lambda a=q: a\n";
pub(super) const READ_LIST_COMP: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return [q for x in ()]\n";
pub(super) const READ_LIST_COMP_FIRST_ITER: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return [x for x in q]\n";
pub(super) const READ_LIST_COMP_CONDITION: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return [x for x in () if q]\n";
pub(super) const READ_DICT_COMP: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return {x: q for x in ()}\n";
pub(super) const READ_GENERATOR_ARG: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return use(x for x in q)\n";
pub(super) const READ_NESTED_DEF: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    def g():\n        return q\n    return g\n";
pub(super) const READ_NESTED_DEF_DEFAULT: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    def g(a=q):\n        return a\n    return g\n";
pub(super) const READ_NESTED_DEF_DECORATOR: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    @use(q)\n    def g():\n        pass\n    return g\n";
pub(super) const READ_NESTED_CLASS_BASE: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    class C(q):\n        pass\n    return C\n";
pub(super) const READ_NESTED_CLASS_BODY: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    class C:\n        value = q\n    return C\n";
pub(super) const READ_NESTED_ASYNC_DEF: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\nasync def f(q: str):\n    async def g():\n        return q\n    return g\n";
pub(super) const READ_ANNOTATION_BARE: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    x: q\n    return 1\n";
pub(super) const READ_ANNOTATION_WITH_VALUE: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    x: q = 1\n    return x\n";
pub(super) const READ_ANNOTATION_VALUE_READS: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    x: int = q\n    return x\n";
pub(super) const READ_ANNOTATION_TARGET_SUBSCRIPT: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    t[q]: int = 1\n    return 1\n";
pub(super) const READ_ANNOTATION_TARGET_NO_VALUE: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    t[q]: int\n    return 1\n";
pub(super) const READ_ANNOTATION_GENERIC: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    x: Optional[q] = 1\n    return x\n";
pub(super) const READ_AFTER_RETURN: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return 1\n    use(q)\n";
pub(super) const READ_AFTER_RAISE: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    raise ValueError()\n    use(q)\n";
pub(super) const READ_AFTER_RETURN_SAME_LINE: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return 1; use(q)\n";
pub(super) const READ_BEFORE_RETURN_SAME_LINE: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    use(q); return 1\n";
pub(super) const READ_RETURN_VALUE_ITSELF: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q\n";
pub(super) const READ_AFTER_RETURN_IN_IF: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    if x:\n        return 1\n    use(q)\n    return 2\n";
pub(super) const READ_AFTER_RETURN_IN_ELSE: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    if x:\n        pass\n    else:\n        return 1\n        use(q)\n    return 2\n";
pub(super) const READ_AFTER_RETURN_IN_ELIF: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    if x:\n        pass\n    elif y:\n        return 1\n        use(q)\n    return 2\n";
pub(super) const READ_AFTER_BREAK_IN_FOR: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    for x in ():\n        break\n        use(q)\n    return 1\n";
pub(super) const READ_AFTER_CONTINUE_IN_WHILE: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    while x:\n        continue\n        use(q)\n    return 1\n";
pub(super) const READ_FOR_ELSE_AFTER_BREAK: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    for x in ():\n        pass\n    else:\n        raise ValueError()\n        use(q)\n    return 1\n";
pub(super) const READ_AFTER_RETURN_IN_TRY: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    try:\n        return 1\n        use(q)\n    finally:\n        pass\n";
pub(super) const READ_AFTER_RETURN_IN_WITH: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    with a:\n        return 1\n        use(q)\n";
pub(super) const READ_AFTER_RETURN_IN_EXCEPT: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    try:\n        pass\n    except E:\n        return 1\n        use(q)\n    return 2\n";
pub(super) const READ_AFTER_RETURN_IN_FINALLY: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    try:\n        pass\n    finally:\n        return 1\n        use(q)\n";
pub(super) const READ_AFTER_RETURN_IN_TRY_ELSE: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    try:\n        pass\n    except E:\n        pass\n    else:\n        return 1\n        use(q)\n    return 2\n";
pub(super) const READ_AFTER_RETURN_IN_MATCH: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    match x:\n        case 1:\n            return 1\n            use(q)\n    return 2\n";
pub(super) const READ_AFTER_RETURN_IN_CLASS: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    class C:\n        return_ = 1\n    use(q)\n    return 1\n";
pub(super) const READ_IF_AFTER_TERMINAL_BRANCH: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    if x:\n        return 1\n    else:\n        use(q)\n    return 2\n";
pub(super) const READ_TRY_BODY_READ: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    try:\n        use(q)\n    except E:\n        use(q)\n    finally:\n        use(q)\n";
pub(super) const READ_REASSIGNED: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    q = 'local'\n    return q\n";
pub(super) const READ_REASSIGNED_AFTER: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    use(q)\n    q = 'local'\n";
pub(super) const READ_AUGMENTED: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    q += 'x'\n    return q\n";
pub(super) const READ_ANNOTATED_REBINDING: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    q: str = 'local'\n    return q\n";
pub(super) const READ_ANNOTATED_DECLARATION_ONLY: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    q: str\n    return 1\n";
pub(super) const READ_TUPLE_TARGET: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    q, r = 1, 2\n    return q\n";
pub(super) const READ_STARRED_TARGET: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    *q, r = [1, 2]\n    return q\n";
pub(super) const READ_FOR_TARGET: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    for q in ['x']:\n        pass\n    return q\n";
pub(super) const READ_FOR_TUPLE_TARGET: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    for q, r in [(1, 2)]:\n        pass\n    return 1\n";
pub(super) const READ_WITH_TARGET: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    with a as q:\n        pass\n    return q\n";
pub(super) const READ_WITH_TUPLE_TARGET: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    with a as (q, r):\n        pass\n    return q\n";
pub(super) const READ_EXCEPT_TARGET: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    try:\n        pass\n    except ValueError as q:\n        pass\n    return q\n";
pub(super) const READ_WALRUS: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    if (q := 1):\n        pass\n    return q\n";
pub(super) const READ_IMPORT_ALIAS: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    import math as q\n    return q\n";
pub(super) const READ_IMPORT_PLAIN: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    import q\n    return q\n";
pub(super) const READ_IMPORT_FROM: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    from m import q\n    return q\n";
pub(super) const READ_IMPORT_FROM_ALIAS: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    from m import n as q\n    return q\n";
pub(super) const READ_IMPORT_DOTTED: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    import q.sub\n    return q\n";
pub(super) const READ_DELETE: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    del q\n    return 1\n";
pub(super) const READ_DELETE_TUPLE: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    del (q, r)\n    return 1\n";
pub(super) const READ_GLOBAL_DECL: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    global q\n    return q\n";
pub(super) const READ_NONLOCAL_IN_NESTED: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    def g():\n        nonlocal q\n    return q\n";
pub(super) const READ_GLOBAL_IN_NESTED: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    def g():\n        global q\n    return q\n";
pub(super) const READ_NESTED_PARAM: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    def g(q):\n        return q\n    return q\n";
pub(super) const READ_NESTED_PARAM_DEFAULT: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    def g(a, q=1):\n        return q\n    return q\n";
pub(super) const READ_NESTED_KWONLY: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    def g(*, q):\n        return q\n    return q\n";
pub(super) const READ_NESTED_VARARG: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    def g(*q):\n        return q\n    return q\n";
pub(super) const READ_NESTED_KWARG: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    def g(**q):\n        return q\n    return q\n";
pub(super) const READ_NESTED_DEF_NAME: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    def q():\n        pass\n    return q\n";
pub(super) const READ_NESTED_CLASS_NAME: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    class q:\n        pass\n    return q\n";
pub(super) const READ_LAMBDA_PARAM: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    g = lambda q: q\n    return q\n";
pub(super) const READ_COMP_TARGET: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return [q for q in ()]\n";
pub(super) const READ_COMP_TARGET_OTHER: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    [1 for q in ()]\n    return q\n";
pub(super) const READ_WALRUS_IN_COMP: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    [(q := 1) for _ in ()]\n    return q\n";
pub(super) const READ_MATCH_CAPTURE: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    match x:\n        case q:\n            pass\n    return q\n";
pub(super) const READ_MATCH_SUBJECT: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    match q:\n        case \"a\":\n            pass\n    return 1\n";
pub(super) const READ_MATCH_AS: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    match x:\n        case 1 as q:\n            pass\n    return q\n";
pub(super) const READ_MATCH_VALUE_PATTERN: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    match x:\n        case q.y:\n            pass\n    return q\n";
pub(super) const READ_MATCH_GUARD: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    match x:\n        case 1 if q:\n            pass\n    return 1\n";
pub(super) const READ_MATCH_CLASS_KEYWORD: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    match x:\n        case Foo(q=1):\n            pass\n    return q\n";
pub(super) const READ_TYPE_ALIAS: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    type X = q\n    return 1\n";
pub(super) const READ_TYPE_ALIAS_NAMED_Q: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    type q = int\n    return 1\n";
pub(super) const READ_TUPLE_TARGET_ATTR: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    (q.a, r) = (1, 2)\n    return 1\n";
pub(super) const READ_DECORATOR_WALRUS: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return 1\n";
pub(super) const READ_TWO_READS_ONE_LINE: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return use(q), use(q)\n";
pub(super) const READ_READ_IN_LOOP: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    for x in ():\n        use(q)\n    return 1\n";
pub(super) const READ_MULTI_LINE_CALL: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return use(\n        q,\n        1,\n    )\n";
pub(super) const READ_EXEC_LIKE: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return exec(q)\n";
pub(super) const READ_EVAL_LIKE: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return eval(q)\n";
pub(super) const READ_STR_CONVERSION: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return str(q)\n";
pub(super) const READ_AWAIT_IN_ASYNC: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\nasync def f(q: str):\n    return await q\n";
pub(super) const READ_RETURN_TUPLE: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q, q\n";
pub(super) const READ_SEMICOLON: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    x = 1; y = q; return y\n";
pub(super) const READ_DOCSTRING_ONLY: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    \"\"\"q\"\"\"\n    return 1\n";
pub(super) const READ_STRING_MENTIONS: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return \"q\" + 'q'\n";
pub(super) const READ_COMMENT_MENTIONS: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return 1  # q\n";
pub(super) const READ_CONTINUATION: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return \\\n        q\n";
pub(super) const READ_SIGNATURE_DEFAULT_NAMES_Q: &str = "from fastapi import APIRouter\nr = APIRouter()\nq = \"outer\"\n@r.get(\"/p\")\ndef f(q: str = q):\n    pass\n";
pub(super) const READ_DECORATOR_MENTIONS_Q: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\", description=q)\ndef f(q: str):\n    return q\n";
pub(super) const READ_DECORATOR_LAMBDA_PARAM: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\", dependencies=[(lambda q: q)])\ndef f(q: str):\n    return q\n";
pub(super) const READ_RETURN_ANNOTATION_MENTIONS: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str) -> q:\n    return q\n";
pub(super) const READ_DEFAULT_MENTIONS_OTHER: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str, r: str = q):\n    use(r)\n    return q\n";
pub(super) const READ_TWO_PARAMS_ONE_LINE: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str, r: int):\n    return use(q), use(r)\n";
pub(super) const READ_SAME_NAME_ATTRIBUTE_CHAIN: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q.q\n";
pub(super) const READ_PARAM_REBOUND_OTHER_NOT: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str, r: str):\n    r = 1\n    return q, r\n";
pub(super) const READ_PARAM_BOUND_IN_NESTED_OTHER_NAME: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    def g(r):\n        return r\n    return q\n";
pub(super) const READ_MANY_READS: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    a = q\n    b = q\n    c = use(q)\n    return q\n";
pub(super) const CHAIN_STRIP: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q.strip()\n";
pub(super) const CHAIN_STRIP_ARG: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q.strip('x')\n";
pub(super) const CHAIN_STRIP_TWO_ARGS: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q.strip('x', 'y')\n";
pub(super) const CHAIN_STRIP_KEYWORD: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q.strip(chars='x')\n";
pub(super) const CHAIN_STRIP_STARRED: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q.strip(*a)\n";
pub(super) const CHAIN_STRIP_DICT_SPLAT: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q.strip(**a)\n";
pub(super) const CHAIN_LSTRIP_RSTRIP: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q.lstrip(), q.rstrip()\n";
pub(super) const CHAIN_LOWER: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q.lower()\n";
pub(super) const CHAIN_LOWER_ARG: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q.lower(1)\n";
pub(super) const CHAIN_SPLIT: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q.split()\n";
pub(super) const CHAIN_SPLIT_ONE: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q.split(',')\n";
pub(super) const CHAIN_SPLIT_TWO: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q.split(',', 1)\n";
pub(super) const CHAIN_SPLIT_THREE: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q.split(',', 1, 2)\n";
pub(super) const CHAIN_SPLIT_KEYWORD: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q.split(sep=',')\n";
pub(super) const CHAIN_SPLIT_INDEX: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q.split()[0]\n";
pub(super) const CHAIN_SPLIT_INDEX_STRIP: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q.split()[0].strip()\n";
pub(super) const CHAIN_SPLIT_SLICE: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q.split()[1:]\n";
pub(super) const CHAIN_SPLIT_ATTRIBUTE: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q.split().x\n";
pub(super) const CHAIN_SPLIT_CALL: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q.split()()\n";
pub(super) const CHAIN_STARTSWITH: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q.startswith('a')\n";
pub(super) const CHAIN_STARTSWITH_NONE: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q.startswith()\n";
pub(super) const CHAIN_ENDSWITH: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q.endswith('a')\n";
pub(super) const CHAIN_ISDIGIT: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q.isdigit()\n";
pub(super) const CHAIN_ISDIGIT_ARG: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q.isdigit(1)\n";
pub(super) const CHAIN_REPLACE: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q.replace('a', 'b')\n";
pub(super) const CHAIN_REPLACE_ONE: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q.replace('a')\n";
pub(super) const CHAIN_REPLACE_THREE: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q.replace('a', 'b', 1)\n";
pub(super) const CHAIN_CHAIN_LOWER_STRIP: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q.strip().lower().replace('a', 'b')\n";
pub(super) const CHAIN_BOOL_THEN_ATTRIBUTE: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q.isdigit().real\n";
pub(super) const CHAIN_BARE_METHOD: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q.strip\n";
pub(super) const CHAIN_BARE_METHOD_CALL_SITE: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return use(q.strip)\n";
pub(super) const CHAIN_UNKNOWN_ATTRIBUTE: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q.foo\n";
pub(super) const CHAIN_UNKNOWN_METHOD: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q.encode()\n";
pub(super) const CHAIN_UNKNOWN_ATTRIBUTE_AFTER_STRIP: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q.strip().foo\n";
pub(super) const CHAIN_INDEX: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q[0]\n";
pub(super) const CHAIN_INDEX_NEGATIVE: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q[-1]\n";
pub(super) const CHAIN_INDEX_THEN_ATTRIBUTE: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q[0].strip()\n";
pub(super) const CHAIN_INDEX_TUPLE: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q[0, 1]\n";
pub(super) const CHAIN_SLICE: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q[1:2]\n";
pub(super) const CHAIN_SLICE_OPEN: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q[:]\n";
pub(super) const CHAIN_SLICE_STEP: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q[::2]\n";
pub(super) const CHAIN_SLICE_EMPTY_STEP: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q[1:2:]\n";
pub(super) const CHAIN_SLICE_DOUBLE_COLON: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q[::]\n";
pub(super) const CHAIN_SLICE_TUPLE: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q[1:2, 3]\n";
pub(super) const CHAIN_SLICE_THEN_STRIP: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q[1:].strip()\n";
pub(super) const CHAIN_SLICE_OF_SPLIT: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q.split()[0][1:]\n";
pub(super) const CHAIN_INDEX_OF_INDEX: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q[0][0]\n";
pub(super) const CHAIN_CALLED: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q()\n";
pub(super) const CHAIN_CALLED_ARGS: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q(1)\n";
pub(super) const CHAIN_AWAITED: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\nasync def f(q: str):\n    return await q\n";
pub(super) const CHAIN_PAREN_ROOT: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return (q).strip()\n";
pub(super) const CHAIN_PAREN_CHAIN: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return (q.strip())\n";
pub(super) const CHAIN_PAREN_CHAIN_ATTR: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return (q.strip()).lower()\n";
pub(super) const CHAIN_DOUBLE_PAREN_ROOT: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return ((q)).strip()\n";
pub(super) const CHAIN_PAREN_ROOT_END: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return (q)\n";
pub(super) const CHAIN_MULTILINE_CHAIN: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return (q\n        .strip()\n        .lower())\n";
pub(super) const CHAIN_MULTILINE_ARGS: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q.replace(\n        'a',\n        'b',\n    )\n";
pub(super) const CHAIN_STORE_ATTRIBUTE: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    q.x = 1\n    return 1\n";
pub(super) const CHAIN_STORE_SUBSCRIPT: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    q[0] = 1\n    return 1\n";
pub(super) const CHAIN_STORE_AUG: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    q[0] += 1\n    return 1\n";
pub(super) const CHAIN_STORE_AUG_ATTRIBUTE: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    q.x += 1\n    return 1\n";
pub(super) const CHAIN_DELETE_SUBSCRIPT: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    del q[0]\n    return 1\n";
pub(super) const CHAIN_DELETE_ATTRIBUTE_CHAIN: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    del q.strip().x\n    return 1\n";
pub(super) const CHAIN_FOR_TARGET_ATTRIBUTE: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    for q.x in ():\n        pass\n    return 1\n";
pub(super) const CHAIN_WITH_TARGET_SUBSCRIPT: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    with a as q[0]:\n        pass\n    return 1\n";
pub(super) const CHAIN_TUPLE_TARGET_SUBSCRIPT: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    q[0], r = 1, 2\n    return 1\n";
pub(super) const CHAIN_STORE_AFTER_STRIP: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    q.strip().x = 1\n    return 1\n";
pub(super) const CHAIN_BINARY: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q + 'x'\n";
pub(super) const CHAIN_UNARY: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return -q\n";
pub(super) const CHAIN_COMPARISON: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q == 'x'\n";
pub(super) const CHAIN_IN_OPERATOR: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return 'a' in q\n";
pub(super) const CHAIN_WALRUS_VALUE: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return (v := q)\n";
pub(super) const CHAIN_STARRED_CALL: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return use(*q.split())\n";
pub(super) const CHAIN_FSTRING_CHAIN: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return f\"{q.strip()}\"\n";
pub(super) const CHAIN_FSTRING_METHOD_BARE: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return f\"{q.strip}\"\n";
pub(super) const CHAIN_METHOD_IN_CONDITION: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    if q.isdigit():\n        return 1\n    return 2\n";
pub(super) const CHAIN_DICT_VALUE: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return {'a': q.strip()}\n";
pub(super) const CHAIN_ANNOTATED_TARGET_CHAIN: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    x: str = q.strip()\n    return x\n";
pub(super) const CHAIN_TWO_CHAINS_ONE_LINE: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q.strip(), q.lower()\n";
pub(super) const CHAIN_SUBSCRIPT_IN_CALL: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return use(q[0])\n";
pub(super) const CHAIN_SUBSCRIPT_THEN_CALL: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q[0]()\n";
pub(super) const CHAIN_METHOD_ON_INDEX: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str):\n    return q[0].isdigit()\n";
pub(super) const CHAIN_INT_STRIP: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: int):\n    return q.strip()\n";
pub(super) const CHAIN_INT_PLAIN: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: int):\n    return q\n";
pub(super) const CHAIN_INT_INDEX: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: int):\n    return q[0]\n";
pub(super) const CHAIN_INT_ATTRIBUTE: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: int):\n    return q.real\n";
pub(super) const CHAIN_INT_CALL_ATTR: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: int):\n    return q.bit_length()\n";
pub(super) const CHAIN_FLOAT_SPLIT: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: float):\n    return q.split()\n";
pub(super) const CHAIN_BOOL_PLAIN: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: bool):\n    return q\n";
pub(super) const CHAIN_BYTES_INDEX: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: bytes):\n    return q[0]\n";
pub(super) const CHAIN_BYTES_INDEX_STRIP: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: bytes):\n    return q[0].strip()\n";
pub(super) const CHAIN_BYTES_STRIP: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: bytes):\n    return q.strip()\n";
pub(super) const CHAIN_BYTES_SLICE: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: bytes):\n    return q[1:]\n";
pub(super) const CHAIN_BYTES_PLAIN: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: bytes):\n    return q\n";
pub(super) const CHAIN_UNION_STR_NONE_STRIP: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str | None):\n    return q.strip()\n";
pub(super) const CHAIN_UNION_STR_INT_STRIP: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str | int):\n    return q.strip()\n";
pub(super) const CHAIN_UNION_STR_INT_INDEX: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str | int):\n    return q[0]\n";
pub(super) const CHAIN_UNION_STR_BYTES_INDEX: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str | bytes):\n    return q[0]\n";
pub(super) const CHAIN_UNION_STR_NONE_INDEX: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str | None):\n    return q[0]\n";
pub(super) const CHAIN_UNION_STR_NONE_SLICE: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: str | None):\n    return q[1:]\n";
pub(super) const CHAIN_UNION_INT_NONE_PLAIN: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: int | None):\n    return q\n";
pub(super) const CHAIN_UNION_BYTES_NONE_INDEX: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/p\")\ndef f(q: bytes | None):\n    return q[0]\n";

/// The fixtures of this file.
#[rustfmt::skip]
pub(super) const FIXTURES: &[super::read_fixtures::Fixture] = &[
    ("read_bare_return", &[("x.py", READ_BARE_RETURN.as_bytes())]),
    ("read_assign", &[("x.py", READ_ASSIGN.as_bytes())]),
    ("read_call_argument", &[("x.py", READ_CALL_ARGUMENT.as_bytes())]),
    ("read_keyword_argument", &[("x.py", READ_KEYWORD_ARGUMENT.as_bytes())]),
    ("read_keyword_name_only", &[("x.py", READ_KEYWORD_NAME_ONLY.as_bytes())]),
    ("read_attribute_name_only", &[("x.py", READ_ATTRIBUTE_NAME_ONLY.as_bytes())]),
    ("read_subscript_index", &[("x.py", READ_SUBSCRIPT_INDEX.as_bytes())]),
    ("read_subscript_base", &[("x.py", READ_SUBSCRIPT_BASE.as_bytes())]),
    ("read_dict_literal", &[("x.py", READ_DICT_LITERAL.as_bytes())]),
    ("read_list_literal", &[("x.py", READ_LIST_LITERAL.as_bytes())]),
    ("read_starred", &[("x.py", READ_STARRED.as_bytes())]),
    ("read_dict_splat", &[("x.py", READ_DICT_SPLAT.as_bytes())]),
    ("read_fstring", &[("x.py", READ_FSTRING.as_bytes())]),
    ("read_fstring_nested", &[("x.py", READ_FSTRING_NESTED.as_bytes())]),
    ("read_fstring_debug", &[("x.py", READ_FSTRING_DEBUG.as_bytes())]),
    ("read_compare_bool", &[("x.py", READ_COMPARE_BOOL.as_bytes())]),
    ("read_conditional", &[("x.py", READ_CONDITIONAL.as_bytes())]),
    ("read_if_condition", &[("x.py", READ_IF_CONDITION.as_bytes())]),
    ("read_elif_condition", &[("x.py", READ_ELIF_CONDITION.as_bytes())]),
    ("read_while_condition", &[("x.py", READ_WHILE_CONDITION.as_bytes())]),
    ("read_for_iter", &[("x.py", READ_FOR_ITER.as_bytes())]),
    ("read_with_item", &[("x.py", READ_WITH_ITEM.as_bytes())]),
    ("read_with_item_alias", &[("x.py", READ_WITH_ITEM_ALIAS.as_bytes())]),
    ("read_assert", &[("x.py", READ_ASSERT.as_bytes())]),
    ("read_raise", &[("x.py", READ_RAISE.as_bytes())]),
    ("read_delete_other", &[("x.py", READ_DELETE_OTHER.as_bytes())]),
    ("read_yield_value", &[("x.py", READ_YIELD_VALUE.as_bytes())]),
    ("read_lambda_body", &[("x.py", READ_LAMBDA_BODY.as_bytes())]),
    ("read_lambda_default", &[("x.py", READ_LAMBDA_DEFAULT.as_bytes())]),
    ("read_list_comp", &[("x.py", READ_LIST_COMP.as_bytes())]),
    ("read_list_comp_first_iter", &[("x.py", READ_LIST_COMP_FIRST_ITER.as_bytes())]),
    ("read_list_comp_condition", &[("x.py", READ_LIST_COMP_CONDITION.as_bytes())]),
    ("read_dict_comp", &[("x.py", READ_DICT_COMP.as_bytes())]),
    ("read_generator_arg", &[("x.py", READ_GENERATOR_ARG.as_bytes())]),
    ("read_nested_def", &[("x.py", READ_NESTED_DEF.as_bytes())]),
    ("read_nested_def_default", &[("x.py", READ_NESTED_DEF_DEFAULT.as_bytes())]),
    ("read_nested_def_decorator", &[("x.py", READ_NESTED_DEF_DECORATOR.as_bytes())]),
    ("read_nested_class_base", &[("x.py", READ_NESTED_CLASS_BASE.as_bytes())]),
    ("read_nested_class_body", &[("x.py", READ_NESTED_CLASS_BODY.as_bytes())]),
    ("read_nested_async_def", &[("x.py", READ_NESTED_ASYNC_DEF.as_bytes())]),
    ("read_annotation_bare", &[("x.py", READ_ANNOTATION_BARE.as_bytes())]),
    ("read_annotation_with_value", &[("x.py", READ_ANNOTATION_WITH_VALUE.as_bytes())]),
    ("read_annotation_value_reads", &[("x.py", READ_ANNOTATION_VALUE_READS.as_bytes())]),
    ("read_annotation_target_subscript", &[("x.py", READ_ANNOTATION_TARGET_SUBSCRIPT.as_bytes())]),
    ("read_annotation_target_no_value", &[("x.py", READ_ANNOTATION_TARGET_NO_VALUE.as_bytes())]),
    ("read_annotation_generic", &[("x.py", READ_ANNOTATION_GENERIC.as_bytes())]),
    ("read_after_return", &[("x.py", READ_AFTER_RETURN.as_bytes())]),
    ("read_after_raise", &[("x.py", READ_AFTER_RAISE.as_bytes())]),
    ("read_after_return_same_line", &[("x.py", READ_AFTER_RETURN_SAME_LINE.as_bytes())]),
    ("read_before_return_same_line", &[("x.py", READ_BEFORE_RETURN_SAME_LINE.as_bytes())]),
    ("read_return_value_itself", &[("x.py", READ_RETURN_VALUE_ITSELF.as_bytes())]),
    ("read_after_return_in_if", &[("x.py", READ_AFTER_RETURN_IN_IF.as_bytes())]),
    ("read_after_return_in_else", &[("x.py", READ_AFTER_RETURN_IN_ELSE.as_bytes())]),
    ("read_after_return_in_elif", &[("x.py", READ_AFTER_RETURN_IN_ELIF.as_bytes())]),
    ("read_after_break_in_for", &[("x.py", READ_AFTER_BREAK_IN_FOR.as_bytes())]),
    ("read_after_continue_in_while", &[("x.py", READ_AFTER_CONTINUE_IN_WHILE.as_bytes())]),
    ("read_for_else_after_break", &[("x.py", READ_FOR_ELSE_AFTER_BREAK.as_bytes())]),
    ("read_after_return_in_try", &[("x.py", READ_AFTER_RETURN_IN_TRY.as_bytes())]),
    ("read_after_return_in_with", &[("x.py", READ_AFTER_RETURN_IN_WITH.as_bytes())]),
    ("read_after_return_in_except", &[("x.py", READ_AFTER_RETURN_IN_EXCEPT.as_bytes())]),
    ("read_after_return_in_finally", &[("x.py", READ_AFTER_RETURN_IN_FINALLY.as_bytes())]),
    ("read_after_return_in_try_else", &[("x.py", READ_AFTER_RETURN_IN_TRY_ELSE.as_bytes())]),
    ("read_after_return_in_match", &[("x.py", READ_AFTER_RETURN_IN_MATCH.as_bytes())]),
    ("read_after_return_in_class", &[("x.py", READ_AFTER_RETURN_IN_CLASS.as_bytes())]),
    ("read_if_after_terminal_branch", &[("x.py", READ_IF_AFTER_TERMINAL_BRANCH.as_bytes())]),
    ("read_try_body_read", &[("x.py", READ_TRY_BODY_READ.as_bytes())]),
    ("read_reassigned", &[("x.py", READ_REASSIGNED.as_bytes())]),
    ("read_reassigned_after", &[("x.py", READ_REASSIGNED_AFTER.as_bytes())]),
    ("read_augmented", &[("x.py", READ_AUGMENTED.as_bytes())]),
    ("read_annotated_rebinding", &[("x.py", READ_ANNOTATED_REBINDING.as_bytes())]),
    ("read_annotated_declaration_only", &[("x.py", READ_ANNOTATED_DECLARATION_ONLY.as_bytes())]),
    ("read_tuple_target", &[("x.py", READ_TUPLE_TARGET.as_bytes())]),
    ("read_starred_target", &[("x.py", READ_STARRED_TARGET.as_bytes())]),
    ("read_for_target", &[("x.py", READ_FOR_TARGET.as_bytes())]),
    ("read_for_tuple_target", &[("x.py", READ_FOR_TUPLE_TARGET.as_bytes())]),
    ("read_with_target", &[("x.py", READ_WITH_TARGET.as_bytes())]),
    ("read_with_tuple_target", &[("x.py", READ_WITH_TUPLE_TARGET.as_bytes())]),
    ("read_except_target", &[("x.py", READ_EXCEPT_TARGET.as_bytes())]),
    ("read_walrus", &[("x.py", READ_WALRUS.as_bytes())]),
    ("read_import_alias", &[("x.py", READ_IMPORT_ALIAS.as_bytes())]),
    ("read_import_plain", &[("x.py", READ_IMPORT_PLAIN.as_bytes())]),
    ("read_import_from", &[("x.py", READ_IMPORT_FROM.as_bytes())]),
    ("read_import_from_alias", &[("x.py", READ_IMPORT_FROM_ALIAS.as_bytes())]),
    ("read_import_dotted", &[("x.py", READ_IMPORT_DOTTED.as_bytes())]),
    ("read_delete", &[("x.py", READ_DELETE.as_bytes())]),
    ("read_delete_tuple", &[("x.py", READ_DELETE_TUPLE.as_bytes())]),
    ("read_global_decl", &[("x.py", READ_GLOBAL_DECL.as_bytes())]),
    ("read_nonlocal_in_nested", &[("x.py", READ_NONLOCAL_IN_NESTED.as_bytes())]),
    ("read_global_in_nested", &[("x.py", READ_GLOBAL_IN_NESTED.as_bytes())]),
    ("read_nested_param", &[("x.py", READ_NESTED_PARAM.as_bytes())]),
    ("read_nested_param_default", &[("x.py", READ_NESTED_PARAM_DEFAULT.as_bytes())]),
    ("read_nested_kwonly", &[("x.py", READ_NESTED_KWONLY.as_bytes())]),
    ("read_nested_vararg", &[("x.py", READ_NESTED_VARARG.as_bytes())]),
    ("read_nested_kwarg", &[("x.py", READ_NESTED_KWARG.as_bytes())]),
    ("read_nested_def_name", &[("x.py", READ_NESTED_DEF_NAME.as_bytes())]),
    ("read_nested_class_name", &[("x.py", READ_NESTED_CLASS_NAME.as_bytes())]),
    ("read_lambda_param", &[("x.py", READ_LAMBDA_PARAM.as_bytes())]),
    ("read_comp_target", &[("x.py", READ_COMP_TARGET.as_bytes())]),
    ("read_comp_target_other", &[("x.py", READ_COMP_TARGET_OTHER.as_bytes())]),
    ("read_walrus_in_comp", &[("x.py", READ_WALRUS_IN_COMP.as_bytes())]),
    ("read_match_capture", &[("x.py", READ_MATCH_CAPTURE.as_bytes())]),
    ("read_match_subject", &[("x.py", READ_MATCH_SUBJECT.as_bytes())]),
    ("read_match_as", &[("x.py", READ_MATCH_AS.as_bytes())]),
    ("read_match_value_pattern", &[("x.py", READ_MATCH_VALUE_PATTERN.as_bytes())]),
    ("read_match_guard", &[("x.py", READ_MATCH_GUARD.as_bytes())]),
    ("read_match_class_keyword", &[("x.py", READ_MATCH_CLASS_KEYWORD.as_bytes())]),
    ("read_type_alias", &[("x.py", READ_TYPE_ALIAS.as_bytes())]),
    ("read_type_alias_named_q", &[("x.py", READ_TYPE_ALIAS_NAMED_Q.as_bytes())]),
    ("read_tuple_target_attr", &[("x.py", READ_TUPLE_TARGET_ATTR.as_bytes())]),
    ("read_decorator_walrus", &[("x.py", READ_DECORATOR_WALRUS.as_bytes())]),
    ("read_two_reads_one_line", &[("x.py", READ_TWO_READS_ONE_LINE.as_bytes())]),
    ("read_read_in_loop", &[("x.py", READ_READ_IN_LOOP.as_bytes())]),
    ("read_multi_line_call", &[("x.py", READ_MULTI_LINE_CALL.as_bytes())]),
    ("read_exec_like", &[("x.py", READ_EXEC_LIKE.as_bytes())]),
    ("read_eval_like", &[("x.py", READ_EVAL_LIKE.as_bytes())]),
    ("read_str_conversion", &[("x.py", READ_STR_CONVERSION.as_bytes())]),
    ("read_await_in_async", &[("x.py", READ_AWAIT_IN_ASYNC.as_bytes())]),
    ("read_return_tuple", &[("x.py", READ_RETURN_TUPLE.as_bytes())]),
    ("read_semicolon", &[("x.py", READ_SEMICOLON.as_bytes())]),
    ("read_docstring_only", &[("x.py", READ_DOCSTRING_ONLY.as_bytes())]),
    ("read_string_mentions", &[("x.py", READ_STRING_MENTIONS.as_bytes())]),
    ("read_comment_mentions", &[("x.py", READ_COMMENT_MENTIONS.as_bytes())]),
    ("read_continuation", &[("x.py", READ_CONTINUATION.as_bytes())]),
    ("read_signature_default_names_q", &[("x.py", READ_SIGNATURE_DEFAULT_NAMES_Q.as_bytes())]),
    ("read_decorator_mentions_q", &[("x.py", READ_DECORATOR_MENTIONS_Q.as_bytes())]),
    ("read_decorator_lambda_param", &[("x.py", READ_DECORATOR_LAMBDA_PARAM.as_bytes())]),
    ("read_return_annotation_mentions", &[("x.py", READ_RETURN_ANNOTATION_MENTIONS.as_bytes())]),
    ("read_default_mentions_other", &[("x.py", READ_DEFAULT_MENTIONS_OTHER.as_bytes())]),
    ("read_two_params_one_line", &[("x.py", READ_TWO_PARAMS_ONE_LINE.as_bytes())]),
    ("read_same_name_attribute_chain", &[("x.py", READ_SAME_NAME_ATTRIBUTE_CHAIN.as_bytes())]),
    ("read_param_rebound_other_not", &[("x.py", READ_PARAM_REBOUND_OTHER_NOT.as_bytes())]),
    ("read_param_bound_in_nested_other_name", &[("x.py", READ_PARAM_BOUND_IN_NESTED_OTHER_NAME.as_bytes())]),
    ("read_many_reads", &[("x.py", READ_MANY_READS.as_bytes())]),
    ("chain_strip", &[("x.py", CHAIN_STRIP.as_bytes())]),
    ("chain_strip_arg", &[("x.py", CHAIN_STRIP_ARG.as_bytes())]),
    ("chain_strip_two_args", &[("x.py", CHAIN_STRIP_TWO_ARGS.as_bytes())]),
    ("chain_strip_keyword", &[("x.py", CHAIN_STRIP_KEYWORD.as_bytes())]),
    ("chain_strip_starred", &[("x.py", CHAIN_STRIP_STARRED.as_bytes())]),
    ("chain_strip_dict_splat", &[("x.py", CHAIN_STRIP_DICT_SPLAT.as_bytes())]),
    ("chain_lstrip_rstrip", &[("x.py", CHAIN_LSTRIP_RSTRIP.as_bytes())]),
    ("chain_lower", &[("x.py", CHAIN_LOWER.as_bytes())]),
    ("chain_lower_arg", &[("x.py", CHAIN_LOWER_ARG.as_bytes())]),
    ("chain_split", &[("x.py", CHAIN_SPLIT.as_bytes())]),
    ("chain_split_one", &[("x.py", CHAIN_SPLIT_ONE.as_bytes())]),
    ("chain_split_two", &[("x.py", CHAIN_SPLIT_TWO.as_bytes())]),
    ("chain_split_three", &[("x.py", CHAIN_SPLIT_THREE.as_bytes())]),
    ("chain_split_keyword", &[("x.py", CHAIN_SPLIT_KEYWORD.as_bytes())]),
    ("chain_split_index", &[("x.py", CHAIN_SPLIT_INDEX.as_bytes())]),
    ("chain_split_index_strip", &[("x.py", CHAIN_SPLIT_INDEX_STRIP.as_bytes())]),
    ("chain_split_slice", &[("x.py", CHAIN_SPLIT_SLICE.as_bytes())]),
    ("chain_split_attribute", &[("x.py", CHAIN_SPLIT_ATTRIBUTE.as_bytes())]),
    ("chain_split_call", &[("x.py", CHAIN_SPLIT_CALL.as_bytes())]),
    ("chain_startswith", &[("x.py", CHAIN_STARTSWITH.as_bytes())]),
    ("chain_startswith_none", &[("x.py", CHAIN_STARTSWITH_NONE.as_bytes())]),
    ("chain_endswith", &[("x.py", CHAIN_ENDSWITH.as_bytes())]),
    ("chain_isdigit", &[("x.py", CHAIN_ISDIGIT.as_bytes())]),
    ("chain_isdigit_arg", &[("x.py", CHAIN_ISDIGIT_ARG.as_bytes())]),
    ("chain_replace", &[("x.py", CHAIN_REPLACE.as_bytes())]),
    ("chain_replace_one", &[("x.py", CHAIN_REPLACE_ONE.as_bytes())]),
    ("chain_replace_three", &[("x.py", CHAIN_REPLACE_THREE.as_bytes())]),
    ("chain_chain_lower_strip", &[("x.py", CHAIN_CHAIN_LOWER_STRIP.as_bytes())]),
    ("chain_bool_then_attribute", &[("x.py", CHAIN_BOOL_THEN_ATTRIBUTE.as_bytes())]),
    ("chain_bare_method", &[("x.py", CHAIN_BARE_METHOD.as_bytes())]),
    ("chain_bare_method_call_site", &[("x.py", CHAIN_BARE_METHOD_CALL_SITE.as_bytes())]),
    ("chain_unknown_attribute", &[("x.py", CHAIN_UNKNOWN_ATTRIBUTE.as_bytes())]),
    ("chain_unknown_method", &[("x.py", CHAIN_UNKNOWN_METHOD.as_bytes())]),
    ("chain_unknown_attribute_after_strip", &[("x.py", CHAIN_UNKNOWN_ATTRIBUTE_AFTER_STRIP.as_bytes())]),
    ("chain_index", &[("x.py", CHAIN_INDEX.as_bytes())]),
    ("chain_index_negative", &[("x.py", CHAIN_INDEX_NEGATIVE.as_bytes())]),
    ("chain_index_then_attribute", &[("x.py", CHAIN_INDEX_THEN_ATTRIBUTE.as_bytes())]),
    ("chain_index_tuple", &[("x.py", CHAIN_INDEX_TUPLE.as_bytes())]),
    ("chain_slice", &[("x.py", CHAIN_SLICE.as_bytes())]),
    ("chain_slice_open", &[("x.py", CHAIN_SLICE_OPEN.as_bytes())]),
    ("chain_slice_step", &[("x.py", CHAIN_SLICE_STEP.as_bytes())]),
    ("chain_slice_empty_step", &[("x.py", CHAIN_SLICE_EMPTY_STEP.as_bytes())]),
    ("chain_slice_double_colon", &[("x.py", CHAIN_SLICE_DOUBLE_COLON.as_bytes())]),
    ("chain_slice_tuple", &[("x.py", CHAIN_SLICE_TUPLE.as_bytes())]),
    ("chain_slice_then_strip", &[("x.py", CHAIN_SLICE_THEN_STRIP.as_bytes())]),
    ("chain_slice_of_split", &[("x.py", CHAIN_SLICE_OF_SPLIT.as_bytes())]),
    ("chain_index_of_index", &[("x.py", CHAIN_INDEX_OF_INDEX.as_bytes())]),
    ("chain_called", &[("x.py", CHAIN_CALLED.as_bytes())]),
    ("chain_called_args", &[("x.py", CHAIN_CALLED_ARGS.as_bytes())]),
    ("chain_awaited", &[("x.py", CHAIN_AWAITED.as_bytes())]),
    ("chain_paren_root", &[("x.py", CHAIN_PAREN_ROOT.as_bytes())]),
    ("chain_paren_chain", &[("x.py", CHAIN_PAREN_CHAIN.as_bytes())]),
    ("chain_paren_chain_attr", &[("x.py", CHAIN_PAREN_CHAIN_ATTR.as_bytes())]),
    ("chain_double_paren_root", &[("x.py", CHAIN_DOUBLE_PAREN_ROOT.as_bytes())]),
    ("chain_paren_root_end", &[("x.py", CHAIN_PAREN_ROOT_END.as_bytes())]),
    ("chain_multiline_chain", &[("x.py", CHAIN_MULTILINE_CHAIN.as_bytes())]),
    ("chain_multiline_args", &[("x.py", CHAIN_MULTILINE_ARGS.as_bytes())]),
    ("chain_store_attribute", &[("x.py", CHAIN_STORE_ATTRIBUTE.as_bytes())]),
    ("chain_store_subscript", &[("x.py", CHAIN_STORE_SUBSCRIPT.as_bytes())]),
    ("chain_store_aug", &[("x.py", CHAIN_STORE_AUG.as_bytes())]),
    ("chain_store_aug_attribute", &[("x.py", CHAIN_STORE_AUG_ATTRIBUTE.as_bytes())]),
    ("chain_delete_subscript", &[("x.py", CHAIN_DELETE_SUBSCRIPT.as_bytes())]),
    ("chain_delete_attribute_chain", &[("x.py", CHAIN_DELETE_ATTRIBUTE_CHAIN.as_bytes())]),
    ("chain_for_target_attribute", &[("x.py", CHAIN_FOR_TARGET_ATTRIBUTE.as_bytes())]),
    ("chain_with_target_subscript", &[("x.py", CHAIN_WITH_TARGET_SUBSCRIPT.as_bytes())]),
    ("chain_tuple_target_subscript", &[("x.py", CHAIN_TUPLE_TARGET_SUBSCRIPT.as_bytes())]),
    ("chain_store_after_strip", &[("x.py", CHAIN_STORE_AFTER_STRIP.as_bytes())]),
    ("chain_binary", &[("x.py", CHAIN_BINARY.as_bytes())]),
    ("chain_unary", &[("x.py", CHAIN_UNARY.as_bytes())]),
    ("chain_comparison", &[("x.py", CHAIN_COMPARISON.as_bytes())]),
    ("chain_in_operator", &[("x.py", CHAIN_IN_OPERATOR.as_bytes())]),
    ("chain_walrus_value", &[("x.py", CHAIN_WALRUS_VALUE.as_bytes())]),
    ("chain_starred_call", &[("x.py", CHAIN_STARRED_CALL.as_bytes())]),
    ("chain_fstring_chain", &[("x.py", CHAIN_FSTRING_CHAIN.as_bytes())]),
    ("chain_fstring_method_bare", &[("x.py", CHAIN_FSTRING_METHOD_BARE.as_bytes())]),
    ("chain_method_in_condition", &[("x.py", CHAIN_METHOD_IN_CONDITION.as_bytes())]),
    ("chain_dict_value", &[("x.py", CHAIN_DICT_VALUE.as_bytes())]),
    ("chain_annotated_target_chain", &[("x.py", CHAIN_ANNOTATED_TARGET_CHAIN.as_bytes())]),
    ("chain_two_chains_one_line", &[("x.py", CHAIN_TWO_CHAINS_ONE_LINE.as_bytes())]),
    ("chain_subscript_in_call", &[("x.py", CHAIN_SUBSCRIPT_IN_CALL.as_bytes())]),
    ("chain_subscript_then_call", &[("x.py", CHAIN_SUBSCRIPT_THEN_CALL.as_bytes())]),
    ("chain_method_on_index", &[("x.py", CHAIN_METHOD_ON_INDEX.as_bytes())]),
    ("chain_int_strip", &[("x.py", CHAIN_INT_STRIP.as_bytes())]),
    ("chain_int_plain", &[("x.py", CHAIN_INT_PLAIN.as_bytes())]),
    ("chain_int_index", &[("x.py", CHAIN_INT_INDEX.as_bytes())]),
    ("chain_int_attribute", &[("x.py", CHAIN_INT_ATTRIBUTE.as_bytes())]),
    ("chain_int_call_attr", &[("x.py", CHAIN_INT_CALL_ATTR.as_bytes())]),
    ("chain_float_split", &[("x.py", CHAIN_FLOAT_SPLIT.as_bytes())]),
    ("chain_bool_plain", &[("x.py", CHAIN_BOOL_PLAIN.as_bytes())]),
    ("chain_bytes_index", &[("x.py", CHAIN_BYTES_INDEX.as_bytes())]),
    ("chain_bytes_index_strip", &[("x.py", CHAIN_BYTES_INDEX_STRIP.as_bytes())]),
    ("chain_bytes_strip", &[("x.py", CHAIN_BYTES_STRIP.as_bytes())]),
    ("chain_bytes_slice", &[("x.py", CHAIN_BYTES_SLICE.as_bytes())]),
    ("chain_bytes_plain", &[("x.py", CHAIN_BYTES_PLAIN.as_bytes())]),
    ("chain_union_str_none_strip", &[("x.py", CHAIN_UNION_STR_NONE_STRIP.as_bytes())]),
    ("chain_union_str_int_strip", &[("x.py", CHAIN_UNION_STR_INT_STRIP.as_bytes())]),
    ("chain_union_str_int_index", &[("x.py", CHAIN_UNION_STR_INT_INDEX.as_bytes())]),
    ("chain_union_str_bytes_index", &[("x.py", CHAIN_UNION_STR_BYTES_INDEX.as_bytes())]),
    ("chain_union_str_none_index", &[("x.py", CHAIN_UNION_STR_NONE_INDEX.as_bytes())]),
    ("chain_union_str_none_slice", &[("x.py", CHAIN_UNION_STR_NONE_SLICE.as_bytes())]),
    ("chain_union_int_none_plain", &[("x.py", CHAIN_UNION_INT_NONE_PLAIN.as_bytes())]),
    ("chain_union_bytes_none_index", &[("x.py", CHAIN_UNION_BYTES_NONE_INDEX.as_bytes())]),
];
