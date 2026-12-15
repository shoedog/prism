#!/usr/bin/env python3
"""Truth labeller for the #818 X-READ position rows (layer 1).

Labels every variable occurrence of a C, C++ or Java fixture with a TRUTH label that says what the LANGUAGE does at that
token, independently of Prism and of the contract:

    WRITE    the token's variable is stored to here (initialised declarator name, assignment or update target, partial store)
    READ     the variable's value is read here
    ESCAPE   a later or indirect write becomes possible (address taken, bound to a non-const reference, passed to a
             non-const reference parameter, by-reference capture, non-const method or functor object)
    UNEVAL   the token sits in an unevaluated operand (sizeof, alignof, noexcept, typeid, decltype/typeof, _Generic controlling
             expression); `inner` records what the label would be if it were evaluated
    NONVAR   not a variable occurrence: literal or comment content, function or enumerator names, member names, type tokens,
             prototype parameter names, a declaration with no initialiser, a function parameter

Each occurrence also carries a ROLE (its position class, used as the policy lookup key) and a BASIS:
    clang:<rule>    C/C++, from `clang -Xclang -ast-dump=json` (offsets are bytes of the file)
    lexical:<rule>  C/C++ tokens clang's JSON dump does not expose (VLA bounds, typeof/decltype operands, declarator-internal names)
    java-rule:<rule> Java, from the syntactic rule (javac's effectively-final rule makes every local write syntactic; Java has no
                    unevaluated operand and no address-of): see truth_java.rs
    literal|comment|directive  from the lexer (every language)

The policy (what a fix must do with a label) is NOT here; see policy.json.

Library: `label_file(path, java_bin=None)` -> list of occurrence dicts; `lookup(occs, start, end)` -> the occurrences for a token range.
CLI:     truth.py FILE [--java-bin PATH]  prints one JSON object per occurrence.
"""
import json
import re
import subprocess
import sys
from pathlib import Path

from truth_clang import CClassifier, clang_ast
from truth_hidden import merge_hidden, ordinary_brackets, recover_hidden
from truth_lex import KEYWORDS, lex_kind, lex_ranges, lexical_token, tokens

def label_c(path, dialect=None):
    src = Path(path).read_bytes()
    cl = CClassifier(src, path, dialect=dialect)
    chunks = clang_ast(path, dialect=dialect)
    brackets, nonbounds = ordinary_brackets(src, chunks)
    cl.run(chunks)
    ranges = lex_ranges(src)
    occs = dedupe(cl.occs, ranges)
    occs = dedupe(merge_hidden(occs, recover_hidden(src, path, chunks, occs, dialect=dialect)), ranges)
    if getattr(chunks, 'reduced_requires', False):
        from truth_requires import recover_requirements
        occs = dedupe(merge_hidden(occs, recover_requirements(src, path, chunks, dialect=dialect)), ranges)
    covered = {(o['start'], o['end']) for o in occs}
    # a second pass with every `#ifdef`/`#ifndef`/`#if defined` name defined labels the branches the first pass skipped
    names = sorted(set(re.findall(rb'#\s*(?:ifdef|ifndef|elif\s+defined\s*\(?|if\s+defined\s*\(?)\s*([A-Za-z_][A-Za-z0-9_]*)', src)))
    if names:
        cl2 = CClassifier(src, path, dialect=dialect)
        defines = [n.decode() for n in names]
        chunks2 = clang_ast(path, defines, dialect)
        _, nonbounds2 = ordinary_brackets(src, chunks2)
        nonbounds |= nonbounds2
        cl2.run(chunks2, defines)
        cl2.occs = merge_hidden(cl2.occs, recover_hidden(src, path, chunks2, cl2.occs, defines, dialect=dialect))
        if getattr(chunks2, 'reduced_requires', False):
            from truth_requires import recover_requirements
            cl2.occs = merge_hidden(cl2.occs, recover_requirements(src, path, chunks2, defines, dialect))
        for o in dedupe(cl2.occs, ranges):
            if (o['start'], o['end']) not in covered:
                o['basis'] += '+D' + ','.join(n.decode() for n in names)
                occs.append(o)
        cl.var_names |= cl2.var_names
        covered = {(o['start'], o['end']) for o in occs}
    # lexical fallback: identifier tokens clang's JSON did not expose
    for s, e, text in tokens(src, ranges):
        if (s, e) in covered or text in KEYWORDS:
            continue
        if any(o['start'] <= s and e <= o['end'] and o['label'] != 'NONVAR' for o in occs):
            continue
        enclosing = [b for b, t in brackets if b < s and e <= t]
        ordinary = enclosing and max(enclosing) in nonbounds
        occs.append(lexical_token(src, s, e, text, cl.var_names, array_bound=not ordinary))
    for s, e, k in ranges:
        if k in ('literal', 'comment', 'directive'):
            occs.append({'start': s, 'end': e, 'text': src[s:e].decode(errors='replace')[:40], 'label': 'NONVAR', 'role': k, 'basis': k, 'range_only': True})
    occs.sort(key=lambda o: (o['start'], o['end']))
    add_lines(occs, src)
    return occs


def dedupe(occs, ranges):
    """One entry per (start, end, label, role). Occurrences from a dependent (uninstantiated) template body lose to an
    instantiated one at the same bytes; occurrences spelled in a directive are dropped."""
    by = {}
    for o in occs:
        if lex_kind(ranges, o['start'], o['end']) in ('directive', 'comment'):
            continue
        by.setdefault((o['start'], o['end']), []).append(o)
    out = []
    for key, group in by.items():
        nondep = [o for o in group if not o.get('dependent')]
        group = nondep or group
        seen = set()
        for o in group:
            k = (o['label'], o['role'])
            if k in seen:
                continue
            seen.add(k)
            out.append(o)
    # variable-vs-NONVAR at the same range: a declaration beats the member/callee NONVAR
    return out


def add_lines(occs, src):
    starts = [0] + [m.end() for m in re.finditer(rb'\n', src)]
    import bisect
    for o in occs:
        o['line'] = bisect.bisect_right(starts, o['start'])


def lookup(occs, start, end):
    """Occurrences for the token [start, end): exact range first, then literal/comment content containing it, then overlaps."""
    exact = [o for o in occs if o['start'] == start and o['end'] == end and not o.get('range_only')]
    if exact:
        return exact
    inside = [o for o in occs if o.get('range_only') and o['start'] <= start and end <= o['end']]
    if inside:
        return inside
    return [o for o in occs if o['start'] < end and start < o['end'] and not o.get('range_only') and o['label'] != 'NONVAR'] or []

# ---------------------------------------------------------------- Java

def label_java(path, java_bin):
    if not java_bin:
        raise ValueError('Java labels need --java-bin (the compiled truth_java.rs)')
    out = subprocess.run([java_bin, path], text=True, capture_output=True)
    if out.returncode:
        raise ValueError(f'truth_java failed on {path}: {out.stderr.strip()}')
    occs = [json.loads(l) for l in out.stdout.splitlines() if l.strip()]
    src = Path(path).read_bytes()
    add_lines(occs, src)
    occs.sort(key=lambda o: (o['start'], o['end']))
    return occs


def label_file(path, java_bin=None, *, dialect=None):
    path = str(path)
    if path.endswith('.java'):
        return label_java(path, java_bin)
    return label_c(path, dialect)


def main(argv):
    java_bin = None
    args = [a for a in argv[1:]]
    if '--java-bin' in args:
        i = args.index('--java-bin')
        java_bin = args[i + 1]
        del args[i:i + 2]
    for path in args:
        for o in label_file(path, java_bin):
            print(json.dumps(o, sort_keys=True))


if __name__ == '__main__':
    main(sys.argv)
