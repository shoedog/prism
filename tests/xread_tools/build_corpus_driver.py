#!/usr/bin/env python3
"""Build an explicit tooling-only loader overlay; original product sources stay untouched."""
import argparse
import json
import os
from pathlib import Path
import subprocess

from corpus_manifest import REPO, HERE, sha, tomllib, write_new


RELEASE_PROFILE = dict(name='release', opt_level='3', debug_assertions=False, overflow_checks=False, test=False)
RELEASE_FLAGS = ['-C', 'opt-level=3', '-C', 'debug-assertions=off', '-C', 'overflow-checks=off']


def build(cargo_json, out, repo=None):
    repo = Path(repo or REPO).resolve()
    out.mkdir(parents=True, exist_ok=False)
    overlay = out / 'source'
    overlay.mkdir()
    for p in repo.iterdir():
        if p.name not in ('.git', 'src', 'target'):
            (overlay / p.name).symlink_to(p, target_is_directory=p.is_dir())
    source = overlay / 'src'
    source.mkdir()
    for p in (repo / 'src').iterdir():
        if p.name != 'repo_loader.rs':
            (source / p.name).symlink_to(p, target_is_directory=p.is_dir())
    loader = (repo / 'src/repo_loader.rs').read_bytes() + b'\n' + (HERE / 'selective_loader.rs').read_bytes()
    (source / 'repo_loader.rs').write_bytes(loader)
    metadata = json.loads(subprocess.check_output(['cargo', 'metadata', '--offline', '--locked', '--format-version=1'], cwd=repo))
    write_new(out / 'cargo-metadata.json', metadata)
    root_id = next(p['id'] for p in metadata['packages'] if Path(p['manifest_path']) == repo / 'Cargo.toml')
    node = next(n for n in metadata['resolve']['nodes'] if n['id'] == root_id)
    required = {d['pkg'] for d in node['deps'] if any(k['kind'] is None for k in d['dep_kinds'])}
    bound = set()
    libs, env = {}, dict(os.environ)
    for line in cargo_json.read_text().splitlines():
        r = json.loads(line)
        if r.get('reason') == 'compiler-artifact':
            profile = r.get('profile', {})
            if any(type(profile.get(k)) is not type(v) or profile[k] != v
                   for k, v in RELEASE_PROFILE.items() if k != 'name'):
                raise ValueError('Cargo JSON requires release-profile artifacts: ' + r['package_id'] + ' ' + repr(profile))
        if r.get('reason') == 'build-script-executed' and r['package_id'] == root_id:
            env.update(r['env'])
        if r.get('reason') == 'compiler-artifact' and r['package_id'] in required:
            for p in r['filenames']:
                if p.endswith(('.rlib', '.dylib', '.so')):
                    libs[r['target']['name']] = p
                    bound.add(r['package_id'])
    if bound != required:
        raise ValueError('Cargo JSON missing direct dependency artifacts: ' + repr(required - bound))
    env.update(CARGO_MANIFEST_DIR=str(repo), CARGO_PKG_VERSION=tomllib.loads((repo / 'Cargo.toml').read_text())['workspace']['package']['version'])
    args = ['rustc', '--edition=2021', *RELEASE_FLAGS, '-L', 'dependency=' + str(Path(libs['tree_sitter']).parent)]
    externs = [a for n, p in sorted(libs.items()) for a in ('--extern', n + '=' + p)]
    library = out / 'libprism_xread.rlib'
    commands = [[*args, '--crate-name', 'prism', '--crate-type', 'rlib', str(source / 'lib.rs'), *externs, '-o', str(library)],
                [*args, str(HERE / 'corpus_driver.rs'), *externs, '--extern', 'prism=' + str(library), '-o', str(out / 'xread_corpus_driver')]]
    write_new(out / 'build-inputs.json', dict(profile=RELEASE_PROFILE, cargo_json_sha256=sha(cargo_json.read_bytes()), commands=commands,
        source_sha256={str(p.relative_to(repo)): sha(p.read_bytes()) for p in (repo / 'src').rglob('*') if p.is_file()},
        tooling_sha256={p.name: sha(p.read_bytes()) for p in (HERE / 'corpus_driver.rs', HERE / 'layer_observer.rs', HERE / 'owner_binding_tests.rs', HERE / 'foreign_scope_tests.rs', HERE / 'family_scope_tests.rs', HERE / 'selective_loader.rs', Path(__file__))},
        libraries={n: dict(path=p, sha256=sha(Path(p).read_bytes())) for n, p in libs.items()},
        build_env={k: v for k, v in env.items() if k.startswith(('PRISM_', 'CARGO_')) or k in ('GIT_SHA', 'GRAMMAR_FINGERPRINT')}))
    for command in commands:
        subprocess.run(command, env=env, check=True)
    write_new(out / 'build-outputs.json', {p.name: sha(p.read_bytes()) for p in (library, out / 'xread_corpus_driver')})


def test_binary(receipt,out):
    receipt=json.loads(Path(receipt).read_text())
    command=list(receipt['commands'][-1])
    command[command.index('-o')+1]=str(out)
    command.append('--test')
    if Path(out).exists():raise ValueError('refusing existing test binary')
    subprocess.run(command,env=dict(os.environ,**receipt['build_env']),check=True)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    source=parser.add_mutually_exclusive_group(required=True)
    source.add_argument('--cargo-json',type=Path)
    source.add_argument('--test-binary',type=Path,help='build-inputs.json receipt to relink with --test')
    parser.add_argument('--repo',type=Path,default=REPO)
    parser.add_argument('--out', type=Path, required=True)
    args = parser.parse_args()
    if args.test_binary:test_binary(args.test_binary,args.out)
    else:build(args.cargo_json,args.out,args.repo)
