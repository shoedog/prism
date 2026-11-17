#!/usr/bin/env python3
"""Build an explicit tooling-only loader overlay; original product sources stay untouched."""
import argparse
import json
import os
from pathlib import Path
import subprocess

from corpus_manifest import REPO, HERE, sha, tomllib, write_new


def build(cargo_json, out):
    out.mkdir(parents=True, exist_ok=False)
    overlay = out / 'source'
    overlay.mkdir()
    for p in REPO.iterdir():
        if p.name not in ('.git', 'src', 'target'):
            (overlay / p.name).symlink_to(p, target_is_directory=p.is_dir())
    source = overlay / 'src'
    source.mkdir()
    for p in (REPO / 'src').iterdir():
        if p.name != 'repo_loader.rs':
            (source / p.name).symlink_to(p, target_is_directory=p.is_dir())
    loader = (REPO / 'src/repo_loader.rs').read_bytes() + b'\n' + (HERE / 'selective_loader.rs').read_bytes()
    (source / 'repo_loader.rs').write_bytes(loader)
    metadata = json.loads(subprocess.check_output(['cargo', 'metadata', '--offline', '--locked', '--format-version=1'], cwd=REPO))
    write_new(out / 'cargo-metadata.json', metadata)
    root_id = next(p['id'] for p in metadata['packages'] if Path(p['manifest_path']) == REPO / 'Cargo.toml')
    node = next(n for n in metadata['resolve']['nodes'] if n['id'] == root_id)
    required = {d['pkg'] for d in node['deps'] if any(k['kind'] is None for k in d['dep_kinds'])}
    bound = set()
    libs, env = {}, dict(os.environ)
    for line in cargo_json.read_text().splitlines():
        r = json.loads(line)
        if r.get('reason') == 'build-script-executed' and r['package_id'] == root_id:
            env.update(r['env'])
        if r.get('reason') == 'compiler-artifact' and r['package_id'] in required:
            for p in r['filenames']:
                if p.endswith(('.rlib', '.dylib', '.so')):
                    libs[r['target']['name']] = p
                    bound.add(r['package_id'])
    if bound != required:
        raise ValueError('Cargo JSON missing direct dependency artifacts: ' + repr(required - bound))
    env.update(CARGO_MANIFEST_DIR=str(REPO), CARGO_PKG_VERSION=tomllib.loads((REPO / 'Cargo.toml').read_text())['workspace']['package']['version'])
    args = ['rustc', '--edition=2021', '-L', 'dependency=' + str(Path(libs['tree_sitter']).parent)]
    externs = [a for n, p in sorted(libs.items()) for a in ('--extern', n + '=' + p)]
    library = out / 'libprism_xread.rlib'
    commands = [[*args, '--crate-name', 'prism', '--crate-type', 'rlib', str(source / 'lib.rs'), *externs, '-o', str(library)],
                [*args, str(HERE / 'corpus_driver.rs'), *externs, '--extern', 'prism=' + str(library), '-o', str(out / 'xread_corpus_driver')]]
    write_new(out / 'build-inputs.json', dict(cargo_json_sha256=sha(cargo_json.read_bytes()), commands=commands,
        source_sha256={str(p.relative_to(REPO)): sha(p.read_bytes()) for p in (REPO / 'src').rglob('*') if p.is_file()},
        tooling_sha256={p.name: sha(p.read_bytes()) for p in (HERE / 'corpus_driver.rs', HERE / 'selective_loader.rs', Path(__file__))},
        libraries={n: dict(path=p, sha256=sha(Path(p).read_bytes())) for n, p in libs.items()},
        build_env={k: v for k, v in env.items() if k.startswith(('PRISM_', 'CARGO_')) or k in ('GIT_SHA', 'GRAMMAR_FINGERPRINT')}))
    for command in commands:
        subprocess.run(command, env=env, check=True)
    write_new(out / 'build-outputs.json', {p.name: sha(p.read_bytes()) for p in (library, out / 'xread_corpus_driver')})


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--cargo-json', type=Path, required=True)
    parser.add_argument('--out', type=Path, required=True)
    args = parser.parse_args()
    build(args.cargo_json, args.out)
