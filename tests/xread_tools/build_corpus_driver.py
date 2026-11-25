#!/usr/bin/env python3
"""Build an explicit tooling-only loader overlay; original product sources stay untouched."""
import argparse
import json
import os
from pathlib import Path
import subprocess

from corpus_manifest import REPO, HERE, sha, tomllib, write_new
from observer_overlay import arm_foundation, git_bytes, s2_arm, S1P, S2_BASE, S3A_BASE


RELEASE_PROFILE = dict(name='release', opt_level='3', debug_assertions=False, overflow_checks=False, test=False)
RELEASE_FLAGS = ['-C', 'opt-level=3', '-C', 'debug-assertions=off', '-C', 'overflow-checks=off']


def build(cargo_json, out, repo=None, *, arm_bridge=False, legacy_observer=False, s1m=False, s1m_arm=False,
          s2_bridge=False, s3a_bridge=False, java_profile=False):
    if sum(map(bool, (arm_bridge, legacy_observer, s1m, s1m_arm, s2_bridge, s3a_bridge))) > 1:
        raise ValueError('select one observer overlay')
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
    if sum([arm_bridge, legacy_observer, s2_bridge]) > 1:
        raise ValueError('legacy parity control cannot use an arm bridge')
    bridge = arm_foundation(repo, overlay) if arm_bridge else None
    schema_paths = []
    if s1m or s1m_arm:
        import s1m_observer
        schema_paths = s1m_observer.sources(repo, overlay, s1m_arm)
        if s1m_arm:
            bridge = dict(kind='S1m incremental arm', revision=s1m_observer.BASE, paths=schema_paths)
    if s2_bridge or s3a_bridge:
        bridge = s2_arm(repo, overlay, revision=S3A_BASE if s3a_bridge else S2_BASE)
    if java_profile:
        from observer_overlay import put
        module = 'src/data_flow/build/alias_occurrence/mod.rs'
        put(overlay, module, (repo/module).read_bytes() + b'\n' + (HERE/'s3a/alias_probe.rs').read_bytes())
    # Snapshot the observation sources, rather than compiling mutable checkout paths.
    driver_source = out / 'driver-source'
    driver_source.mkdir()
    names = ('corpus_driver.rs', 'layer_observer.rs', 'selective_loader.rs',
             'observation_contract.json', 'owner_binding_tests.rs',
             'foreign_scope_tests.rs', 'family_scope_tests.rs')
    for name in names:
        raw = (HERE / name).read_bytes()
        if legacy_observer and name in ('corpus_driver.rs', 'layer_observer.rs', 'selective_loader.rs'):
            raw = git_bytes(S1P, 'tests/xread_tools/' + name)
        if schema_paths and name == 'corpus_driver.rs':
            raw = s1m_observer.driver(raw)
        if java_profile and name == 'corpus_driver.rs':
            from observer_overlay import replace_once
            anchor = b'        timing("navigation");'
            raw = replace_once(raw, anchor, anchor + b'\n        if matches!(name.as_str(), "guava" | "vitess_java" | "cockroach_java") { java_profile(&index,&repo.files,out,&census); }')
            # Include the grammar/spelling policy in the driver digest shared
            # by all three sides, including the pre-S3a base and survey arm.
            for path in (HERE/'s3a/profile_declarations.rs', REPO/'src/ast/def_sites/java_spelling.rs'):
                raw += b'\nmod ' + path.stem.encode() + b' {\n' + path.read_bytes() + b'\n}\n'
            raw += b'\n' + (HERE/'s3a/profile_driver.rs').read_bytes()
        (driver_source / name).write_bytes(raw)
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
                [*args, str(driver_source / 'corpus_driver.rs'), *externs, '--extern', 'prism=' + str(library), '-o', str(out / 'xread_corpus_driver')]]
    original = {'src/' + str(p.relative_to(repo / 'src')): sha(p.read_bytes())
                for p in (repo / 'src').rglob('*') if p.is_file()}
    # rglob does not follow symlink directories. Enumerate the original paths plus
    # the finite overlay additions, then hash through the effective source tree.
    effective_paths = set(original) | set(schema_paths) | {'src/repo_loader.rs'} | set((bridge or {}).get('paths', []))
    tools = [*driver_source.iterdir(), Path(__file__), HERE / 'observer_overlay.py']
    if schema_paths:
        tools.append(HERE / 's1m_observer.py')
    inputs = dict(profile=RELEASE_PROFILE, cargo_json_sha256=sha(cargo_json.read_bytes()), commands=commands,
        source_sha256=original,
        effective_source_sha256={p: sha((overlay / p).read_bytes()) for p in sorted(effective_paths)},
        bridge=bridge, legacy_observer=legacy_observer,
        tooling_sha256={p.name: sha(p.read_bytes()) for p in tools},
        libraries={n: dict(path=p, sha256=sha(Path(p).read_bytes())) for n, p in libs.items()},
        build_env={k: v for k, v in env.items() if k.startswith(('PRISM_', 'CARGO_')) or k in ('GIT_SHA', 'GRAMMAR_FINGERPRINT')})
    env['XREAD_OBSERVER_BUILD_ID'] = sha(json.dumps(inputs, sort_keys=True).encode())
    inputs['build_env']['XREAD_OBSERVER_BUILD_ID'] = env['XREAD_OBSERVER_BUILD_ID']
    write_new(out / 'build-inputs.json', inputs)
    for command in commands:
        subprocess.run(command, env=env, check=True)
    if inputs['effective_source_sha256'] != {p: sha((overlay / p).read_bytes()) for p in sorted(effective_paths)}:
        raise ValueError('effective source drift during observer compilation')
    if any(sha(Path(v['path']).read_bytes()) != v['sha256'] for v in inputs['libraries'].values()):
        raise ValueError('dependency drift during observer compilation')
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
    parser.add_argument('--java-profile',action='store_true',help='capture every Java declarator, alias decision and cap record in the Java corpus lanes')
    parser.add_argument('--s3a-arm',action='store_true',help='install the survey intervention on the S3a base (3539d59a)')
    parser.add_argument('--s2-arm',action='store_true',help='install the pinned survey intervention in a scratch observer on 6cbea184')
    parser.add_argument('--arm-foundation',action='store_true',help='scratch S1p API bridge on the pinned survey descendant; never modify the arm checkout')
    parser.add_argument('--legacy-observer',action='store_true',help='immutable 878bda79 old observation code, only for old/new parity')
    parser.add_argument('--s1m',action='store_true',help='common v4 observation keys, native product census')
    parser.add_argument('--s1m-arm',action='store_true',help='S1a base plus pinned survey intervention and common v4 keys')
    parser.add_argument('--out', type=Path, required=True)
    args = parser.parse_args()
    if args.test_binary:test_binary(args.test_binary,args.out)
    else:build(args.cargo_json,args.out,args.repo,arm_bridge=args.arm_foundation,legacy_observer=args.legacy_observer,
               s1m=args.s1m,s1m_arm=args.s1m_arm,s2_bridge=args.s2_arm,s3a_bridge=args.s3a_arm,java_profile=args.java_profile)
