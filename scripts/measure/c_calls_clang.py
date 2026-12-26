"""A ctypes binding to libclang and the parse of one compile unit into a plain record.

The C oracle imports this to find libclang and runs it as its guarded worker:
`python3 -I c_calls_clang.py JOB`. Nothing is built, run or fetched: libclang reads the
file and what it includes. Only the standard library and the distribution's libclang."""

from __future__ import annotations

import ctypes as ct
import ctypes.util
import glob
import gzip
import hashlib
import json
import os
from pathlib import Path
import re
import sys

MINIMUM = 17  # clang_getCursorBinaryOperatorKind, which tells `=` from the other operators.
NEEDS = (f"libclang {MINIMUM} or newer: pass --libclang FILE, set PRISM_LIBCLANG, "
         "or install your distribution's libclang package")

# CXCursorKind
UNION_DECL, FUNCTION_DECL, TYPE_REF = 3, 8, 43
UNEXPOSED_EXPR, DECL_REF, MEMBER_REF_EXPR, CALL = 100, 101, 102, 103
INTEGER, STRING, PAREN, UNARY, SUBSCRIPT, BINARY = 106, 109, 111, 112, 113, 114
CONDITIONAL, CSTYLE_CAST, COMPOUND_LITERAL, INIT_LIST = 116, 117, 118, 119
MACRO_DEFINITION, MACRO_EXPANSION, INCLUSION = 501, 502, 503
# CXTypeKind
VOID, POINTER, RECORD, FUNCTION_NOPROTO, FUNCTION_PROTO = 2, 101, 105, 110, 111
CONSTANT_ARRAY, INCOMPLETE_ARRAY = 112, 114
INTERNAL_LINKAGE = 2
ASSIGN = 22  # CXBinaryOperator_Assign
PARSE_OPTIONS = 0x01 | 0x200  # DetailedPreprocessingRecord | KeepGoing
IDENTIFIER = re.compile(rb"[A-Za-z_$][A-Za-z0-9_$]*")


class ClangUnavailable(RuntimeError):
    pass


class CXString(ct.Structure):
    _fields_ = [("data", ct.c_void_p), ("flags", ct.c_uint)]


class Cursor(ct.Structure):
    _fields_ = [("kind", ct.c_int), ("xdata", ct.c_int), ("data", ct.c_void_p * 3)]


class Location(ct.Structure):
    _fields_ = [("ptr", ct.c_void_p * 2), ("offset", ct.c_uint)]


class Range(ct.Structure):
    _fields_ = [("ptr", ct.c_void_p * 2), ("begin", ct.c_uint), ("end", ct.c_uint)]


class Ranges(ct.Structure):
    _fields_ = [("count", ct.c_uint), ("ranges", ct.POINTER(Range))]


class Type(ct.Structure):
    _fields_ = [("kind", ct.c_int), ("data", ct.c_void_p * 2)]


class DlInfo(ct.Structure):
    _fields_ = [("fname", ct.c_char_p), ("fbase", ct.c_void_p),
                ("sname", ct.c_char_p), ("saddr", ct.c_void_p)]


CHILD = ct.CFUNCTYPE(ct.c_int, Cursor, Cursor, ct.c_void_p)
FIELD = ct.CFUNCTYPE(ct.c_int, Cursor, ct.c_void_p)
INCLUSIONS = ct.CFUNCTYPE(None, ct.c_void_p, ct.POINTER(Location), ct.c_uint, ct.c_void_p)
_P, _I, _U = ct.c_void_p, ct.c_int, ct.c_uint
_OUT = [Location, ct.POINTER(_P), ct.POINTER(_U), ct.POINTER(_U), ct.POINTER(_U)]
FUNCTIONS = {
    "clang_getClangVersion": (CXString, []),
    "clang_getCString": (ct.c_char_p, [CXString]),
    "clang_disposeString": (None, [CXString]),
    "clang_createIndex": (_P, [_I, _I]),
    "clang_disposeIndex": (None, [_P]),
    "clang_parseTranslationUnit2": (_I, [_P, ct.c_char_p, ct.POINTER(ct.c_char_p), _I, _P, _U, _U,
                                         ct.POINTER(_P)]),
    "clang_disposeTranslationUnit": (None, [_P]),
    "clang_getTranslationUnitCursor": (Cursor, [_P]),
    "clang_visitChildren": (_U, [Cursor, CHILD, _P]),
    "clang_getCursorSpelling": (CXString, [Cursor]),
    "clang_getCursorExtent": (Range, [Cursor]),
    "clang_getCursorLocation": (Location, [Cursor]),
    "clang_getRangeStart": (Location, [Range]),
    "clang_getRangeEnd": (Location, [Range]),
    "clang_getFileLocation": (None, _OUT),
    "clang_Location_isInSystemHeader": (_I, [Location]),
    "clang_getFileName": (CXString, [_P]),
    "clang_getCursorType": (Type, [Cursor]),
    "clang_getCanonicalType": (Type, [Type]),
    "clang_getPointeeType": (Type, [Type]),
    "clang_getArrayElementType": (Type, [Type]),
    "clang_getArraySize": (ct.c_longlong, [Type]),
    "clang_getTypeDeclaration": (Cursor, [Type]),
    "clang_Type_visitFields": (_U, [Type, FIELD, _P]),
    "clang_getFieldDeclBitWidth": (_I, [Cursor]),
    "clang_getCursorSemanticParent": (Cursor, [Cursor]),
    "clang_getCursorReferenced": (Cursor, [Cursor]),
    "clang_getCursorDefinition": (Cursor, [Cursor]),
    "clang_isCursorDefinition": (_U, [Cursor]),
    "clang_Cursor_isNull": (_I, [Cursor]),
    "clang_getCursorLinkage": (_I, [Cursor]),
    "clang_getCursorBinaryOperatorKind": (_I, [Cursor]),
    "clang_Cursor_getNumArguments": (_I, [Cursor]),
    "clang_Cursor_getArgument": (Cursor, [Cursor, _U]),
    "clang_Cursor_Evaluate": (_P, [Cursor]),
    "clang_EvalResult_getAsLongLong": (ct.c_longlong, [_P]),
    "clang_EvalResult_dispose": (None, [_P]),
    "clang_getIncludedFile": (_P, [Cursor]),
    "clang_getInclusions": (None, [_P, INCLUSIONS, _P]),
    "clang_getAllSkippedRanges": (ct.POINTER(Ranges), [_P]),
    "clang_disposeSourceRangeList": (None, [ct.POINTER(Ranges)]),
    "clang_getNumDiagnostics": (_U, [_P]),
    "clang_getDiagnostic": (_P, [_P, _U]),
    "clang_disposeDiagnostic": (None, [_P]),
    "clang_getDiagnosticSeverity": (_I, [_P]),
    "clang_getDiagnosticSpelling": (CXString, [_P]),
    "clang_getDiagnosticLocation": (Location, [_P]),
}


def candidates():
    """The usual system names, the newest versioned ones first."""
    names = ["libclang.so", "libclang.so.1"]
    names += [f"libclang-{version}.so.1" for version in range(25, MINIMUM - 1, -1)]
    versioned = glob.glob("/usr/lib/llvm-*/lib/libclang.so.1")
    names += sorted(versioned, key=lambda path: [int(n) for n in re.findall(r"\d+", path)],
                    reverse=True)
    names += ["libclang.dylib", "/Library/Developer/CommandLineTools/usr/lib/libclang.dylib"]
    found = ctypes.util.find_library("clang")
    return names + ([found] if found else [])


def load(name):
    library = ct.CDLL(name)
    for symbol, (restype, argtypes) in FUNCTIONS.items():
        function = getattr(library, symbol)
        function.restype, function.argtypes = restype, argtypes
    return library


def library_path(library, name):
    """The file the dynamic loader took for `name`."""
    info = DlInfo()
    address = ct.cast(library.clang_getClangVersion, ct.c_void_p)
    dladdr = ct.CDLL(None).dladdr
    dladdr.argtypes, dladdr.restype = [ct.c_void_p, ct.POINTER(DlInfo)], ct.c_int
    return os.path.realpath(os.fsdecode(info.fname) if dladdr(address, ct.byref(info)) else name)


def call_arguments(data, start, end):
    """The byte spans of the written arguments of the call at `start`, or [] when none are written.

    `end` closes the call: the arguments are the parentheses that end there. An empty range
    (`end <= start`) reads the parentheses after the name at `start`."""
    opening = None
    if end <= start:
        name = IDENTIFIER.match(data, start)
        position = skip_blanks(data, name.end() if name else start)
        if data[position:position + 1] != b"(":
            return []
        opening, end = position, len(data)
    stack, commas, position = [], {}, start
    while position < end:
        char = data[position:position + 1]
        after = skip_blanks(data, position)
        if after != position:
            position = after
            continue
        if char in (b'"', b"'"):
            position += 1
            while position < end and data[position:position + 1] != char:
                position += 2 if data[position:position + 1] == b"\\" else 1
        elif char in (b"(", b"[", b"{"):
            stack.append(position)
        elif char in (b")", b"]", b"}") and stack:
            matched = stack.pop()
            if matched == opening or (opening is None and position == end - 1 and char == b")"):
                return split(data, matched, position, commas.get(matched, []))
        elif char == b"," and stack:
            commas.setdefault(stack[-1], []).append(position)
        position += 1
    return []


def skip_blanks(data, position):
    """The next byte that is not white space, a comment or a line continuation."""
    while position < len(data):
        if data[position:position + 1].isspace():
            position += 1
        elif data.startswith((b"\\\n", b"\\\r\n"), position):
            position += 2
        elif data.startswith(b"/*", position):
            close = data.find(b"*/", position + 2)
            position = len(data) if close < 0 else close + 2
        elif data.startswith(b"//", position):
            close = data.find(b"\n", position)
            position = len(data) if close < 0 else close
        else:
            break
    return position


def split(data, opening, closing, commas):
    if not data[opening + 1:closing].strip():
        return []
    bounds = [opening, *commas, closing]
    return [(left + 1, right) for left, right in zip(bounds, bounds[1:])]


class Clang:
    def __init__(self, path=None, environ=None):
        environ = os.environ if environ is None else environ
        explicit = path or environ.get("PRISM_LIBCLANG")
        failures = []
        for name in [os.fspath(explicit)] if explicit else candidates():
            try:
                self.lib = load(name)
                break
            except (OSError, AttributeError) as error:
                failures.append(f"{name}: {error}")
        else:
            why = f" ({failures[0]})" if explicit else ""
            raise ClangUnavailable(f"libclang not loaded{why}; needs {NEEDS}")
        real = library_path(self.lib, name)
        with open(real, "rb") as stream:
            digest = hashlib.sha256(stream.read()).hexdigest()
        self.info = dict(path=real, sha256=digest,
                         version=self.text(self.lib.clang_getClangVersion()))
        self._found = []
        self._child = CHILD(lambda cursor, _parent, _data: self._collect(cursor))
        self._field = FIELD(lambda cursor, _data: self._collect(cursor))

    def _collect(self, cursor):
        self._found.append(Cursor.from_buffer_copy(cursor))
        return 1  # continue: recursion is this module's, not libclang's

    def text(self, string):
        value = self.lib.clang_getCString(string)
        result = os.fsdecode(value) if value else ""
        self.lib.clang_disposeString(string)
        return result

    def children(self, cursor):
        self._found = found = []
        self.lib.clang_visitChildren(cursor, self._child, None)
        return found

    def fields(self, record):
        self._found = found = []
        self.lib.clang_Type_visitFields(record, self._field, None)
        # An unnamed bit-field takes no initializer.
        return [field for field in found
                if self.spelling(field) or self.lib.clang_getFieldDeclBitWidth(field) < 0]

    def spelling(self, cursor):
        return self.text(self.lib.clang_getCursorSpelling(cursor))

    def place(self, location):
        """(file name or None, byte offset, line) in the source text: a macro argument's token
        where it is written, a macro body's token at the invocation."""
        file, line, column, offset = _P(), _U(), _U(), _U()
        self.lib.clang_getFileLocation(location, ct.byref(file), ct.byref(line),
                                       ct.byref(column), ct.byref(offset))
        name = self.text(self.lib.clang_getFileName(file)) if file.value else None
        return name, offset.value, line.value

    def extent(self, cursor):
        extent = self.lib.clang_getCursorExtent(cursor)
        return (self.place(self.lib.clang_getRangeStart(extent)),
                self.place(self.lib.clang_getRangeEnd(extent)))

    def type_of(self, cursor):
        return self.lib.clang_getCanonicalType(self.lib.clang_getCursorType(cursor))

    def parse(self, unit, repo, base):
        """The record of one unit. `repo` holds the file; a relative overlay is under `base`."""
        return Parse(self, unit, Path(repo), Path(base)).record()


class Parse:
    """One translation unit."""

    def __init__(self, clang, unit, repo, base):
        self.clang, self.lib, self.unit = clang, clang.lib, unit
        self.repo = os.path.realpath(repo)
        self.base = base
        self.paths, self.sources = {}, {}
        self.calls, self.stores, self.definitions, self.declarations = [], [], {}, {}
        self.macros, self.includes = [], []

    def relative(self, name):
        """Repository files by their relative path, everything else by its absolute one."""
        if name is None:
            return None
        if name not in self.paths:
            real = os.path.realpath(name)
            inside = real.startswith(self.repo + os.sep)
            self.paths[name] = Path(real[len(self.repo) + 1:]).as_posix() if inside else real
        return self.paths[name]

    def source(self, path):
        if path not in self.sources:
            try:
                self.sources[path] = Path(self.repo, path).read_bytes()
            except OSError:
                self.sources[path] = b""
        return self.sources[path]

    def arguments(self):
        unit = self.unit
        args = ["-x", "c", "-ferror-limit=0"]
        args += [f"-I{os.path.join(self.repo, directory)}"
                 for directory in unit.get("include_dirs", [])]
        if unit.get("overlay"):
            args.append(f"-I{(self.base / unit['overlay']).resolve()}")
        return args + [f"-D{define}" for define in unit.get("defines", [])]

    def record(self):
        args = [os.fsencode(arg) for arg in self.arguments()]
        main = os.path.join(self.repo, self.unit["file"])
        index = self.lib.clang_createIndex(0, 0)
        unit = _P()
        try:
            code = self.lib.clang_parseTranslationUnit2(
                index, os.fsencode(main), (ct.c_char_p * len(args))(*args), len(args), None, 0,
                PARSE_OPTIONS, ct.byref(unit))
            if code or not unit.value:
                raise RuntimeError(f"libclang could not parse {self.unit['file']} (error {code})")
            errors, diagnostics = self.diagnostics(unit)
            self.walk(unit)
            read = self.read_files(unit, main)
            return dict(unit=self.unit, errors=errors, diagnostics=diagnostics, read=read,
                        skipped=self.skipped(unit), includes=self.includes, macros=self.macros,
                        calls=self.calls, definitions=list(self.definitions.values()),
                        declarations={name: sorted(map(list, places)) for name, places
                                      in sorted(self.declarations.items())},
                        stores=self.stores)
        finally:
            if unit.value:
                self.lib.clang_disposeTranslationUnit(unit)
            self.lib.clang_disposeIndex(index)

    def diagnostics(self, unit):
        errors = []
        for number in range(self.lib.clang_getNumDiagnostics(unit)):
            diagnostic = self.lib.clang_getDiagnostic(unit, number)
            if self.lib.clang_getDiagnosticSeverity(diagnostic) >= 3:  # error, fatal
                file, _, line = self.clang.place(
                    self.lib.clang_getDiagnosticLocation(diagnostic))
                message = self.clang.text(self.lib.clang_getDiagnosticSpelling(diagnostic))
                errors.append(dict(file=self.relative(file), line=line, message=message))
            self.lib.clang_disposeDiagnostic(diagnostic)
        return len(errors), errors[:200]

    def read_files(self, unit, main):
        """{relative path: sha256} of the repository files that this run read."""
        names = [main]

        def visit(file, _stack, _length, _data):
            names.append(self.clang.text(self.lib.clang_getFileName(file)))

        callback = INCLUSIONS(visit)
        self.lib.clang_getInclusions(unit, callback, None)
        files = {self.relative(name) for name in names}
        return {path: hashlib.sha256(self.source(path)).hexdigest()
                for path in sorted(files) if not os.path.isabs(path)}

    def skipped(self, unit):
        """{file: [[start, end]]}: the lines that the preprocessor left out."""
        result = {}
        ranges = self.lib.clang_getAllSkippedRanges(unit)
        for number in range(ranges.contents.count):
            extent = ranges.contents.ranges[number]
            file, start, _ = self.clang.place(self.lib.clang_getRangeStart(extent))
            _, end, _ = self.clang.place(self.lib.clang_getRangeEnd(extent))
            path = self.relative(file)
            if path and not os.path.isabs(path):
                result.setdefault(path, []).append([start, end])
        self.lib.clang_disposeSourceRangeList(ranges)
        return {path: sorted(spans) for path, spans in sorted(result.items())}

    def walk(self, unit):
        stack = []
        for cursor in self.clang.children(self.lib.clang_getTranslationUnitCursor(unit)):
            location = self.lib.clang_getCursorLocation(cursor)
            if cursor.kind == MACRO_DEFINITION:
                continue
            if cursor.kind in (MACRO_EXPANSION, INCLUSION):
                self.preprocessing(cursor)
            elif not self.lib.clang_Location_isInSystemHeader(location):
                stack.append((cursor, False))
        stack.reverse()
        while stack:
            cursor, initialized = stack.pop()
            if cursor.kind == CALL:
                self.call(cursor)
            elif cursor.kind == BINARY:
                self.assignment(cursor)
            elif cursor.kind == FUNCTION_DECL:
                self.declaration(cursor)
            elif cursor.kind == COMPOUND_LITERAL:
                initialized = False
            elif cursor.kind == INIT_LIST and not initialized:
                self.initializer(self.clang.type_of(cursor), self.clang.children(cursor))
                initialized = True
            stack.extend((child, initialized)
                         for child in reversed(self.clang.children(cursor)))

    def preprocessing(self, cursor):
        (file, start, line), _ = self.clang.extent(cursor)
        path = self.relative(file)
        if path is None or os.path.isabs(path):
            return
        if cursor.kind == INCLUSION:
            opened = self.lib.clang_getIncludedFile(cursor)
            opened = self.clang.text(self.lib.clang_getFileName(opened)) if opened else None
            self.includes.append(dict(file=path, line=line, written=self.clang.spelling(cursor),
                                      opened=self.relative(opened)))
            return
        definition = None
        macro = self.lib.clang_getCursorReferenced(cursor)
        if not self.lib.clang_Cursor_isNull(macro):
            (name, _, at), _ = self.clang.extent(macro)
            if name:
                definition = dict(file=self.relative(name), line=at)
        self.macros.append(dict(file=path, offset=start, name=self.clang.spelling(cursor),
                                definition=definition))

    def function_place(self, cursor):
        """Where a function definition stands, or None."""
        name, offset, line = self.clang.place(self.lib.clang_getCursorLocation(cursor))
        (_, _, first), (_, _, last) = self.clang.extent(cursor)
        path = self.relative(name)
        if path is None:
            return None
        written = IDENTIFIER.match(self.source(path), offset)
        spelled = self.clang.spelling(cursor)
        return dict(name=spelled, source_name=os.fsdecode(written[0]) if written else spelled,
                    file=path, line=line, start_line=first, end_line=last,
                    linkage=self.linkage(cursor))

    def linkage(self, cursor):
        internal = self.lib.clang_getCursorLinkage(cursor) == INTERNAL_LINKAGE
        return "internal" if internal else "external"

    def declaration(self, cursor):
        name = self.clang.spelling(cursor)
        file, offset, _ = self.clang.place(self.lib.clang_getCursorLocation(cursor))
        if file is None:
            return
        self.declarations.setdefault(name, set()).add((self.relative(file), offset))
        if self.lib.clang_isCursorDefinition(cursor):
            place = self.function_place(cursor)
            if place:
                self.definitions[place["file"], place["line"], name] = place

    def function(self, declaration):
        """The identity of a function: its name, linkage and, when this run read it, definition."""
        definition = self.lib.clang_getCursorDefinition(declaration)
        place = None
        if not self.lib.clang_Cursor_isNull(definition) and definition.kind == FUNCTION_DECL:
            place = self.function_place(definition)
        return dict(kind="function", name=self.clang.spelling(declaration),
                    linkage=self.linkage(declaration), definition=place)

    def strip(self, cursor, address=False):
        """The expression below parentheses, casts and implicit conversions; with `address`,
        also below `&` and `*`, which do not change which function is named."""
        while cursor.kind in (PAREN, UNEXPOSED_EXPR, CSTYLE_CAST) or (
                address and cursor.kind == UNARY):
            inner = self.clang.children(cursor)
            if cursor.kind == CSTYLE_CAST:
                inner = [child for child in inner if child.kind != TYPE_REF][-1:]
            if len(inner) != 1:
                break
            if cursor.kind == UNARY and self.clang.type_of(cursor).kind not in (
                    POINTER, FUNCTION_PROTO, FUNCTION_NOPROTO):
                break
            cursor = inner[0]
        return cursor

    def named_function(self, expression):
        if expression.kind == DECL_REF:
            declaration = self.lib.clang_getCursorReferenced(expression)
            if declaration.kind == FUNCTION_DECL:
                return declaration
        return None

    def field_of(self, expression):
        """The field that `a.f`, `a->f` or `a->f[i]` names, or None."""
        if expression.kind == SUBSCRIPT:
            inner = self.clang.children(expression)
            expression = self.strip(inner[0]) if inner else expression
        if expression.kind != MEMBER_REF_EXPR:
            return None
        field = self.lib.clang_getCursorReferenced(expression)
        return None if self.lib.clang_Cursor_isNull(field) else field

    def record_of(self, field):
        parent = self.lib.clang_getCursorSemanticParent(field)
        file, _, line = self.clang.place(self.lib.clang_getCursorLocation(parent))
        name = self.clang.spelling(parent)
        anonymous = "(anonymous" in name or "(unnamed" in name
        return dict(file=self.relative(file), line=line, name="" if anonymous else name)

    def call(self, cursor):
        (file, start, _), (end_file, end, _) = self.clang.extent(cursor)
        path = self.relative(file)
        children = self.clang.children(cursor)
        if path is None or os.path.isabs(path) or not children:
            return
        end = end if end_file == file and end >= start else start
        callee = self.strip(children[0], address=True)
        declaration = self.named_function(callee)
        if declaration is not None:
            identity = self.function(declaration)
        else:
            field = self.field_of(callee)
            identity = dict(kind="pointer", record=None, field=None) if field is None else dict(
                kind="pointer", record=self.record_of(field), field=self.clang.spelling(field))
        written = call_arguments(self.source(path), start, end)
        origins = [self.origin(self.lib.clang_Cursor_getArgument(cursor, number), file, written)
                   for number in range(self.lib.clang_Cursor_getNumArguments(cursor))]
        self.calls.append(dict(file=path, start=start, end=end, callee=identity, args=origins))

    def origin(self, argument, file, written):
        """Which written argument the compiler's argument comes from; None when it is not one."""
        (first, start, _), (last, end, _) = self.clang.extent(self.strip(argument))
        if first != file or last != file:
            return None
        # An empty range is a call inside a macro argument: its start places it.
        return next((number for number, (left, right) in enumerate(written)
                     if left <= start <= end <= right and start < right), None)

    def function_pointer(self, kind):
        if kind.kind in (CONSTANT_ARRAY, INCOMPLETE_ARRAY):
            kind = self.lib.clang_getCanonicalType(self.lib.clang_getArrayElementType(kind))
        if kind.kind != POINTER:
            return False
        pointee = self.lib.clang_getCanonicalType(self.lib.clang_getPointeeType(kind))
        return pointee.kind in (FUNCTION_PROTO, FUNCTION_NOPROTO)

    def assignment(self, cursor):
        """`record.field = value`: only the operator `=` is a store."""
        if self.lib.clang_getCursorBinaryOperatorKind(cursor) != ASSIGN:
            return
        sides = self.clang.children(cursor)
        if len(sides) != 2:
            return
        field = self.field_of(self.strip(sides[0]))
        if field is not None and self.function_pointer(self.clang.type_of(field)):
            self.store(field, sides[1])

    def values(self, expression):
        """The functions that an expression can name; [None] for another value, [] for null."""
        expression = self.strip(expression, address=True)
        if expression.kind == CONDITIONAL:
            branches = self.clang.children(expression)[1:]
            return [value for branch in branches for value in self.values(branch)]
        declaration = self.named_function(expression)
        if declaration is not None:
            return [self.function(declaration)]
        if expression.kind == INTEGER:
            result = self.lib.clang_Cursor_Evaluate(expression)
            zero = result and self.lib.clang_EvalResult_getAsLongLong(result) == 0
            if result:
                self.lib.clang_EvalResult_dispose(result)
            if zero:
                return []
        return [None]

    def store(self, field, expression):
        _, (file, offset, line) = self.clang.extent(expression)
        record, name = self.record_of(field), self.clang.spelling(field)
        for value in self.values(expression):
            self.stores.append(dict(file=self.relative(file), line=line, record=record,
                                    field=name, value=value))

    def members(self, kind):
        """The subobjects of an aggregate type: (count or None if open, index -> (field, type))."""
        if kind.kind == RECORD:
            fields = self.clang.fields(kind)
            union = self.lib.clang_getTypeDeclaration(kind).kind == UNION_DECL
            count = min(1, len(fields)) if union else len(fields)
            return count, fields, lambda i: (fields[i], self.clang.type_of(fields[i]))
        if kind.kind in (CONSTANT_ARRAY, INCOMPLETE_ARRAY):
            element = self.lib.clang_getCanonicalType(self.lib.clang_getArrayElementType(kind))
            count = None if kind.kind == INCOMPLETE_ARRAY else self.lib.clang_getArraySize(kind)
            return count, [], lambda i: (None, element)
        return 0, [], None

    def initializer(self, kind, items, outer=None):
        """The stores of a brace list for a value of type `kind` (C11 6.7.9): designators,
        then the next subobject, with braces left out around inner aggregates. `outer` is
        the field that this list is the value of."""
        path = []  # one [members, index, field-or-None, type] for each level that is open
        for item in items:
            parts = self.clang.children(item) if item.kind == UNEXPOSED_EXPR else []
            if len(parts) > 1 and self.clang.type_of(item).kind == VOID:
                item, path = parts[-1], []
                for designator in parts[:-1]:
                    inner = path[-1][3] if path else kind
                    members = self.members(inner)
                    if members[2] is None:
                        return
                    path.append(self.level(members, self.designated(members, designator)))
            elif path:
                path[-1] = self.level(path[-1][0], path[-1][1] + 1)
                while path[-1][3] is None and len(path) > 1:
                    path.pop()
                    path[-1] = self.level(path[-1][0], path[-1][1] + 1)
            else:
                members = self.members(kind)
                if members[2] is None:
                    return
                path.append(self.level(members, 0))
            if not path or path[-1][3] is None:
                return
            while item.kind != INIT_LIST and self.elided(path[-1][3], item):
                members = self.members(path[-1][3])
                if not members[0] and members[0] is not None:
                    return
                path.append(self.level(members, 0))
            target = path[-1][3]
            field = next((level[2] for level in reversed(path) if level[2] is not None), outer)
            if item.kind == INIT_LIST:
                if self.members(target)[2] is not None:
                    self.initializer(target, self.clang.children(item), field)
                    continue
                inner = self.clang.children(item)
                if not inner:
                    continue
                item = inner[0]
            if field is not None and self.function_pointer(target) and target.kind == POINTER:
                self.store(field, item)

    def level(self, members, index):
        count, _, subobject = members
        if index is None or (count is not None and index >= count and index != 0):
            return [members, count, None, None]
        if count == 0:
            return [members, 0, None, None]
        field, kind = subobject(index)
        return [members, index, field, kind]

    def designated(self, members, designator):
        _, fields, _ = members
        if not fields:  # an array designator: the value of the index
            result = self.lib.clang_Cursor_Evaluate(designator)
            if not result:
                return None
            index = self.lib.clang_EvalResult_getAsLongLong(result)
            self.lib.clang_EvalResult_dispose(result)
            return index
        wanted = self.lib.clang_getCursorReferenced(designator)
        wanted = self.clang.place(self.lib.clang_getCursorLocation(wanted))
        return next((number for number, field in enumerate(fields)
                     if self.clang.place(self.lib.clang_getCursorLocation(field)) == wanted), None)

    def elided(self, target, item):
        """True when `item` initializes the first part of the aggregate `target`, not all of it."""
        if target.kind not in (RECORD, CONSTANT_ARRAY, INCOMPLETE_ARRAY):
            return False
        if target.kind == RECORD:
            return self.clang.type_of(item).kind != RECORD
        return self.strip(item).kind != STRING


def work(job):
    """The guarded worker: parse every unit and write one record per line."""
    clang = Clang(job["libclang"])
    with open(job["out"], "wb") as raw, gzip.GzipFile(filename="", mode="wb", fileobj=raw,
                                                      mtime=0) as packed:
        for unit in job["units"]:
            record = clang.parse(unit, job["repo"], job["base"])
            packed.write(json.dumps(record, separators=(",", ":")).encode("ascii") + b"\n")


def main(argv):
    try:
        work(json.loads(Path(argv[0]).read_bytes()))
    except (ClangUnavailable, RuntimeError, OSError) as error:
        print(error, file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
