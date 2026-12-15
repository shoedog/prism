"""Small lexical Rust test-body extractor; ignores helpers after a closing brace."""
import re

TEST = re.compile(r'#\[(?:\w+::)*test(?:\([^\]]*\))?\]'
                  r'(?:\s|//[^\n]*(?:\n|$)|/\*.*?\*/|#\[[^\]]*\])*'
                  r'(?:async\s+)?fn\s+(\w+)', re.S)


def rust_tests(text):
    for match in TEST.finditer(text):
        start = text.index('{', match.end())
        pos, depth = start, 0
        while pos < len(text):
            if text.startswith('//', pos):
                end = text.find('\n', pos)
                pos = len(text) if end < 0 else end + 1
                continue
            if text.startswith('/*', pos):
                pos, nested = pos + 2, 1
                while nested and pos < len(text):
                    if text.startswith('/*', pos):
                        nested += 1
                        pos += 2
                    elif text.startswith('*/', pos):
                        nested -= 1
                        pos += 2
                    else:
                        pos += 1
                continue
            raw = re.match(r'(?:br|r)(#*)"', text[pos:])
            if raw:
                end = text.index('"' + raw[1], pos + raw.end())
                pos = end + 1 + len(raw[1])
                continue
            if text[pos] == '"':
                pos += 1
                while pos < len(text) and text[pos] != '"':
                    pos += 2 if text[pos] == '\\' else 1
                pos += 1
                continue
            char = re.match(r"'(?:\\.|[^'\\\n])'", text[pos:])
            if char:
                pos += char.end()
                continue
            if text[pos] == '{':
                depth += 1
            elif text[pos] == '}':
                depth -= 1
                if depth == 0:
                    yield match[1], text.count('\n', 0, match.start()) + 1, text[match.start():pos+1]
                    break
            pos += 1
        else:
            raise ValueError(f'unclosed test body: {match[1]}')
