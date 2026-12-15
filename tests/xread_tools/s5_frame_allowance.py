"""Decision 33 admits both locked owners of each listed C-family gain in S5."""
from collections import defaultdict
from pathlib import Path

from corpus_manifest import sha
from reader_custody import occurrence, S5_CONTRACT
from s0b_locks import validate_lock

DEFAULT = Path(__file__).with_name('s5_c_frame_allowance.v1.json')
CONTRACT = S5_CONTRACT
REASON = 'missing frame configuration'
LABEL = 'oracle-refused (decision 33)'


class FrameAllowance:
    contract = CONTRACT

    def __init__(self, path=DEFAULT):
        raw = path.read_bytes()
        doc = validate_lock(DEFAULT.name, raw)
        self.sha256 = sha(raw)
        self.entries = {(e['lane'], e['path'], e['sha256'], e['line'], e['start'], e['end'], e['name']): e
                        for e in doc['entries']}
        self.owners = defaultdict(dict)
        self.seen = set()

    def site(self, row):
        span = row['after']
        if not span:
            return None
        key = row['key']
        return (key['lane'], key['path'], key['sha256'], span['line'], span['start'], span['end'], span['path'])

    def claims(self, row):
        return row['before'] is None and self.site(row) in self.entries

    def certificate(self, row):
        site = self.site(row)
        entry = self.entries.get(site)
        proof = row['oracle'] or {}
        key = row['key']
        ident = row['certificate_id']
        if not (entry and row['disposition'] == 'invalid-oracle' and row['before'] is None
                and row['family'] == 'plain-update' and row['product'] == 'Resolved'
                and row['multiplicity'] == 1 and row['after']['duplicate'] == 0 and key['language'] in ('C', 'Cpp')
                and row['emitter'] == key['language'].lower() + '.update-operand'
                and proof.get('reason') == REASON and proof.get('valid') is False
                and proof.get('ok') is False and proof.get('labels') == []
                and row['labellability'] == dict(labellable=False, oracle_binary=None, reason=REASON)
                and key['owner'] in entry['owners'] and ident == occurrence(row)):
            return False
        owner = tuple(key['owner'])
        if owner in self.owners[site]:
            return False
        self.owners[site][owner] = ident
        self.seen.add(ident)
        return True

    def complete(self, lane=None):
        return all(self.owners.get(site, {}).keys() == set(map(tuple, e['owners']))
                   for site, e in self.entries.items() if lane is None or e['lane'] == lane)

    def summary(self, lane=None):
        sites = [dict(lane=e['lane'], path=e['path'], sha256=e['sha256'], line=e['line'], start=e['start'], end=e['end'],
                      name=e['name'], shape=e['shape'], certificate_ids=sorted(self.owners[site].values()))
                 for site, e in self.entries.items() if site in self.owners and (lane is None or e['lane'] == lane)]
        return dict(decision=33, reason=REASON, allowance_sha256=self.sha256, count=len(sites),
                    owner_rows=sum(len(s['certificate_ids']) for s in sites), sites=sites)

    def verify_summary(self, cert, lane=None):
        if not self.complete(lane) or cert.get('disclosed') != self.summary(lane):
            raise ValueError('incomplete or inconsistent decision 33 disclosure')
