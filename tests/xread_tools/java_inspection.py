"""Bind the pinned helper's file inspection before cache projection or row selection."""
from pathlib import Path
import re
import os
import shutil
from functools import lru_cache

from corpus_manifest import sha


@lru_cache(maxsize=4)
def binary_hash(path, signature):
    return sha(Path(path).read_bytes())


def bind(receipt, lane, file, classify):
    if file.get('labeller_language') != 'Java':
        return receipt
    src = receipt['source']
    source_digest = sha(src)
    if (source_digest != file['sha256'] or
            (receipt.get('oracle_binary') is not None or receipt['status']=='valid')
            and receipt.get('helper_input_sha256') != source_digest):
        raise ValueError('Java helper snapshot differs from locked source')
    argument = os.environ.get('XREAD_TRUTH_JAVA')
    path = shutil.which(argument) if argument else None
    binary = None
    if path:
        stat = os.stat(path)
        binary = binary_hash(path,(stat.st_dev,stat.st_ino,stat.st_size,stat.st_mtime_ns,stat.st_ctime_ns))
    receipt['inspection'] = dict(binary=argument, binary_sha256=binary,path=file['path'], source_sha256=source_digest,
        configuration=receipt['configuration'], helper=receipt.get('oracle_binary'),
        mode='--strict' if classify else '--geometry', source_path=str(Path(lane['root'])/file['path']))
    receipt['line_breaks'] = [m.start() for m in re.finditer(b'\n',src)]
    return receipt


def matches(key, info, helper, mode):
    return (isinstance(info, dict) and info.get('path') == key['path']
            and info.get('source_sha256') == key['sha256'] and info.get('configuration') == key['config']
            and info.get('helper') == helper and info.get('mode') == mode
            and isinstance(info.get('source_path'), str)
            and Path(info['source_path']).parts[-len(Path(key['path']).parts):] == Path(key['path']).parts)


def consistent(row, receipt, proof, helper):
    span = row['before'] or row['after']
    geometry, strict = receipt.get('inspection'), proof.get('inspection')
    command = proof.get('command')
    return (receipt.get('labellable') is True and receipt.get('reason') == 'active original-byte mapping'
            and receipt.get('token') == [span['start'],span['end'],span['line']]
            and proof.get('reason') == '' and proof.get('configuration') == row['key']['config']
            and matches(row['key'],geometry,helper,'--geometry') and matches(row['key'],strict,helper,'--strict')
            and strict['source_path'] == geometry['source_path']
            and strict.get('binary_sha256') == geometry.get('binary_sha256') == helper
            and strict.get('binary') == geometry.get('binary')
            and isinstance(command,list) and len(command)==3 and command == [strict['binary'],'/dev/stdin','--strict'])
