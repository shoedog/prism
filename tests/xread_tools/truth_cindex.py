"""Small libclang C-API adapter; token/cursor evidence on an unchanged locked TU.

No Python clang package, guessed language mode, or Prism input is used. The
library's bytes join truth authority; its version must match the locked driver.
"""
import ctypes as C
from contextlib import contextmanager
from bisect import bisect_right
import hashlib
import os
from pathlib import Path
import shutil
from truth_cache_provenance import BoundRefusal


class String(C.Structure):
    _fields_ = [('data', C.c_void_p), ('flags', C.c_uint)]


class Cursor(C.Structure):
    _fields_ = [('kind', C.c_uint), ('xdata', C.c_int), ('data', C.c_void_p * 3)]


class Type(C.Structure):
    _fields_ = [('kind', C.c_uint), ('data', C.c_void_p * 2)]


class Location(C.Structure):
    _fields_ = [('data', C.c_void_p * 2), ('offset', C.c_uint)]


class Range(C.Structure):
    _fields_ = [('data', C.c_void_p * 2), ('begin', C.c_uint), ('end', C.c_uint)]


class Token(C.Structure):
    _fields_ = [('data', C.c_uint * 4), ('ptr', C.c_void_p)]


def library_identity():
    explicit = os.environ.get('XREAD_LIBCLANG')
    driver = Path(shutil.which('clang') or '/nonexistent').resolve()
    paths = [Path(explicit)] if explicit else [
        driver.parent.parent / 'lib/libclang.dylib',
        driver.parent.parent / 'lib/libclang.so',
        Path('/Library/Developer/CommandLineTools/usr/lib/libclang.dylib')]
    for path in paths:
        if path.is_absolute() and path.is_file():
            h = hashlib.sha256()
            with path.open('rb') as stream:
                for block in iter(lambda: stream.read(1024 * 1024), b''): h.update(block)
            return dict(path=str(path.resolve()), sha256=h.hexdigest())
    return dict(unavailable='matching libclang not found; set absolute XREAD_LIBCLANG')


class Index:
    def __init__(self, identity):
        if 'path' not in identity: raise ValueError(identity['unavailable'])
        self.lib = C.CDLL(identity['path'])
        P, U = C.c_void_p, C.c_uint
        signatures = {
            'getCString': (C.c_char_p, [String]), 'disposeString': (None, [String]),
            'getClangVersion': (String, []), 'createIndex': (P, [C.c_int, C.c_int]),
            'disposeIndex': (None, [P]), 'disposeTranslationUnit': (None, [P]),
            'parseTranslationUnit': (P, [P, C.c_char_p, C.POINTER(C.c_char_p), C.c_int, P, U, U]),
            'getNumDiagnostics': (U, [P]), 'getDiagnostic': (P, [P, U]),
            'getDiagnosticSeverity': (U, [P]), 'disposeDiagnostic': (None, [P]),
            'getFile': (P, [P, C.c_char_p]), 'getLocationForOffset': (Location, [P, P, U]),
            'getRange': (Range, [Location, Location]),
            'getRangeStart': (Location, [Range]), 'getRangeEnd': (Location, [Range]),
            'getSpellingLocation': (None, [Location, C.POINTER(P), C.POINTER(U), C.POINTER(U), C.POINTER(U)]),
            'getTranslationUnitCursor': (Cursor, [P]), 'getCursorExtent': (Range, [Cursor]),
            'getCursorType': (Type, [Cursor]), 'getCanonicalType': (Type, [Type]),
            'getArrayElementType': (Type, [Type]),
            'getCursorLocation': (Location, [Cursor]), 'getCursorReferenced': (Cursor, [Cursor]),
            'getCursorKindSpelling': (String, [U]),
            'tokenize': (None, [P, Range, C.POINTER(C.POINTER(Token)), C.POINTER(U)]),
            'disposeTokens': (None, [P, C.POINTER(Token), U]),
            'annotateTokens': (None, [P, C.POINTER(Token), U, C.POINTER(Cursor)]),
            'getTokenKind': (U, [Token]), 'getTokenExtent': (Range, [P, Token])}
        for name, (result, args) in signatures.items():
            fn = getattr(self.lib, 'clang_' + name)
            fn.restype, fn.argtypes = result, args
            setattr(self, name, fn)
        self.visitor = C.CFUNCTYPE(U, Cursor, Cursor, P)
        self.visitChildren = self.lib.clang_visitChildren
        self.visitChildren.restype = U
        self.visitChildren.argtypes = [Cursor, self.visitor, P]

    def string(self, value):
        try: return (self.getCString(value) or b'').decode()
        finally: self.disposeString(value)

    def point(self, loc, file):
        actual, offset = C.c_void_p(), C.c_uint()
        self.getSpellingLocation(loc, C.byref(actual), None, None, C.byref(offset))
        return offset.value if actual.value == file else None

    def span(self, extent, file):
        return self.point(self.getRangeStart(extent), file), self.point(self.getRangeEnd(extent), file)

    def kind(self, cursor):
        return self.string(self.getCursorKindSpelling(cursor.kind))


def ast_refusal(api, tu, cwd, reason):
    # libclang can enter a different header than the clang driver. Capture the
    # TU's own inclusion inventory before its lifetime ends.
    visitor = C.CFUNCTYPE(None, C.c_void_p, C.POINTER(Location), C.c_uint, C.c_void_p)
    files = set()
    try:
        filename = api.lib.clang_getFileName
        filename.argtypes, filename.restype = [C.c_void_p], String
        include = api.lib.clang_getInclusions
        include.argtypes, include.restype = [C.c_void_p, visitor, C.c_void_p], None
        def record(file, stack, length, data):
            try:
                name = api.string(filename(file))
                files.add(os.path.abspath(Path(cwd)/name) if name else None)
            except Exception:
                files.add(None)  # ctypes callbacks cannot propagate exceptions.
        include(tu, visitor(record), None)
    except (AttributeError, OSError, C.ArgumentError):
        return ValueError(reason)
    if not files or None in files:
        return ValueError(reason)
    return BoundRefusal(reason, files)


@contextmanager
def translation_unit(path, tu_path, argv, cwd, compiler):
    identity = library_identity()
    api = Index(identity)
    version = api.string(api.getClangVersion())
    if version != compiler.splitlines()[0]: raise BoundRefusal('libclang/locked compiler version mismatch')
    # Retain every locked argument, including prefix, flags, includes and defines.
    # Remove only the driver's JSON-output action. libclang supplies its own action.
    if argv[-4:] != ['-fsyntax-only', '-Xclang', '-ast-dump=json', str(tu_path)]:
        raise BoundRefusal('unexpected locked AST invocation')
    args = ['-working-directory', str(cwd), *argv[1:-4]]
    index = api.createIndex(0, 0)
    tu = None
    try:
        encoded = (C.c_char_p * len(args))(*(s.encode() for s in args))
        tu = api.parseTranslationUnit(index, str(tu_path).encode(), encoded, len(args), None, 0, 1)
        if not tu: raise ValueError('libclang could not parse locked TU')
        for i in range(api.getNumDiagnostics(tu)):
            diagnostic = api.getDiagnostic(tu, i)
            try:
                if api.getDiagnosticSeverity(diagnostic) >= 3:
                    # Parse and semantic issues are AST evidence. A preprocessor,
                    # filesystem or unclassified diagnostic can depend on the host.
                    reason = 'libclang partial/error AST refused'
                    try:
                        category = api.lib.clang_getDiagnosticCategoryText
                        category.argtypes, category.restype = [C.c_void_p], String
                        if api.string(category(diagnostic)) in ('Parse Issue', 'Semantic Issue'):
                            raise ast_refusal(api, tu, cwd, reason)
                    except (AttributeError, OSError, UnicodeError, C.ArgumentError):
                        pass
                    raise ValueError(reason)
            finally: api.disposeDiagnostic(diagnostic)
        file = api.getFile(tu, str(path).encode())
        if not file: raise ast_refusal(api, tu, cwd, 'locked source absent from libclang TU')
        yield api, tu, file, dict(identity, version=version, argv=args, translation_unit=str(tu_path))
    finally:
        if tu: api.disposeTranslationUnit(tu)
        api.disposeIndex(index)


def annotated_tokens(path, tu_path, argv, cwd, compiler, source_size):
    with translation_unit(path, tu_path, argv, cwd, compiler) as (api, tu, file, proof):
        macros = []
        def visit(cursor, parent, data):
            # Detailed preprocessing records are immediate TU children. Do not
            # recurse through the (potentially very large) semantic AST here.
            if cursor.kind == 502:  # CXCursor_MacroExpansion / MacroInstantiation
                a, b = api.span(api.getCursorExtent(cursor), file)
                if a is not None and b is not None: macros.append((a, b))
            return 1  # CXChildVisit_Continue
        callback = api.visitor(visit)
        api.visitChildren(api.getTranslationUnitCursor(tu), callback, None)
        macro_starts, macro_ends = [], []
        for a, b in sorted(macros):
            macro_starts.append(a)
            macro_ends.append(max(b, macro_ends[-1] if macro_ends else b))
        extent = api.getRange(api.getLocationForOffset(tu, file, 0), api.getLocationForOffset(tu, file, source_size))
        tokens = C.POINTER(Token)()
        count = C.c_uint()
        api.tokenize(tu, extent, C.byref(tokens), C.byref(count))
        try:
            cursors = (Cursor * count.value)()
            api.annotateTokens(tu, tokens, count, cursors)
            rows = []
            for i in range(count.value):
                a, b = api.span(api.getTokenExtent(tu, tokens[i]), file)
                if a is None or b is None: continue
                cursor = cursors[i]
                macro_index = bisect_right(macro_starts, a) - 1
                rows.append(dict(start=a, end=b, token_kind=api.getTokenKind(tokens[i]),
                    cursor_kind=api.kind(cursor), reference_kind=api.kind(api.getCursorReferenced(cursor)),
                    cursor_offset=api.point(api.getCursorLocation(cursor), file),
                    macro=macro_index >= 0 and a < macro_ends[macro_index]))
            return rows, proof
        finally:
            if tokens: api.disposeTokens(tu, tokens, count)

def sizeof_types(nodes, path, tu_path, argv, cwd, compiler):
    """Bind each JSON expression operand to the same UnaryExpr and child extents."""
    from truth_clang import ast_children, loc_off

    def span(node):
        region = node.get('range', {})
        return loc_off(region.get('begin', {})), loc_off(region.get('end', {}), True)

    wanted = {}
    def collect(n):
        if n.get('kind') == 'UnaryExprOrTypeTraitExpr' and n.get('name') == 'sizeof' and not n.get('argType'):
            children = n.get('inner', [])
            if len(children) == 1:
                target = span(n), span(children[0])
                if all(None not in extent for extent in target):
                    wanted.setdefault(target, []).append(n)
        for child in ast_children(n):
            collect(child)
    for n in nodes:
        collect(n)
    if not wanted:
        return
    with translation_unit(path, tu_path, argv, cwd, compiler) as (api, tu, file, _):
        found = {}
        def visit(cursor, parent, _):
            if parent.kind == 136:  # CXCursor_UnaryExpr, including sizeof
                key = api.span(api.getCursorExtent(parent), file), api.span(api.getCursorExtent(cursor), file)
                if key in wanted:
                    ty = api.getCanonicalType(api.getCursorType(cursor))
                    while ty.kind == 112:  # ConstantArray may have a variable-sized element
                        ty = api.getCanonicalType(api.getArrayElementType(ty))
                    if ty.kind not in (0, 1, 26, 114, 116):  # invalid, unexposed, dependent or incomplete
                        found.setdefault(key, set()).add(ty.kind == 115)  # VariableArray
            return 2  # CXChildVisit_Recurse
        api.visitChildren(api.getTranslationUnitCursor(tu), api.visitor(visit), None)
        for key, values in found.items():
            if len(values) == 1:
                for n in wanted[key]:
                    n['runtime_size'] = next(iter(values))
