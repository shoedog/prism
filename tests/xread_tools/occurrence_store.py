"""Private, replayable JSONL spool for population rows, in original array order."""
from array import array
from collections import defaultdict
from contextlib import contextmanager
import json
from tempfile import TemporaryFile


class Occurrences:
    def __init__(self, rows, spool):
        self.spool = spool
        self.offsets = defaultdict(lambda: array('Q'))
        self.count = 0
        for row in rows:
            key = row['key']
            self.offsets[key['lane'], key['path']].append(spool.tell())
            spool.write(json.dumps(row, separators=(',', ':')).encode() + b'\n')
            self.count += 1
        spool.flush()

    def __len__(self):
        return self.count

    def __iter__(self):
        self.spool.seek(0)
        for line in self.spool:
            yield json.loads(line)

    def at_offsets(self, offsets):
        for offset in offsets:
            self.spool.seek(offset)
            yield json.loads(self.spool.readline())

    def by_file(self):
        return {key: self.at_offsets(offsets) for key, offsets in self.offsets.items()}


@contextmanager
def spool_rows(rows):
    with TemporaryFile('w+b') as spool:
        yield Occurrences(rows, spool)


class _JSONArray(list):
    """json.dump/JSONEncoder.iterencode's streaming array protocol."""
    def __init__(self, rows):
        self.rows = rows

    def __len__(self):
        return len(self.rows)

    def __iter__(self):
        return iter(self.rows)


def wire_lock(lock):
    if isinstance(lock.get('rows'), Occurrences):
        return dict(lock, rows=_JSONArray(lock['rows']))
    return lock
