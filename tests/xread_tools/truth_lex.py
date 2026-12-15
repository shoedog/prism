"""Lexer helpers of the truth labeller (truth.py): comment, literal and directive ranges, identifier tokens, and the
lexical fallback for tokens clang's JSON dump does not expose."""
import re

KEYWORDS = set('''auto break case char const continue default do double else enum extern float for goto if inline int long register
return short signed sizeof static struct switch typedef union unsigned void volatile while _Bool _Complex _Generic _Alignof _Alignas
_Atomic _Noreturn _Static_assert _Thread_local typeof __typeof__ bool class namespace new delete this template typename using virtual
public private protected throw try catch operator decltype nullptr true false constexpr explicit friend mutable noexcept static_cast
dynamic_cast reinterpret_cast const_cast typeid alignof alignas wchar_t char8_t char16_t char32_t concept requires co_await co_yield
co_return final override'''.split())


# ---------------------------------------------------------------- lexer: literals, comments, directives

def lex_ranges(src: bytes, java=False):
    """Byte ranges of comments, string/char literals (text blocks, raw strings) and preprocessor directive lines.
    Returns a sorted list of (start, end, kind)."""
    out = []
    n = len(src)
    i = 0
    line_start = True
    while i < n:
        c = src[i:i + 1]
        if c == b'\n':
            line_start = True
            i += 1
            continue
        if c in b' \t\r':
            i += 1
            continue
        if line_start and c == b'#' and not java:
            j = i
            while j < n:
                if src[j:j + 1] == b'\n' and src[j - 1:j] != b'\\':
                    break
                j += 1
            out.append((i, j, 'directive'))
            i = j
            continue
        line_start = False
        two = src[i:i + 2]
        if two == b'//':
            j = src.find(b'\n', i)
            j = n if j < 0 else j
            out.append((i, j, 'comment'))
            i = j
            continue
        if two == b'/*':
            j = src.find(b'*/', i + 2)
            j = n if j < 0 else j + 2
            out.append((i, j, 'comment'))
            i = j
            continue
        if java and src[i:i + 3] == b'"""':
            j = src.find(b'"""', i + 3)
            while j > 0 and src[j - 1:j] == b'\\':
                j = src.find(b'"""', j + 1)
            j = n if j < 0 else j + 3
            out.append((i, j, 'literal'))
            i = j
            continue
        if c == b'"' or c == b"'":
            # C++ digit separator: 1'000
            if c == b"'" and i > 0 and (src[i - 1:i].isalnum()) and re.match(rb'[0-9A-Fa-f_]', src[i + 1:i + 2] or b' '):
                k = i - 1
                while k >= 0 and (src[k:k + 1].isalnum() or src[k:k + 1] == b'_' or src[k:k + 1] == b"'"):
                    k -= 1
                if src[k + 1:k + 2].isdigit():
                    i += 1
                    continue
            raw = (not java and c == b'"' and i > 0 and src[i - 1:i] == b'R' and not (i > 1 and (src[i - 2:i - 1].isalnum() and src[i - 2:i - 1] not in b'uUL8')))
            if raw:
                m = re.match(rb'"([^()\\ \t\n]{0,16})\(', src[i:])
                if m:
                    close = b')' + m.group(1) + b'"'
                    j = src.find(close, i + m.end())
                    j = n if j < 0 else j + len(close)
                    out.append((i - 1, j, 'literal'))
                    i = j
                    continue
            j = i + 1
            while j < n and src[j:j + 1] != c and src[j:j + 1] != b'\n':
                j += 2 if src[j:j + 1] == b'\\' else 1
            j = min(n, j + 1)
            out.append((i, j, 'literal'))
            i = j
            continue
        i += 1
    return out


def lex_kind(ranges, start, end):
    for s, e, k in ranges:
        if s <= start and end <= e:
            return k
    return None


def tokens(src: bytes, ranges):
    """Identifier tokens (start, end, text) outside comments, literals and directives."""
    out = []
    ucn = rb'(?:\\u[0-9a-fA-F]{4}|\\U[0-9a-fA-F]{8})'
    pattern = rb'(?:' + ucn + rb'|[A-Za-z_$\x80-\xff])(?:' + ucn + rb'|[A-Za-z0-9_$\x80-\xff])*'
    for m in re.finditer(pattern, src):
        if lex_kind(ranges, m.start(), m.end()) is None:
            out.append((m.start(), m.end(), identifier_name(m.group())))
    return out


def identifier_name(spelling):
    """Clang names decode UCNs; offsets and token lengths remain source bytes."""
    return re.sub(r'\\u([0-9a-fA-F]{4})|\\U([0-9a-fA-F]{8})',
                  lambda m: chr(int(m.group(1) or m.group(2), 16)), spelling.decode(errors='replace'))


def lexical_token(src, s, e, text, var_names, array_bound=True):
    d = {'start': s, 'end': e, 'text': text, 'label': 'NONVAR', 'role': 'decl-internal', 'basis': 'lexical:unmatched-token'}
    if text not in var_names:
        d['role'] = 'other-name'
        return d
    # K&R identifier list `int f(a, b)` (no types inside the parentheses, nothing after them): the function's own parameters
    ls = src.rfind(b'\n', 0, s) + 1
    le = src.find(b'\n', e)
    header = src[ls:le if le >= 0 else len(src)].split(b'//')[0]
    if re.match(rb'^[A-Za-z_][\w \t\*]*\b[A-Za-z_]\w*\s*\(\s*[A-Za-z_]\w*(\s*,\s*[A-Za-z_]\w*)*\s*\)\s*$', header) and ls < s and src[ls:s].count(b'(') == 1:
        d.update(role='param-name', basis='lexical:knr-identifier-list')
        return d
    before = src[max(0, s - 200):s]
    after = src[e:e + 40]
    # typeof(...) / decltype(...) operand
    m = None
    for m in re.finditer(rb'(typeof|__typeof__|typeof_unqual|decltype)\s*\(', before):
        pass
    if m is not None:
        depth = 1
        k = m.end()
        tail = before[k:]
        depth += tail.count(b'(') - tail.count(b')')
        if depth > 0:
            word = 'decltype' if m.group(1) == b'decltype' else 'typeof'
            if word == 'typeof':
                return dict(d, label='UNKNOWN', role='typeof-evidence', basis='lexical:unresolved-typeof')
            write = re.match(rb'\s*(\+\+|--|=[^=]|[+\-*/%&|^]=)', after) or re.search(rb'(\+\+|--)\s*$', before[m.end():])
            d.update(label='UNEVAL', role='uneval-operand', basis=f'lexical:{word}', uneval=word, inner='WRITE' if write else 'READ')
            return d
    if not array_bound:
        return d
    # An unclassified, lexically assumed bound is a guess, never an AST leaf.
    line = src[src.rfind(b'\n', 0, s) + 1:s]
    opens = line.count(b'[') - line.count(b']')
    if opens > 0 and re.search(rb'[A-Za-z_][A-Za-z0-9_]*\s*\[', line):
        write = re.match(rb'\s*(\+\+|--|=[^=]|[+\-*/%&|^]=)', after) or re.search(rb'(\+\+|--)\s*$', line)
        d.update(label='WRITE' if write else 'READ', role='vla-bound-lexical', basis='lexical:array-bound')
        return d
    # `(*pa)[o]` style: bound after a closing paren
    if re.search(rb'\)\s*\[[^\]]*$', line):
        write = re.match(rb'\s*(\+\+|--)', after) or re.search(rb'(\+\+|--)\s*$', line)
        d.update(label='WRITE' if write else 'READ', role='vla-bound-lexical', basis='lexical:array-bound')
        return d
    return d
