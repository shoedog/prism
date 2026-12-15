"""Bind equal observation sources and deliberately unequal libraries to binaries."""
import argparse
import copy
import json
from pathlib import Path
from corpus_manifest import sha, write_new

SOURCES = ('corpus_driver.rs', 'layer_observer.rs', 'selective_loader.rs', 'observation_contract.json')


def bundle(binary, *, legacy=False):
    binary = Path(binary).resolve(strict=True)
    folder = binary.parent
    inputs = json.loads((folder / 'build-inputs.json').read_text())
    outputs = json.loads((folder / 'build-outputs.json').read_text())
    if inputs['legacy_observer'] is not legacy:
        raise ValueError('legacy observer is only an old/new parity control')
    body = copy.deepcopy(inputs)
    build_id = body['build_env'].pop('XREAD_OBSERVER_BUILD_ID')
    if sha(json.dumps(body, sort_keys=True).encode()) != build_id:
        raise ValueError('observer build-inputs identity drift')
    for name in ('xread_corpus_driver', 'libprism_xread.rlib'):
        if sha((folder / name).read_bytes()) != outputs[name]:
            raise ValueError('observer binary/library drift: ' + name)
    for name in SOURCES:
        if sha((folder / 'driver-source' / name).read_bytes()) != inputs['tooling_sha256'][name]:
            raise ValueError('observation source drift: ' + name)
    driver = sha(b''.join((folder / 'driver-source' / n).read_bytes() for n in SOURCES))
    return dict(binary=str(binary), sha256=outputs[binary.name], build=build_id,
                driver=driver, contract=inputs['tooling_sha256']['observation_contract.json'],
                bridge=inputs['bridge'], inputs=inputs)


def verify_observers(binaries):
    bound = {name: bundle(binary) for name, binary in binaries.items()}
    if len({b['driver'] for b in bound.values()}) != 1:
        raise ValueError('observation code mismatch across drivers')
    schemas = [{path: sha for path,sha in item['inputs'].get('effective_source_sha256', {}).items()
                if path.startswith('src/call_graph/c/xread_keys')} for item in bound.values()]
    if any(schema != schemas[0] for schema in schemas):
        raise ValueError('comparison census schema mismatch across drivers')
    return {name: {k:v for k,v in b.items() if k != 'inputs'} for name,b in bound.items()}


def validate_run(folder, bound):
    actual = json.loads((Path(folder) / 'observer-build.json').read_text())
    if actual != dict(schema=1, build=bound['build'], driver=bound['driver'], contract=bound['contract']):
        raise ValueError('executed observer does not match bound build')
    run = Path(folder) / 'run.json'
    if run.is_file() and json.loads(run.read_text())['driver'] != bound['driver']:
        raise ValueError('executed run driver mismatch')


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    for name in ('base', 'candidate', 'arm', 'out'):
        p.add_argument('--' + name, type=Path, required=True)
    a = p.parse_args()
    write_new(a.out, verify_observers({n:getattr(a,n) for n in ('base','candidate','arm')}))
