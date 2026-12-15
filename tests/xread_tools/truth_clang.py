"""clang half of the truth labeller (truth.py): runs `clang -Xclang -ast-dump=json` on a C or C++ fixture and classifies every
variable occurrence by climbing from the DeclRefExpr to the node that uses the lvalue (see truth.py for the labels)."""
from functools import lru_cache
import json
import re
import subprocess

from truth_lex import lex_kind, lex_ranges, tokens

ASSIGN_OPS = {'=', '+=', '-=', '*=', '/=', '%=', '&=', '|=', '^=', '<<=', '>>='}

# ---------------------------------------------------------------- clang JSON, filtered to the fixture's own top-level declarations

@lru_cache(maxsize=1)
def compiler_version():
    return subprocess.check_output(['clang', '--version'], text=True)


def clang_ast(path, defines=(), dialect=None):
    # Constraints and requires-expressions are C++20 syntax. In C++17 clang
    # recovers by dropping entire constrained function bodies, including stores.
    with open(path, 'rb') as source:
        src = source.read()
    masked = bytearray(src)
    for s, e, _ in lex_ranges(src):
        masked[s:e] = b' ' * (e-s)
    modern = re.search(rb'\b(concept|requires|co_await|co_yield|co_return)\b|\[\s*\.\.\.', masked)
    assume = re.search(rb'\[\[\s*assume\s*\(', masked)
    lang_args = ['-std=c++23' if assume else '-std=c++20' if modern else '-std=c++17'] if path.endswith('.cpp') else ['-x', 'c']
    if dialect:
        lang_args = ['-x', 'c++' if path.endswith('.cpp') else 'c', '-std='+dialect]
    lang_args += [f'-D{d}=1' for d in defines]
    argv = ['clang', *lang_args, '-Wno-everything', '-fsyntax-only', '-Xclang', '-ast-dump=json', path]
    proc = subprocess.Popen(argv,
                            stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, bufsize=1 << 20)
    class Chunks(list):
        clean = False

    chunks = Chunks()
    cur_file = None          # sticky: clang prints "file" only when it changes
    buf = None
    decided = False
    keep = False
    first_file = last_file = None
    lines_seen = 0
    in_inner = False
    file_re = re.compile(r'^\s*"file": "(.*)"')

    def decide():
        eff = first_file if first_file is not None else cur_file
        return eff == path

    for line in proc.stdout:
        if not in_inner:
            in_inner = line.startswith('  "inner": [')
            continue
        if buf is None:
            if line.rstrip('\n') == '    {':
                buf, decided, keep, first_file, last_file, lines_seen = [line], False, False, None, None, 1
            continue
        lines_seen += 1
        if '"file":' in line:
            m = file_re.match(line)
            if m:
                first_file = first_file if first_file is not None else m.group(1)
                last_file = m.group(1)
        if not decided and lines_seen > 14:
            keep, decided = decide(), True
            if not keep:
                buf = []
        if not decided or keep:
            buf.append(line)
        if line.rstrip('\n') in ('    },', '    }'):
            if not decided:
                keep, decided = decide(), True
            if last_file is not None:
                cur_file = last_file
            if keep:
                chunks.append(json.loads(''.join(buf).rstrip().rstrip(',')))
            buf = None
    proc.stdout.close()
    proc.wait()
    if proc.returncode < 0 or buf is not None:
        from truth_requires import dump_without_requirements
        reduced = dump_without_requirements(src, path, defines, dialect)
        if reduced:
            class ReducedChunks(list):
                reduced_requires = True
            return ReducedChunks(reduced)
    chunks.clean = proc.returncode == 0
    if b'sizeof' in src and chunks.clean:
        from pathlib import Path
        from truth_cindex import sizeof_types
        try:
            sizeof_types(chunks, path, path, argv, Path.cwd(), compiler_version())
        except (OSError, ValueError):
            pass  # Missing structural evidence keeps an unresolved size.
    return chunks


def loc_off(loc, end=False):
    """Byte offset of a clang JSON location (spelling location when the token comes from a macro)."""
    if 'spellingLoc' in loc:
        loc = loc['spellingLoc']
    if 'includedFrom' in loc:
        return None
    off = loc.get('offset')
    if off is None:
        return None
    return off + (loc.get('tokLen', 0) if end else 0)

# ---------------------------------------------------------------- C/C++ classification

PASS_CASTS = {'NoOp', 'DerivedToBase', 'UncheckedDerivedToBase', 'BaseToDerived', 'LValueBitCast'}
UNEVAL_KINDS = {'UnaryExprOrTypeTraitExpr': 'sizeof', 'CXXNoexceptExpr': 'noexcept', 'CXXTypeidExpr': 'typeid'}
CALLS = {'CallExpr', 'CXXMemberCallExpr', 'CXXOperatorCallExpr', 'CXXConstructExpr', 'CXXTemporaryObjectExpr', 'CXXNewExpr',
         'CUDAKernelCallExpr', 'CXXUnresolvedConstructExpr'}


def qt(node):
    return (node.get('type') or {}).get('qualType', '')


def runtime_size(n):
    # Even a partial fixture AST gives an exact canonical builtin scalar spelling.
    operand = (n.get('inner') or [{}])[0]
    spelling = (operand.get('type') or {}).get('desugaredQualType', qt(operand))
    if spelling and all(w in {'int','char','long','short','unsigned','signed','float','double',
                              'bool','_Bool','const','volatile'} for w in spelling.split()):
        return False
    return n.get('runtime_size')


def ast_children(node):
    """Semantic initializer elements may live outside clang's inner array."""
    return node.get('inner', []) + node.get('array_filler', [])


def method_body_boundary(stack, i):
    """An explicit class method body starts its own evaluation scope.

    Lambda call operators keep the labeller's existing inherited context.
    Parameters/default arguments are outside the body boundary.
    """
    return (stack[i].get('kind') in ('CXXMethodDecl', 'CXXConstructorDecl', 'CXXDestructorDecl')
            and i + 1 < len(stack)
            and stack[i+1].get('kind') in ('CompoundStmt', 'CXXTryStmt', 'CoroutineBodyStmt')
            and not any((n.get('definitionData') or {}).get('isLambda')
                        for n in stack[max(0, i-1):i]))


def split_params(sig):
    """Parameter type strings of a function type string such as `int (*)(int &, const int &)` or `void (int &) const`."""
    depth = 0
    groups = []
    start = None
    for i, ch in enumerate(sig):
        if ch == '(':
            if depth == 0:
                start = i
            depth += 1
        elif ch == ')':
            depth -= 1
            if depth == 0 and start is not None:
                groups.append(sig[start + 1:i])
    if not groups:
        return None
    inner = groups[-1]
    parts, depth, cur = [], 0, ''
    for ch in inner:
        if ch in '(<[':
            depth += 1
        elif ch in ')>]':
            depth -= 1
        if ch == ',' and depth == 0:
            parts.append(cur.strip())
            cur = ''
        else:
            cur += ch
    if cur.strip():
        parts.append(cur.strip())
    return parts


def param_kind(ptype):
    """What an lvalue bound to this parameter type can suffer: READ (by value or const reference) or ESCAPE."""
    t = ptype.strip()
    if t.endswith('&&'):
        return 'ESCAPE', 'rvalue-ref-param'
    if t.endswith('&'):
        return ('READ', 'const-ref-param') if re.match(r'^(const\b|.*\bconst\s+[A-Za-z_:<>, ]*&$)', t) and 'const' in t.split('&')[0].split('*')[0] else ('ESCAPE', 'ref-param')
    return 'READ', 'value-param'


def is_const_method(sig):
    return bool(re.search(r'\)\s*(volatile\s*)?const\b', sig))


class CClassifier:
    def __init__(self, src, path, recovering=False, dialect=None):
        self.dialect = dialect
        self.src = src
        self.path = path
        self.recovering = recovering
        self.occs = []          # raw occurrences (before dedupe)
        self.var_names = set()
        self.lambda_modes = []  # stack of {decl id: 'copy'|'ref'}
        self.identifiers = tokens(src, lex_ranges(src))
        self.identifier_ranges = {s: (e, name) for s, e, name in self.identifiers}

    # -- geometry
    def name_range(self, node, name):
        rng = node.get('range') or {}
        b = loc_off(rng.get('begin', {}))
        e = loc_off(rng.get('end', {}), end=True)
        if b is None or e is None:
            return None
        token = next(((s, t) for s, t, text in reversed(self.identifiers)
                      if b <= s and t <= e and text == name), None)
        if token is not None:
            return token
        # Destructor and explicit operator names are not identifier tokens.
        # Preserve their NONVAR ranges while variable names use full tokens.
        if name.startswith(('~', 'operator')):
            i = self.src.rfind(name.encode(), b, e)
            if i >= 0:
                return i, i+len(name.encode())
        return None

    def ident_at(self, i, name):
        return self.identifier_ranges.get(i, (None, None))[1] == name

    def decl_range(self, node):
        name = node.get('name')
        loc = node.get('loc') or {}
        b = loc_off(loc)
        if not name or b is None or not self.ident_at(b, name):
            return None
        return b, self.identifier_ranges[b][0]

    # -- walk
    def run(self, chunks, defines=(), constant_values=None):
        from truth_const import constant_conditions
        self.constant_values = constant_conditions(self.src, self.path, chunks, defines, dialect=self.dialect) if constant_values is None else constant_values
        self.polymorphic = set()
        self.declaration_locations = {}
        self.declaration_types = {}
        def records(n, scope=()):
            if n.get('kind') == 'VarDecl' and not n.get('isImplicit'):
                self.declaration_locations[n.get('id')] = loc_off(n.get('loc', {}))
            if n.get('kind') == 'CXXMethodDecl':
                self.declaration_types[n.get('id')] = qt(n)
            if (n.get('definitionData') or {}).get('isPolymorphic'):
                self.polymorphic.add(n.get('name'))
                self.polymorphic.add('::'.join((*scope, n.get('name', ''))))
            if n.get('kind') in ('NamespaceDecl', 'CXXRecordDecl') and n.get('name'):
                scope = (*scope, n['name'])
            for ch in ast_children(n):
                records(ch, scope)
        for ch in chunks:
            records(ch)
        for ch in chunks:
            self.walk(ch, [])

    def walk(self, node, stack):
        if not isinstance(node, dict):
            return
        stack.append(node)
        kind = node.get('kind')
        before_node = len(self.occs)
        if kind == 'LambdaExpr':
            self.enter_lambda(node)
        if kind == 'DeclRefExpr':
            self.decl_ref(node, stack)
        elif kind == 'MemberExpr':
            self.member(node, stack)
        elif kind in ('VarDecl', 'ParmVarDecl', 'BindingDecl'):
            before = len(self.occs)
            self.declaration(node, stack)
            uneval = self.unevaluated(stack)
            if uneval and kind != 'ParmVarDecl':
                for o in self.occs[before:]:
                    o.update(inner=o['label'], label='UNEVAL', role='uneval-operand',
                             uneval=uneval, basis=f'clang:{uneval}')
        children = ast_children(node)
        if kind == 'CoroutineBodyStmt':
            children = children[:1]  # source body, excluding implicit parameter copies/suspend machinery
        elif kind in ('CoawaitExpr', 'CoyieldExpr'):
            children = children[2:]  # lowered calls carry actual parameter/object semantics
        elif kind == 'CoreturnStmt':
            children = children[1:]  # promise.return_value carries the operand's parameter semantics
        elif kind == 'BinaryConditionalOperator':
            children = [children[0], children[-1]]  # common operand occurs once in the source
        for child in children:
            if kind == 'LambdaExpr' and child.get('kind') == 'CXXRecordDecl':
                # The closure repeats the body; coroutine parameters occur only
                # in its call operator, not in the source-body sibling.
                for method in child.get('inner', []):
                    if method.get('kind') == 'CXXMethodDecl' and any(c.get('kind') == 'CoroutineBodyStmt' for c in method.get('inner', [])):
                        for param in method.get('inner', []):
                            if param.get('kind') == 'ParmVarDecl':
                                self.walk(param, stack + [method])
                continue  # the implicit closure class repeats the body
            self.walk(child, stack)
        if kind == 'FunctionDecl' and len(stack) > 1 and stack[-2].get('kind') == 'FunctionTemplateDecl' and not any(c.get('kind') == 'TemplateArgument' for c in children):
            for o in self.occs[before_node:]:
                o['_template_pattern'] = loc_off(node.get('loc', {}))
        if kind == 'FunctionTemplateDecl':
            # JSON does not flag type-dependent DeclRefExprs. The declaration
            # owning a TemplateArgument distinguishes instantiated bodies.
            instantiated = set()
            for child in children:
                if child.get('kind') == 'FunctionDecl' and any(c.get('kind') == 'TemplateArgument' for c in child.get('inner', [])):
                    instantiated.add(loc_off(child.get('loc', {})))
            for o in self.occs[before_node:]:
                if o.pop('_template_pattern', None) in instantiated:
                    o['dependent'] = True
        if kind in ('CoawaitExpr', 'CoyieldExpr'):
            # ready/suspend/resume reuse the operand. Report its strongest
            # effect once at the one source spelling.
            strength = {'NONVAR': 0, 'READ': 1, 'ESCAPE': 2, 'WRITE': 3, 'UNEVAL': 4}
            chosen = {}
            for o in self.occs[before_node:]:
                key = o['start'], o['end']
                previous = chosen.get(key)
                if previous is None or strength[o['label']] > strength[previous['label']]:
                    chosen[key] = o
            self.occs[before_node:] = chosen.values()
        if kind == 'LambdaExpr':
            self.lambda_modes.pop()
        stack.pop()

    def enter_lambda(self, node):
        modes = {}
        for ch in node.get('inner', []):
            if ch.get('kind') in ('CXXRecordDecl', 'CompoundStmt'):
                continue
            cast = ch
            ref = True
            while cast.get('kind') in ('ImplicitCastExpr', 'ParenExpr') and cast.get('inner'):
                if cast.get('castKind') == 'LValueToRValue':
                    ref = False
                cast = cast['inner'][0]
            if cast.get('kind') == 'DeclRefExpr' and (cast.get('referencedDecl') or {}).get('id'):
                modes[cast['referencedDecl']['id']] = 'ref' if ref and ch is cast else 'copy'
        self.lambda_modes.append(modes)

    def add(self, rng, name, label, role, basis, node=None, **extra):
        if rng is None:
            return
        s, e = rng
        d = {'start': s, 'end': e, 'text': name, 'label': label, 'role': role, 'basis': basis}
        if node is not None and node.get('isTypeDependent'):
            d['dependent'] = True
        d.update(extra)
        self.occs.append(d)

    def declaration(self, node, stack):
        rng = self.decl_range(node)
        kind = node['kind']
        parent = stack[-2] if len(stack) > 1 else {}
        gparent = stack[-3] if len(stack) > 2 else {}
        name = node.get('name')
        if name:
            self.var_names.add(name)
        if kind == 'ParmVarDecl':
            owner_has_body = any(ch.get('kind') in ('CompoundStmt', 'CXXTryStmt', 'CoroutineBodyStmt') for ch in parent.get('inner', []))
            role = 'param-name' if owner_has_body else 'prototype-param-name'
            self.add(rng, name, 'NONVAR', role, f'clang:ParmVarDecl({"definition" if owner_has_body else "prototype"})', node)
            return
        if kind == 'BindingDecl':
            self.add(rng, name, 'WRITE', 'decl-name-binding', 'clang:BindingDecl', node)
            return
        if 'isImplicit' in node:
            return
        role = 'decl-name'
        label = 'WRITE'
        if gparent.get('kind') == 'CXXForRangeStmt':
            role = 'decl-name-rangefor'
        elif parent.get('kind') == 'CXXCatchStmt':
            role, label = 'decl-name-catch', 'NONVAR'
        elif gparent.get('kind') in ('IfStmt', 'WhileStmt', 'SwitchStmt', 'ForStmt') and parent.get('kind') == 'DeclStmt' and self.is_condition(gparent, parent):
            role = 'decl-name-cond' if node.get('init') else 'decl-name-noinit'
        if not node.get('init') and role == 'decl-name':
            role, label = 'decl-name-noinit', 'NONVAR'
            if parent.get('kind') == 'DeclStmt' and [x for x in parent.get('inner', []) if x.get('kind') == 'VarDecl'][:1] != [node]:
                role = 'decl-name-noinit-later'
        if node.get('storageClass') == 'extern' or (not node.get('init') and node.get('storageClass') == 'static' and False):
            role, label = 'decl-name-noinit', 'NONVAR'
        self.add(rng, name, label, role, f"clang:VarDecl{'(init)' if node.get('init') else '(no-init)'}", node)

    @staticmethod
    def is_condition(stmt, decl_stmt):
        inner = stmt.get('inner', [])
        k = stmt.get('kind')
        if k == 'ForStmt':
            return False
        return decl_stmt in inner[:2]

    def member(self, node, stack):
        name = node.get('name')
        rng = self.name_range(node, name) if name else None
        decl = node.get('referencedMemberDecl')
        method = bool(node.get('referencedMemberDecl')) and qt(node).startswith('<bound') or (len(stack) > 1 and stack[-2].get('kind') in ('CXXMemberCallExpr',))
        self.add(rng, name, 'NONVAR', 'target-callee' if method and self.in_assign_lhs(stack) else 'member-name', 'clang:MemberExpr', node)

    def decl_ref(self, node, stack):
        ref = node.get('referencedDecl') or {}
        name = ref.get('name')
        if not name:
            return
        rng = self.name_range(node, name)
        if rng is None:
            return
        rk = ref.get('kind')
        # Clang's implicit condition test is spelled at the declaration token.
        # It is not a second source occurrence of that identifier.
        if rng[0] == self.declaration_locations.get(ref.get('id')) and any(n.get('kind') in ('IfStmt', 'WhileStmt', 'SwitchStmt', 'ForStmt') for n in stack):
            return
        if rk not in ('VarDecl', 'ParmVarDecl', 'BindingDecl', 'DecompositionDecl'):
            role = 'callee' if rk in ('FunctionDecl', 'CXXMethodDecl') else 'enumerator-or-other'
            if role == 'callee' and self.in_assign_lhs(stack):
                role = 'target-callee'
            self.add(rng, name, 'NONVAR', role, f'clang:DeclRef({rk})', node)
            return
        self.var_names.add(name)
        label, detail = self.climb(stack)
        role = self.role(stack, label, detail)
        if detail in ('method-object', 'const-method-object'):
            role = 'callee-object'
        scan = self.unevaluated(stack)
        own_method = any(method_body_boundary(stack, i) for i in range(len(stack)-1))
        uneval = scan or ('unevaluated' if not own_method and node.get('nonOdrUseReason') == 'unevaluated' else None)
        extra = {'detail': detail}
        if detail == 'asm-read-write':
            extra['sub'] = 'read-write'
        if uneval:
            extra['inner'] = label
            label = 'UNEVAL'
            extra['uneval'] = uneval
            role = 'uneval-operand'
            basis = f'clang:{uneval}'
        else:
            basis = f'clang:{detail}'
        if self.lambda_modes and any(k == 'CompoundStmt' and stack[j - 1].get('kind') == 'LambdaExpr' for j, k in ((j, st.get('kind')) for j, st in enumerate(stack)) if j > 0):
            extra['in_lambda'] = True
        if extra.get('in_lambda'):
            mode = None
            for m in reversed(self.lambda_modes):
                if ref.get('id') in m:
                    mode = m[ref['id']]
                    break
            if mode:
                extra['capture'] = mode
                if label == 'WRITE':
                    role = 'lambda-write-ref' if mode == 'ref' else 'lambda-write-copy'
        self.add(rng, name, label, role, basis, node, **extra)

    @staticmethod
    def in_assign_lhs(stack):
        """The node at the top of the stack lies in the written operand of an assignment (not crossing a lambda or function)."""
        for i in range(len(stack) - 2, -1, -1):
            n, child = stack[i], stack[i + 1]
            k = n.get('kind')
            if k in ('LambdaExpr', 'FunctionDecl', 'CXXMethodDecl'):
                return False
            if k in ('BinaryOperator', 'CompoundAssignOperator') and n.get('opcode') in ASSIGN_OPS and n['inner'][0] is child:
                return True
            if k == 'CXXOperatorCallExpr' and len(n.get('inner', [])) > 1 and n['inner'][1] is child:
                callee = n['inner'][0]
                while callee.get('inner') and callee.get('kind') != 'DeclRefExpr':
                    callee = callee['inner'][0]
                if (callee.get('referencedDecl') or {}).get('name') == 'operator=':
                    return True
        return False

    # -- climbing from a DeclRefExpr to the node that USES the lvalue
    def climb(self, stack):
        i = len(stack) - 1
        partial = False
        decayed = False
        while i > 0:
            node = stack[i]
            parent = stack[i - 1]
            pk = parent.get('kind')
            idx = next((j for j, c in enumerate(parent.get('inner', [])) if c is node), -1)
            if pk == 'ImplicitCastExpr' or pk == 'CStyleCastExpr' or pk == 'CXXStaticCastExpr' or pk == 'CXXFunctionalCastExpr' or pk == 'CXXReinterpretCastExpr' or pk == 'CXXConstCastExpr':
                ck = parent.get('castKind')
                if ck == 'LValueToRValue':
                    return 'READ', 'lvalue-to-rvalue' + ('(partial)' if partial else '')
                if ck == 'ArrayToPointerDecay':
                    gp = stack[i - 2] if i >= 2 else {}
                    if gp.get('kind') == 'ArraySubscriptExpr':
                        partial = True
                        i -= 2
                        continue
                    if gp.get('kind') in CALLS or gp.get('kind') in ('VarDecl', 'InitListExpr', 'ReturnStmt'):
                        return 'ESCAPE', 'array-decay'
                    return 'READ', 'array-decay'
                if ck == 'ToVoid':
                    return 'READ', 'discarded'
                if ck in PASS_CASTS or (pk != 'ImplicitCastExpr' and parent.get('valueCategory') == 'lvalue'):
                    i -= 1
                    continue
                return 'READ', f'cast:{ck}'
            if pk in ('ParenExpr', 'ExprWithCleanups', 'CXXBindTemporaryExpr', 'MaterializeTemporaryExpr', 'ConstantExpr', 'OpaqueValueExpr'):
                i -= 1
                continue
            if pk == 'MemberExpr':
                if parent.get('isArrow'):
                    return 'READ', 'arrow-base'
                md = parent.get('referencedMemberDecl')
                if md and not str(md).startswith('0x') is False:
                    pass
                if parent.get('valueCategory') == 'prvalue' or qt(parent).startswith('<bound member'):
                    gp = stack[i - 2] if i >= 2 else {}
                    sig = self.declaration_types.get(md, qt(parent))
                    return ('READ', 'const-method-object') if is_const_method(sig) else ('ESCAPE', 'method-object')
                partial = True
                i -= 1
                continue
            if pk == 'ExtVectorElementExpr':
                partial = True
                i -= 1
                continue
            if pk == 'ChooseExpr':
                if idx == 0:
                    return 'READ', 'condition'
                i -= 1
                continue
            if pk == 'ArraySubscriptExpr':
                if idx == 0:
                    partial = True
                    i -= 1
                    continue
                return 'READ', 'subscript-index'
            if pk == 'ConditionalOperator' or pk == 'BinaryConditionalOperator':
                if idx == 0 and pk != 'BinaryConditionalOperator':
                    return 'READ', 'condition'
                i -= 1
                continue
            if pk == 'BinaryOperator' and parent.get('opcode') == ',' and idx == 1:
                i -= 1
                continue
            if pk == 'UnaryOperator':
                op = parent.get('opcode')
                if op == '&':
                    # *(&object) designates object, including through parentheses.
                    j = i - 2
                    while j >= 0 and stack[j].get('kind') == 'ParenExpr':
                        j -= 1
                    if self.recovering and j >= 0 and stack[j].get('kind') == 'UnaryOperator' and stack[j].get('opcode') == '*':
                        i = j
                        continue
                    return 'ESCAPE', 'address-of'
                if op in ('++', '--'):
                    return 'WRITE', 'update'
                if op in ('__real', '__imag', '__extension__'):
                    i -= 1
                    continue
                return 'READ', f'unary:{op}'
            if pk in ('BinaryOperator', 'CompoundAssignOperator'):
                if parent.get('opcode') in ASSIGN_OPS and idx == 0:
                    return 'WRITE', 'assign' + ('(partial)' if partial else '')
                return 'READ', f"binary:{parent.get('opcode')}"
            if pk == 'CXXOperatorCallExpr':
                return self.operator_call(parent, idx, partial)
            if pk == 'GCCAsmStmt':
                b = loc_off(parent.get('range', {}).get('begin', {}))
                e = loc_off(parent.get('range', {}).get('end', {}), True)
                target = loc_off(node.get('range', {}).get('begin', {}))
                if b is not None and e is not None and target is not None:
                    for m in re.finditer(rb'"([^"\\]*(?:\\.[^"\\]*)*)"\s*\(', self.src[b:e]):
                        # The last constraint preceding this operand is its own;
                        # input constraints lack the output '=' / '+' modifier.
                        start = b + m.end()
                        depth, end = 1, start
                        while end < e and depth:
                            depth += (self.src[end:end+1] == b'(') - (self.src[end:end+1] == b')')
                            end += 1
                        if start <= target < end:
                            constraint = m.group(1)
                            if b'+' in constraint:
                                return 'WRITE', 'asm-read-write'
                            if b'=' in constraint:
                                return 'WRITE', 'asm-output'
                return 'READ', 'asm-input'
            if pk in CALLS:
                return self.call_arg(parent, idx, stack, i)
            if pk == 'LambdaExpr':
                return 'ESCAPE', 'ref-capture'
            if pk == 'VarDecl':
                t = qt(parent)
                if t.endswith('&&') or (t.endswith('&') and not t.startswith('const ')):
                    return 'ESCAPE', 'ref-bind'
                if t.endswith('&'):
                    return 'READ', 'const-ref-bind'
                return 'READ', 'init'
            if pk == 'ReturnStmt':
                return 'ESCAPE', 'returned-lvalue'
            if pk is None and 'associationKind' in parent:
                i -= 1  # an association of _Generic: the selected result stays an lvalue of the selection
                continue
            if pk == 'GenericSelectionExpr' and idx != 0:
                i -= 1
                continue
            if pk == 'DecompositionDecl':
                return ('ESCAPE', 'ref-bind') if qt(parent).endswith('&') and not qt(parent).startswith('const ') else ('READ', 'init')
            if pk in ('GenericSelectionExpr', 'UnaryExprOrTypeTraitExpr', 'CXXTypeidExpr', 'CXXNoexceptExpr', 'CXXFoldExpr', 'CompoundStmt', 'IfStmt', 'WhileStmt', 'ForStmt', 'DoStmt', 'SwitchStmt', 'CaseStmt'):
                return 'READ', f'operand-of-{pk}'
            return 'READ', f'parent:{pk}'
        return 'READ', 'top'

    def operator_call(self, parent, idx, partial):
        inner = parent.get('inner', [])
        callee = inner[0] if inner else {}
        while callee.get('inner') and callee.get('kind') != 'DeclRefExpr':
            callee = callee['inner'][0]
        ref = callee.get('referencedDecl') or {}
        opname = ref.get('name', '')
        sig = qt(ref) or qt(callee)
        arg = idx  # index in inner: 0 is the callee, args start at 1
        op = opname.replace('operator', '')
        if op in ASSIGN_OPS or op in ('++', '--'):
            if arg == 1:
                if ref.get('kind') == 'CXXMethodDecl' and is_const_method(sig):
                    return 'READ', 'const-method-object'
                return 'WRITE', f'operator{op}'
        params = split_params(sig) or []
        member = ref.get('kind') == 'CXXMethodDecl'
        if member:
            if arg == 1:
                return ('READ', 'const-method-object') if is_const_method(sig) else ('ESCAPE', 'method-object')
            if arg - 2 < len(params):
                k, d = param_kind(params[arg - 2])
                return k, d
        else:
            if arg - 1 < len(params):
                k, d = param_kind(params[arg - 1])
                return k, d
        return 'ESCAPE', 'operator-arg-unknown'

    def call_arg(self, parent, idx, stack, i):
        pk = parent['kind']
        inner = parent.get('inner', [])
        if pk in ('CXXConstructExpr', 'CXXTemporaryObjectExpr'):
            sig = (parent.get('ctorType') or {}).get('qualType', '')
            params = split_params(sig) or []
            if idx < len(params):
                return param_kind(params[idx])
            return 'ESCAPE', 'ctor-arg-unknown'
        if pk == 'CXXNewExpr':
            return 'READ', 'new-arg'
        if idx == 0:
            return 'READ', 'callee-expr'
        callee = inner[0] if inner else {}
        sig = qt(callee)
        params = split_params(sig)
        if params is None:
            return 'ESCAPE', 'call-arg-unknown'
        if idx - 1 < len(params):
            return param_kind(params[idx - 1])
        return 'READ', 'variadic-arg'

    def unevaluated(self, stack):
        for i in range(len(stack) - 2, -1, -1):
            n = stack[i]
            k = n.get('kind')
            if method_body_boundary(stack, i):
                return None
            if k == 'UnaryExprOrTypeTraitExpr':
                if n.get('argType') and n.get('name') == 'sizeof':
                    continue  # type operand: a VLA bound inside is evaluated
                operand = (n.get('inner') or [{}])[0]
                if n.get('name') == 'sizeof' and runtime_size(n) is not False:
                    continue  # an expression of VLA type has a runtime size
                return 'sizeof-or-alignof'
            if k == 'CXXTypeidExpr':
                operand = (n.get('inner') or [{}])[0]
                t = (operand.get('type') or {}).get('desugaredQualType', qt(operand))
                t = re.sub(r'\b(const|volatile|struct|class)\b|[&]', '', t).strip()
                if operand.get('valueCategory') != 'prvalue' and t in self.polymorphic:
                    continue
                return 'typeid-prvalue' if operand.get('valueCategory') == 'prvalue' else 'typeid-glvalue'
            if k == 'CXXNoexceptExpr':
                return 'noexcept'
            if k == 'GenericSelectionExpr':
                child = stack[i + 1]
                inner = n.get('inner', [])
                if inner and inner[0] is child:
                    return '_Generic-controlling'
            if k is None and 'associationKind' in n and not n.get('selected'):
                return '_Generic-unselected'
            if k == 'RequiresExpr':
                return 'requires'
            if k == 'CXXAssumeAttr':
                return 'builtin-assume'
            if k in ('ConditionalOperator', 'ChooseExpr'):
                inner = n.get('inner', [])
                value = self.constant_values.get(n.get('id')) if k == 'ConditionalOperator' else integer_constant(inner[0]) if inner else None
                if value is not None and len(inner) == 3 and stack[i+1] is inner[2 if value else 1]:
                    return 'constant-unselected' if k == 'ConditionalOperator' else 'choose-unselected'
            if k == 'CallExpr':
                callee = (n.get('inner') or [{}])[0]
                while callee.get('inner'):
                    callee = callee['inner'][0]
                builtin = (callee.get('referencedDecl') or {}).get('name')
                if builtin in ('__builtin_constant_p', '__builtin_object_size', '__builtin_classify_type', '__builtin_assume') and stack[i+1] is not n['inner'][0]:
                    return 'builtin-' + builtin.removeprefix('__builtin_').replace('_', '-')
        return None

    # -- role: the position class
    def role(self, stack, label, detail):
        node = stack[-1]
        kinds = [s.get('kind') for s in stack]
        # nearest enclosing initializer and assignment-lhs, not crossing a lambda body or function
        in_init = None
        in_lhs = None
        lhs_path = []
        for i in range(len(stack) - 2, -1, -1):
            n = stack[i]
            k = n.get('kind')
            child = stack[i + 1]
            if k == 'LambdaExpr' and child.get('kind') == 'CompoundStmt':
                break  # the lambda body is its own statement context
            if k in ('FunctionDecl', 'CXXMethodDecl'):
                break
            if k == 'VarDecl' and in_init is None and in_lhs is None and n.get('inner') and child in n['inner']:
                in_init = (i, n)
            if k in ('BinaryOperator', 'CompoundAssignOperator') and n.get('opcode') in ASSIGN_OPS and n['inner'][0] is child and in_lhs is None:
                in_lhs = (i, n)
            if k == 'CXXOperatorCallExpr' and in_lhs is None:
                callee = (n.get('inner') or [{}])[0]
                while callee.get('inner') and callee.get('kind') != 'DeclRefExpr':
                    callee = callee['inner'][0]
                if (callee.get('referencedDecl') or {}).get('name') == 'operator=' and len(n['inner']) > 1 and n['inner'][1] is child:
                    in_lhs = (i, n)
        parent = stack[-2] if len(stack) > 1 else {}
        if detail.startswith('asm-'):
            return 'asm-output' if label == 'WRITE' else 'expr-operand'
        if label == 'WRITE':
            if detail.startswith('assign'):
                if in_init:
                    return 'assign-nested-init'
                return 'assign-target-partial' if 'partial' in detail else 'assign-target'
            if detail.startswith('operator') and detail not in ('operator++', 'operator--'):
                return 'assign-target'
            # update: statement level when the update (or cast of it) hangs directly off a statement list
            up = None
            for j in range(len(stack) - 2, -1, -1):
                if (stack[j].get('kind') == 'UnaryOperator' and stack[j].get('opcode') in ('++', '--') or
                    detail in ('operator++', 'operator--') and stack[j].get('kind') == 'CXXOperatorCallExpr'):
                    up = j
                    break
            if up is not None:
                pp = stack[up - 1] if up > 0 else {}
                if pp.get('kind') in ('CompoundStmt', 'ForStmt', 'IfStmt', 'WhileStmt', 'DoStmt', 'CaseStmt', 'DefaultStmt', 'LabelStmt', 'ParenExpr') and pp.get('kind') != 'ParenExpr':
                    return 'update-standalone'
                if in_init:
                    return 'update-nested-init'
            return 'update-nested-expr'
        if in_lhs:
            # position relative to the written lvalue
            i0 = in_lhs[0]
            path = stack[i0 + 1:]
            pk = [p.get('kind') for p in path]
            ops = [p for p in path if p.get('kind') == 'UnaryOperator' and p.get('opcode') == '*']
            for j, p in enumerate(path[:-1]):
                if p.get('kind') in ('ConditionalOperator', 'BinaryConditionalOperator') and (p.get('inner') or [None])[0] is path[j + 1]:
                    return 'target-cond'
            call_nodes = [p for p in path if p.get('kind') in CALLS]
            if call_nodes:
                c = call_nodes[0]
                ci = path.index(c)
                nxt = path[ci + 1] if ci + 1 < len(path) else None
                callee = (c.get('inner') or [{}])[0]
                return 'target-callee' if nxt is callee else 'target-call-arg'
            if ops:
                d = path.index(ops[0])
                chain = path[d + 1:-1]
                arith = all(p.get('kind') in ('ImplicitCastExpr', 'ParenExpr', 'CStyleCastExpr', 'CXXStaticCastExpr', 'CXXFunctionalCastExpr', 'CXXReinterpretCastExpr') or (p.get('kind') == 'BinaryOperator' and p.get('opcode') in ('+', '-')) for p in chain)
                direct = all(p.get('kind') in ('ImplicitCastExpr', 'ParenExpr') for p in chain)
                if direct:
                    return 'deref-store-base'
                if arith and not any(p.get('kind') == 'UnaryOperator' and p.get('opcode') == '&' for p in chain):
                    return 'deref-store-operand-arith'
                return 'deref-store-operand-other'
            if 'ArraySubscriptExpr' in pk:
                sub = path[pk.index('ArraySubscriptExpr')]
                return 'subscript-store-base' if (sub.get('inner') or [None])[0] in path else 'subscript-store-index'
            if 'MemberExpr' in pk and any(p.get('kind') == 'MemberExpr' and p.get('isArrow') for p in path):
                return 'arrow-store-base'
            return 'store-operand'
        if in_init:
            i0, vd = in_init
            path = stack[i0 + 1:]
            pk = [p.get('kind') for p in path]
            if 'MemberExpr' in pk or 'ArraySubscriptExpr' in pk:
                return 'init-member-subscript'
            if 'LambdaExpr' in pk and path[pk.index('LambdaExpr') + 1:pk.index('LambdaExpr') + 2] and (path[pk.index('LambdaExpr') + 1].get('kind') not in ('CompoundStmt',)):
                return 'init-capture-operand'
            if 'InitListExpr' in pk:
                return 'init-list-element'
            for p in reversed(path[:-1]):
                if p.get('kind') in ('CXXNewExpr', 'CXXConstructExpr', 'CXXTemporaryObjectExpr'):
                    return 'init-ctor-arg'
                if p.get('kind') in ('CallExpr', 'CXXMemberCallExpr', 'CXXOperatorCallExpr'):
                    c = p
                    ci = path.index(c)
                    nxt = path[ci + 1] if ci + 1 < len(path) else None
                    return 'init-callee' if nxt is (c.get('inner') or [None])[0] else 'init-call-arg'
            return 'init-value'
        # not in an initializer or a target
        for p in reversed(stack[:-1]):
            if p.get('kind') in ('BinaryOperator', 'CompoundAssignOperator') and p.get('opcode') in ASSIGN_OPS:
                return 'rhs-value'
            if p.get('kind') in ('CallExpr', 'CXXMemberCallExpr', 'CXXOperatorCallExpr'):
                return 'call-arg'
        return 'expr-operand'


def integer_constant(n):
    """Read a constant already evaluated by clang; never emulate C arithmetic."""
    k = n.get('kind')
    if k in ('IntegerLiteral', 'CharacterLiteral', 'CXXBoolLiteralExpr', 'ConstantExpr') and 'value' in n:
        try:
            return int(n['value'])
        except (TypeError, ValueError):
            return None
    return None
