import copy
import unittest
from arm_transport import build, validate


def fixture():
    span = dict(line=1, start_byte=1, end_byte=2, text='o', path=dict(base='o', fields=[]))
    owner = dict(owner=[0, 8, 'b'], allowed=[span], spans=[span, span])
    common = dict(source_sha256='a'*64, language='C', grammar='g', census='c')
    return [dict(common, file='a.c', owners=[dict(owner, owner=[0, 8, 'a'])]),
            dict(common, file='b.c', owners=[owner]), dict(common, file='zero.c', owners=[])]


class TransportTests(unittest.TestCase):
    def test_identity_and_empty_selection(self):
        rows = fixture()
        self.assertEqual(build(rows, rows, [])['files'], rows)
        self.assertEqual(build([], [], [])['files'], [])

    def test_combined_and_duplicate_reduction(self):
        rows = fixture()
        changes = [dict(file=r['file'], owner=r['owners'][0]['owner'],
                        before=r['owners'][0]['spans'], after=[] if i == 0 else r['owners'][0]['spans'][:1])
                   for i, r in enumerate(rows[:2])]
        doc = build(rows, rows, changes)
        self.assertEqual([len(r['owners'][0]['spans']) for r in doc['files'][:2]], [0, 1])
        rows[1]['owners'][0]['spans'] = []
        gain = dict(file='b.c', owner=[0, 8, 'b'], before=[], after=rows[1]['owners'][0]['allowed'])
        self.assertEqual(len(build(rows, rows, [changes[0], gain])['files'][1]['owners'][0]['spans']), 1)

    def test_invalid_population(self):
        rows = fixture()
        good = build(rows, rows, [])
        mutations = [lambda d: d.pop('mode'), lambda d: d.update(mode='drop'), lambda d: d.update(schema=True),
                     lambda d: d['files'].pop(), lambda d: d['selected'].append('unknown.c'),
                     lambda d: d['files'][0]['owners'].clear(),
                     lambda d: d['files'][0]['owners'].append(d['files'][0]['owners'][0]),
                     lambda d: d['files'][0]['owners'][0].update(owner=[0, 8, 'unknown']),
                     lambda d: d['files'][0].update(source_sha256='b'*64),
                     lambda d: d['files'][0].update(language='Cpp'),
                     lambda d: d['files'][0].update(grammar='stale'),
                     lambda d: d['files'][0].update(census='stale')]
        for field, value in [('text', 'x'), ('start_byte', -1), ('end_byte', 99), ('line', 0), ('line', True), ('line', 1.0),
                             ('path', dict(base='unknown', fields=[]))]:
            mutations.append(lambda d, k=field, v=value: d['files'][0]['owners'][0]['spans'][0].update({k:v}))
        for mutate in mutations:
            doc = copy.deepcopy(good)
            mutate(doc)
            with self.subTest(doc=doc), self.assertRaises(ValueError):
                validate(doc, rows)
        duplicate = dict(file='a.c', owner=[0, 8, 'a'], before=rows[0]['owners'][0]['spans'], after=[])
        with self.assertRaises(ValueError):
            build(rows, rows, [duplicate, duplicate])


if __name__ == '__main__':
    unittest.main()
