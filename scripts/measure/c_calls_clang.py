"""The C oracle's ctypes binding to the distribution's libclang: only what `c_calls_parse` uses."""

from __future__ import annotations

import ctypes as ct
import ctypes.util
import glob
import hashlib
import os
import re

MINIMUM = 17  # clang_getCursorBinaryOperatorKind, which tells `=` from the other operators.
NEEDS = (f"libclang {MINIMUM} or newer: pass --libclang FILE, set PRISM_LIBCLANG, "
         "or install your distribution's libclang package")

# CXCursorKind
UNION_DECL, FUNCTION_DECL, TYPE_REF, MEMBER_REF = 3, 8, 43, 47
UNEXPOSED_EXPR, DECL_REF, MEMBER_REF_EXPR, CALL = 100, 101, 102, 103
INTEGER, STRING, PAREN, UNARY, SUBSCRIPT, BINARY = 106, 109, 111, 112, 113, 114
CONDITIONAL, CSTYLE_CAST, COMPOUND_LITERAL, INIT_LIST = 116, 117, 118, 119
MACRO_DEFINITION, MACRO_EXPANSION, INCLUSION = 501, 502, 503
ASM_LABEL = 407  # CXCursor_AsmLabelAttr
# CXTypeKind
VOID, POINTER, RECORD, FUNCTION_NOPROTO, FUNCTION_PROTO = 2, 101, 105, 110, 111
CONSTANT_ARRAY, INCOMPLETE_ARRAY = 112, 114
INTERNAL_LINKAGE = 2
EXTERN = 2  # CX_SC_Extern
TERSE_OUTPUT = 17  # CXPrintingPolicy_TerseOutput
ASSIGN = 22  # CXBinaryOperator_Assign
PARSE_OPTIONS = 0x01 | 0x200  # DetailedPreprocessingRecord | KeepGoing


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
    "clang_Cursor_getStorageClass": (_I, [Cursor]),
    "clang_Cursor_isFunctionInlined": (_U, [Cursor]),
    "clang_Cursor_hasAttrs": (_U, [Cursor]),
    "clang_getCursorPrintingPolicy": (_P, [Cursor]),
    "clang_PrintingPolicy_setProperty": (None, [_P, _I, _U]),
    "clang_getCursorPrettyPrinted": (CXString, [Cursor, _P]),
    "clang_PrintingPolicy_dispose": (None, [_P]),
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

    def declaration_text(self, cursor):
        policy = self.lib.clang_getCursorPrintingPolicy(cursor)
        try:
            self.lib.clang_PrintingPolicy_setProperty(policy, TERSE_OUTPUT, 1)
            return self.text(self.lib.clang_getCursorPrettyPrinted(cursor, policy))
        finally:
            self.lib.clang_PrintingPolicy_dispose(policy)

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
