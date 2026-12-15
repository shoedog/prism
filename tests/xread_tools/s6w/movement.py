"""Collect the entire historical S6 run before the controller folds any expectation."""
import argparse
from collections import Counter
from hashlib import sha256
import json
from pathlib import Path
import re
import subprocess
import sys

if not __package__:
    sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from s6 import check_witnesses as historical
from s6w.check_selection import check as selection
from s6w.check_witnesses import HERE, check, inventory, read, require

MOVED = {'cpp/builtin@6799', 'cpp/imports@850', 'cpp/imports@1168', 'cpp/imports@1176'}
HISTORICAL_KEYS = 'f4174da6819b3e2876f1c830ed9fc6318e1a690fae6cfbce1fe114b1a06aebe7'


def failures(raw):
    return set(re.findall(r'^    [\w:]+::(xread_s6_\w+)$', raw, re.M))


def inspect(run):
    check(run, candidate=True)
    inspect_history(run)


def inspect_history(run):
    for name in ['prior-lib', 'prior-ast']:
        selection(run/(name+'.txt'), name)
    lib = (run/'prior-lib.txt').read_text()
    ast = (run/'prior-ast.txt').read_text()
    require(failures(lib) == {'xread_s6_unproved_direct_init_refuses_whole_statement',
                              'xread_s6_refusal_trace'}, 'unexpected lib movement')
    require(failures(ast) == {'xread_s6_controls','xread_s6_additions'}, 'unexpected AST movement')
    require('direct-init-unproved:other' in lib and '[&]{int (n)(x);}();' in lib,
            'missing proof and trace movement')
    keys = historical.inventory(include_unmarked=True)
    require(sha256(json.dumps(sorted(keys)).encode()).hexdigest() == HISTORICAL_KEYS,
            'historical S6 keys changed')
    rows = historical.observations(ast)  # rejects duplicates before comparing sets
    require(rows.keys() == keys.keys(), 'historical S6 observation inventory changed')
    expected = {(i,r,o) for (_,i,r,o),state in inventory().items() if i in MOVED and state=='gain'}
    bad = {k for k,row in rows.items() if row['ok'] is not True}
    require(bad == expected == {k for k in keys if k[0] in MOVED}
            and all(rows[k]['ok'] is False and rows[k]['valid'] is True
                    and rows[k]['gains']==rows[k]['exact']==1 for k in bad),
            'S6 changed beyond C31 and I07–I09')
    projected = dict(keys)
    projected.update(dict.fromkeys(expected, 'gain'))
    historical.full_observations(ast, projected, read('../s6/witness-owners.json'), True)
    # Compare the rest of the full observation too, including ordered spans,
    # retained records and removals, for every owner shared by the two passes.
    owners = {}
    for raw in re.findall(r'\bS6FULL (\{.*\})$', ast, re.M):
        row = json.loads(raw)
        row.pop('group')
        key = row['fixture'], row['route'], row['owner']
        require(owners.setdefault(key, row) == row, f'S6 passes differ for {key}')
    extra = Counter(re.findall(r'^unexpected (\S+@\d+) (?:Query|Manual) ', ast, re.M))
    require(extra == Counter({i:8 for i in MOVED}), f'unexpected S6 gain inventory {extra}')
    print(json.dumps(dict(moved=sorted(expected), lib=sorted(failures(lib)), ast=sorted(failures(ast))), indent=2))


def fold(run):
    subprocess.run(['bash', HERE/'controller.sh', 'verify-inputs'], check=True)
    subprocess.run(['shasum','-a','256','-c',run/'movement.sha256',run/'probes.sha256'], check=True)
    require((run/'movement.sha256').resolve().parent == run.resolve(), 'movement path')
    # Never change historical locks or the S6 corpus campaign. Project the four
    # moved IDs into the current Rust assertions only after the complete run.
    tools = HERE.parent
    files = tools.parents[1]/'src/ast/def_sites'
    changes = {
        files/'builtin_declarators_tests.rs': [
            ('"[&]{int (n)(x);}();",', '"[&]{int (n)(x+1);}();",'),
            ('"[&]{int (*p)[2]=0,(m)(x);}();",', '"[&]{int (*p)[2]=0,(m)(hq);}();",')],
        files/'builtin_r1_tests.rs': [('"direct-init-unproved",', '"direct-init-unproved:other",')],
        tools.parent/'ast/xread_s6_test.rs': [
            ('    rows.extend(manifest("s6/unmarked.json"));', '''    rows.extend(manifest("s6/unmarked.json"));
    rows.extend(
        manifest("s6w/additions.json")
            .into_iter()
            .filter(|(id, _)| id.starts_with("cpp/builtin@") || id.starts_with("cpp/imports@")),
    );'''),
            ('    check(&manifest("s6/controls.json"), "controls");', '''    let mut rows = manifest("s6/controls.json");
    let moved = manifest("s6w/additions.json");
    rows.retain(|id, _| !moved.contains_key(id));
    check(&rows, "controls");''')],
    }
    require({i for i in read('additions.json') if not i.startswith('cpp/widen@')} == MOVED, 'wrong rows')
    pending = {}
    for path, replacements in changes.items():
        text = path.read_text()
        for old,new in replacements:
            require(text.count(old) == 1, f'anchor drift {path}: {old}')
            text = text.replace(old,new)
        pending[path] = text
    for path,text in pending.items():
        path.write_text(text)
        print('folded',path)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('run', type=Path)
    parser.add_argument('--apply', action='store_true', help='Historical only. Requires the pre-fold S6 tree.')
    args = parser.parse_args()
    inspect(args.run)
    if args.apply:
        import os
        require(args.run == Path('/private/tmp/xread-s6w')/os.environ['S6W_ATTEMPT'], 'wrong controller attempt')
        fold(args.run)
