"""Controller-only compiler oracle and base/candidate multiset checks at both scopes."""
import argparse
from collections import Counter
from pathlib import Path
import json
import subprocess

from check_witnesses import HERE, inventory, read, require, source


def clang(guard, path, dest, cases):
    cmd = [guard, '8', 'clang++', '-std=gnu++20', '-fsyntax-only', '-Wunused-variable', '-Xclang']
    with dest.with_suffix('.ast').open('xb') as out:
        result = subprocess.run([*cmd, '-ast-dump', path], check=True, stdout=out, stderr=subprocess.PIPE)
    require('TranslationUnitDecl' in dest.with_suffix('.ast').read_text(), f'no AST {path}')
    dest.with_suffix('.warnings').write_bytes(result.stderr)
    tree = json.loads(subprocess.check_output([*cmd, '-ast-dump=json', path], stderr=subprocess.DEVNULL))
    found = {}
    stack = [tree]
    while stack:
        n = stack.pop()
        loc = n.get('loc', {})
        if n.get('kind') in ('FunctionDecl', 'VarDecl') and 'offset' in loc:
            found[loc['offset']] = (n['name'], n['kind'], n.get('init'))
        stack.extend(n.get('inner', []))
    for start, name, case, kind in cases:
        node = found.get(start)
        # Clang prints a VLA cast bound as a type string and can omit its
        # nested declarations even from JSON. Require a diagnostic at n itself.
        if case == 'W02' and node is None:
            require(f"{path}:23:60: warning: unused variable 'n'" in result.stderr.decode()
                    and start == 850 and kind == 'VarDecl', 'missing W02 variable evidence')
        else:
            require(node and node[:2] == (name, kind) and (kind != 'VarDecl' or node[2]),
                    f'{case} {start} expected {name} {kind}, found {node}')
        print(case, path.name, start, name, kind)


def spans(guard, probe, scope, path, log):
    with log.open('xb') as out:
        subprocess.run([guard, '8', probe, *scope, path], stdout=out, check=True)
    return Counter(log.read_text().splitlines())


def verify(guard, folder, probes):
    inventory()
    folder.mkdir()
    gains = read('additions.json')
    rows = {**gains, **read('controls.json')}
    verdicts = read('verdicts.json')
    frames = read('witness-owners.json')
    errors = []
    files = {f:source(f) for f in frames}
    if probes:
        files.update({'c/builtin':HERE.parent/'s6/builtin.c','cpp/negatives':HERE.parent/'s6/negatives.cpp',
                      'cpp/w31_reference_to_array':HERE.parents[1]/'fixtures/dfg_xread/cpp/w31_reference_to_array.cpp'})
    for fixture,path in sorted(files.items()):
        src = path.read_bytes()
        label = fixture.replace('/', '-')
        cases = [(int(i.split('@')[1]), token, *verdicts[i]) for i,(token,_) in rows.items()
                 if i.split('@')[0] == fixture]
        if not probes:
            try:
                clang(guard, path, folder/label, cases)
            except (subprocess.CalledProcessError, ValueError) as error:
                errors.append(str(error))
            continue
        for mode,scope in [('functions', []), ('root', ['--root'])]:
            try:
                old,new = [spans(guard, probe, scope, path, folder/f'{label}.{mode}.{side}')
                           for side,probe in zip(['base','candidate'], probes)]
                wanted = Counter()
                for start, token, case, _ in cases:
                    line = 1 + src[:start].count(b'\n')
                    row = f'{line}\t{start}\t{start+len(token)}\t"{token}"\t"{token}"'
                    require(not old[row], f'{case} already present on S6: {row}')
                    if case.startswith('W'):
                        owners = frames[fixture]['owners']
                        ranges = owners[:1] if scope else owners[1:]
                        count = sum(int(lo) <= start < int(hi) for lo,hi in
                                    (o.split('..') for o in ranges))
                        require(count > 0, f'no owner for {case}')
                        wanted[row] += count
                if fixture == 'cpp/imports':
                    require(old['23\t831\t833\t"pa"\t"pa"'] == 1, 'P-3 failed: I06 missing or duplicated')
                if fixture == 'cpp/w31_reference_to_array':
                    require(old['3\t43\t44\t"r"\t"r"'] == 1, 'W31 missing or duplicated')
                require(old+wanted == new, f'wanted {wanted}, added {new-old}, lost {old-new}')
                print(fixture, mode, len(list(old.elements())), dict(wanted))
            except (subprocess.CalledProcessError, ValueError) as error:
                errors.append(f'{fixture} {mode}: {error}')
    require(not errors, '\n'.join(errors))
    print('verified', len(files), 'files', 'at both scopes' if probes else 'with Clang')


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('guard', type=Path)
    p.add_argument('out', type=Path)
    p.add_argument('--probes', nargs=2, type=Path, metavar=('BASE','CANDIDATE'))
    args = p.parse_args()
    verify(args.guard, args.out, args.probes)
