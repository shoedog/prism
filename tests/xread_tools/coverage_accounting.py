"""Clang file-level activity, compile-closure custody and parser/labeller strata."""
import ast
from collections import defaultdict
import hashlib
import os
from pathlib import Path
import re


def active_lines(output, source, cwd):
    """Unique original line numbers with nonblank preprocessed text, not occurrences.

    Default -E removes comments/directives. Blank padding and entered-but-inactive
    headers earn no credit. Macro expansion can collapse lines; S0e still maps bytes.
    """
    current, number, result = None, 0, set()
    total = len(source.read_bytes().splitlines())
    for line in output.splitlines():
        marker = re.match(r'^#\s+(\d+)\s+("(?:[^"\\]|\\.)*")', line)
        if marker:
            number = int(marker[1])
            name = ast.literal_eval(marker[2])
            current = (Path(cwd) / name).resolve() if not name.startswith('<') else None
        else:
            if current == source.resolve() and line.strip() and 1 <= number <= total:
                result.add(number)
            number += 1
    return sorted(result)


def include_closure(diagnostics, target, cwd):
    paths = {target.resolve()}
    for line in diagnostics.splitlines():
        match = re.match(r'^\.+ (.+?)(?: \(framework directory\))?$', line)
        if match:
            paths.add(Path(os.path.abspath(Path(cwd) / match[1])))
    return {str(p): hashlib.sha256(p.read_bytes()).hexdigest() for p in sorted(paths)}


def strata(files, rows):
    groups = defaultdict(list)
    for f, row in zip(files, rows):
        groups[(Path(f['path']).suffix, f['language'], f['labeller_language'])].append(row)
    return [dict(suffix=suffix, parser_language=parser, labeller_language=labeller,
                 clean=sum(r['status'] == 'clean' for r in group), total=len(group),
                 compile_clean_upper_bound=sum(r.get('compile_clean', False) for r in group),
                 active_lines=sum(r['active_lines'] or 0 for r in group), total_lines=sum(r['total_lines'] for r in group),
                 activity_measured_files=sum(r['active_lines'] is not None for r in group),
                 measured_total_lines=sum(r['total_lines'] for r in group if r['active_lines'] is not None))
            for (suffix, parser, labeller), group in sorted(groups.items())]


def verify_coverage(lane, receipt):
    if receipt['manifest'] != lane['sha256'] or [r['path'] for r in receipt['files']] != [f['path'] for f in lane['files']]:
        raise ValueError('coverage identity mismatch')
    for row in receipt['files']:
        for attempt in row.get('attempts', []):
            for path, expected in attempt['include_closure'].items():
                p = Path(path)
                if not p.is_file() or hashlib.sha256(p.read_bytes()).hexdigest() != expected:
                    raise ValueError(f'include closure hash mismatch: {path}')
