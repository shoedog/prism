"""Bounded v3 edge ledger encoding. Only distinct dictionary values survive an append."""
from contextlib import contextmanager
import hashlib
import json
import os
from pathlib import Path
import tempfile

from ledger_view import encoded, map_owners


class LedgerWriter:
    def __init__(self, spool):
        self.spool = spool
        self.owners = {}
        self.certificates = {}
        self.changes = 0

    def append(self, entry):
        def intern(key):
            return self.owners.setdefault(encoded(key), len(self.owners))

        row = map_owners(entry, intern)
        receipts = row.pop('provenance')
        if row['certificates'] != [r['certificate_id'] for r in receipts]:
            raise ValueError('certificate references differ from provenance')
        for receipt in receipts:
            cid = receipt['certificate_id']
            previous = self.certificates.setdefault(cid, receipt)
            if previous is not receipt and previous != receipt:
                raise ValueError(f'conflicting certificate {cid}')
        self.spool.write(encoded(row).encode() + b'\n')
        self.changes += 1

    def write(self, path, metadata, *, field_bytes=None):
        """Assign final indices in encoded-key order and hash the exact published bytes."""
        keys = sorted(self.owners)
        indices = [0] * len(keys)
        for index, key in enumerate(keys):
            indices[self.owners[key]] = index
        cert_indices = {cid: i for i, cid in enumerate(sorted(self.certificates))}
        def indexed_rows():
            self.spool.seek(0)
            for line in self.spool:
                row = map_owners(json.loads(line), indices.__getitem__)
                row['certificates'] = [cert_indices[cid] for cid in row['certificates']]
                yield encoded(row)

        summary = dict(metadata, changes=self.changes, ledger_format=3)
        # Only the metadata extension fields are sorted. Both dictionaries must
        # precede the streamed entries, whatever their names sort to.
        header = ('ledger_format', 'changes', 'owner_ledger', 'owner_ledger_sha256',
                  'owners', 'cross_owner_edges', 'exact_call_parity', 'unsampled')
        fields = [key for key in header if key in summary]
        fields.extend(sorted(summary.keys() - set(header)))
        fields.extend(('edge_owner_table', 'certificate_table', 'ledger'))
        digest = hashlib.sha256()
        with path.open('xb') as out:
            def put(data):
                out.write(data)
                digest.update(data)

            def array(items, lines=False):
                put(b'[')
                for i, item in enumerate(items):
                    if i:
                        put(b',')
                    if lines:
                        put(b'\n')
                    put(item.encode())
                put(b'\n]' if lines and self.changes else b']')

            put(b'{')
            for i, key in enumerate(fields):
                if i:
                    put(b',')
                put(encoded(key).encode() + b':')
                if field_bytes is not None:
                    start = out.tell()
                if key == 'edge_owner_table':
                    array(keys)
                elif key == 'certificate_table':
                    array(encoded(self.certificates[c]) for c in cert_indices)
                elif key == 'ledger':
                    array(indexed_rows(), lines=True)
                else:
                    put(encoded(summary[key]).encode())
                if field_bytes is not None:
                    field_bytes[key] = out.tell() - start
            put(b'}\n')
        return dict(summary, ledger_sha256=digest.hexdigest())


def sidecar(path):
    return path.with_name(path.name + '.owners.jsonl')


def write_owner_row(stream, checksum, row):
    data = (encoded(row) + '\n').encode()
    stream.write(data)
    checksum.update(data)


@contextmanager
def staged_writer(out):
    """Validate to private files, then publish the owner sidecar before its ledger."""
    out = Path(out)
    out.parent.mkdir(parents=True, exist_ok=True)
    if out.exists() or sidecar(out).exists():
        raise ValueError('refusing existing output')
    with tempfile.TemporaryDirectory(dir=out.parent, prefix='ledger-') as folder:
        path = Path(folder)/out.name
        with tempfile.TemporaryFile(dir=folder) as spool:
            yield LedgerWriter(spool), path
        os.link(sidecar(path), sidecar(out))
        try:
            os.link(path, out)
        except BaseException:
            sidecar(out).unlink()
            raise
