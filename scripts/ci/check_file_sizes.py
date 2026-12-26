#!/usr/bin/env python3
"""CI check of the file-size ceiling (AGENTS.md; sizes as scripts/file_size.py weighs them).

Usage, from the repository root: check_file_sizes.py EVENT BEFORE
  pull_request: the list is compared with the one in HEAD^1, the base of the merge CI checks out.
  any other event: compared with BEFORE, the tip before a push; sizes only for a new branch.
Exit 0: fine. 1: a file or the list breaks a rule. 2: the base to compare with is missing.
"""

import math
import os
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from file_size import CEILING, weigh  # noqa: E402

LIST = 'scripts/ci/file-size-ceilings.txt'
SUFFIXES = ('.rs', '.py', '.sh', '.js', '.mjs', '.cjs', '.ts')
SPLIT = 'Split the file along a responsibility in a move-only PR.'


def git(*args):
    """The output of a git command, or None when it fails."""
    done = subprocess.run(['git', *args], capture_output=True)
    return done.stdout.decode('utf-8', 'surrogateescape') if done.returncode == 0 else None


def checked(path):
    parts = path.split('/')
    return (path.endswith(SUFFIXES) and parts[0] not in ('vendor', 'docs')
            and 'fixtures' not in parts[:-1])


def parse(text):
    """The `<ceiling> <path>` lines of a list, as {path: ceiling}."""
    entries = {}
    for line in text.splitlines():
        if line.strip() and not line.startswith('#'):
            ceiling, path = line.split(None, 1)
            entries[path] = int(ceiling)
    return entries


def find_base(event, before):
    """The commit whose list this one is compared with; None for the first push of a branch."""
    if event == 'pull_request':
        if git('rev-parse', '--verify', '--quiet', 'HEAD^2') is None:
            print('::error::HEAD^2 is missing: check out the merge of the pull request, depth 2.')
            sys.exit(2)
        return 'HEAD^1'
    if before == '0' * 40:
        return None
    if git('cat-file', '-e', before + '^{commit}') is None:
        if git('fetch', '--quiet', '--depth=1', 'origin', before) is None:
            print(f'::error::the tip before this push, {before}, cannot be fetched')
            sys.exit(2)
    return before


def regular_files():
    """The tracked paths that are files themselves, not links."""
    for entry in git('ls-files', '-s', '-z').split('\0'):
        path = entry.partition('\t')[2]
        if entry.startswith('100') and os.path.isfile(path) and not os.path.islink(path):
            yield path


def compare(ceilings, sizes, base):
    """What the list may not do, against the list in `base`."""
    if git('ls-tree', '--name-only', base, '--', LIST):
        old = parse(git('show', f'{base}:{LIST}'))
        for path, ceiling in sorted(ceilings.items()):
            size = f'{sizes.get(path, 0):.1f} weighted lines'
            if path not in old:
                yield f'{path}: new entry with ceiling {ceiling} ({size}). {SPLIT}'
            elif ceiling > old[path]:
                yield (f'{path}: ceiling raised from {old[path]} to {ceiling} ({size}). '
                       f'Keep {old[path]}. {SPLIT}')
        return
    # The base has no list yet: only files already over the ceiling there may enter it.
    # To be removed by the change after the one that adds the list (#1246).
    for path, ceiling in sorted(ceilings.items()):
        text = git('show', f'{base}:{path}')
        size = 0 if text is None else weigh(text)[3]
        if size > CEILING and ceiling > math.ceil((size + 50) / 10) * 10:
            yield f'{path}: ceiling {ceiling} is above {size:.1f} weighted lines plus 50, rounded up to 10.'
        elif size <= CEILING:
            yield (f'{path}: listed with ceiling {ceiling} ({sizes.get(path, 0):.1f} weighted '
                   f'lines), but it was not over {CEILING} in the base. {SPLIT}')


def main(argv):
    event, before = argv
    base = find_base(event, before)
    sizes = {}
    tracked = set(regular_files())
    if LIST not in tracked:
        print(f'::error::{LIST} is missing or not a regular file')
        return 1
    for path in tracked:
        if checked(path):
            with open(path, encoding='utf-8', errors='replace') as handle:
                sizes[path] = weigh(handle.read())[3]
    with open(LIST, encoding='utf-8') as handle:
        ceilings = parse(handle.read())

    problems = []
    for path, size in sorted(sizes.items()):
        if path not in ceilings and size > CEILING:
            problems.append(f'{path}: {size:.1f} weighted lines, ceiling {CEILING}. {SPLIT}')
    for path, ceiling in sorted(ceilings.items()):
        if path not in sizes:
            problems.append(f'{path}: listed with ceiling {ceiling}, but there is no such '
                            f'checked file: remove the line from {LIST}.')
        elif sizes[path] > ceiling:
            problems.append(f'{path}: {sizes[path]:.1f} weighted lines, ceiling {ceiling}. {SPLIT}')
    if base is None:
        print('sizes only: a new branch, the list is not compared')
    else:
        print(f'list compared with {git("rev-parse", base).strip()}')
        problems.extend(compare(ceilings, sizes, base))

    for problem in problems:
        print(f'::error::{problem}')
    print(f'{len(sizes)} files, {len(ceilings)} listed, {len(problems)} problems')
    return 1 if problems else 0


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
