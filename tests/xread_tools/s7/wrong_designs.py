"""Exercise each S7 mistake against one actual candidate observation at a time."""
import json
from pathlib import Path
import sys

if __package__:
    from .check_witnesses import inventory, observations, require
else:
    from check_witnesses import inventory, observations, require


MISTAKES = {
    'trust-recovery': ['ref1@87', 'refgnu@55', 'methodref@84'],
    'first-field-only': ['fieldref@133', 'fieldthird@142', 'headerfield@132'],
    'ast-head-only': ['defaults@194', 'alignment@112', 'offsetok@223', 'headerhead@166'],
    'ignore-producer': ['opened@148', 'macrochain@188', 'declchain@175'],
    'named-leaves-only': ['aliases@51', 'offsetname@98', 'typedef@44'],
    'branches-without-proof': ['c02@66', 'c04@71', 'c10@28'],
    'drop-target': ['s02_scope@210', 's02_scope@214', 'c03@58', 'c03@62'],
    'spelling-only': ['c17b@76', 'c18@78', 'g07@83', 'c24c@70', 'c23@73', 'c23b@69'],
    'assume-condition': ['c02@66', 'c24b@53'],
    'any-assignment': ['c07@65'],
    'allow-spaceship': ['compare@76', 'compare@82'],
    'lose-write': ['c15@39', 'c16@32'],
    'miss-read': ['minus@76', 'minus@80', 'c15@43', 's02_scope@206', 'exposure@98', 'opened_keep@148'],
}


def challenge(raw):
    expected = inventory()
    observations(raw, expected, True)
    rejected = {}
    lines = raw.splitlines()

    def reject(name, case, tag, change, error):
        prefix = 'S7' + tag + ' '
        for i, line in enumerate(lines):
            if prefix not in line or case not in line:
                continue
            row = json.loads(line.split(prefix, 1)[1])
            if not change(row):
                continue
            mutated = '\n'.join([*lines[:i], prefix + json.dumps(row), *lines[i+1:]])
            try:
                observations(mutated, expected, True)
            except ValueError as exc:
                require(str(exc).startswith(error), 'unrelated rejection '+str(exc))
                rejected.setdefault(name, []).append(case)
                return
            raise ValueError('accepted '+name+' '+case)
        raise ValueError('missing witness '+name+' '+case)

    for name, cases in MISTAKES.items():
        for case in cases:
            def change(row):
                if row['id'] != 'cpp/'+case:
                    return False
                if name == 'miss-read':
                    row.update(count=1, moved=0)
                else:
                    row['count'] -= 1
                return True
            reject(name, case, 'ROW', change, 'bad row')

    def wrong_host(row):
        item, = (r for r in row['refusals'] if r['path']=='d25.cpp')
        require(item['reason']=='host', 'N17 reason')
        item['reason']='binder-type'
        return True

    def wrong_record(row):
        for change in row['changed']:
            if change[0]=='cpp/s02_scope@206':
                change[2]=False
                return True
        return False

    def silence_exposure(row):
        row['exposures'].clear()
        return True

    reject('silent-paste', 'exposure.cpp', 'TRACES', silence_exposure, 'refusal drift')
    reject('any-host', 'd25.cpp', 'TRACES', wrong_host, 'refusal drift')
    reject('wrong-record', 's02_scope@206', 'FULL', wrong_record, 'bad identity')
    return rejected


if __name__ == '__main__':
    run = Path(sys.argv[1])
    result = challenge((run/'candidate-witnesses.txt').read_text())
    with (run/'s7-wrong-designs.json').open('x') as out:
        json.dump(result, out, sort_keys=True, indent=2)
    print('Rejected', sum(map(len, result.values())), 'counterexamples across', len(result), 'variants')
