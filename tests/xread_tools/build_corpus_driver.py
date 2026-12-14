#!/usr/bin/env python3
"""Build an explicit tooling-only loader overlay; original product sources stay untouched."""
import argparse
from collections import defaultdict
import json
import os
from pathlib import Path
import re
import subprocess

from corpus_manifest import REPO, HERE, sha, tomllib, write_new
from observer_overlay import arm_foundation, git_bytes, s2_arm, S1P, S2_BASE, S3A_BASE, S3B_BASE, S4A_BASE, S4B_BASE, S5_BASE, S6_BASE, S6W_BASE, S7_BASE


RELEASE_PROFILE = dict(name='release', opt_level='3', debug_assertions=False, overflow_checks=False, test=False)
RELEASE_FLAGS = ['-C', 'opt-level=3', '-C', 'debug-assertions=off', '-C', 'overflow-checks=off']


def cargo_unit(artifact, package_name):
    """Locate this artifact's unit in Cargo's deps/ and .fingerprint/ directories."""
    crate = artifact['target']['name']
    stems = {p.with_suffix('') for p in map(Path, artifact['filenames'])
             if p.parent.name == 'deps' and re.fullmatch(rf'lib{re.escape(crate)}-[0-9a-f]{{16}}', p.stem)}
    if len(stems) != 1:
        raise ValueError(f'expected one Cargo unit for {crate}, found {sorted(stems)}')
    stem, = stems
    unit = stem.name.rsplit('-', 1)[1]
    return stem, stem.parent.parent / '.fingerprint' / f'{package_name}-{unit}' / f'lib-{crate}'


def select_libraries(metadata, root_id, artifacts):
    """Bind each normal extern to the fingerprint in the built root library's dependency edge."""
    packages = {p['id']: p['name'] for p in metadata['packages']}
    node = next(n for n in metadata['resolve']['nodes'] if n['id'] == root_id)
    by_package = defaultdict(list)
    for artifact in artifacts:
        if {'lib', 'rlib', 'dylib', 'proc-macro'}.intersection(artifact['target']['kind']):
            by_package[artifact['package_id']].append(artifact)

    roots = {cargo_unit(r, packages[root_id])[1] for r in by_package[root_id]}
    if len(roots) != 1:
        raise ValueError(f'expected one Cargo root library for {root_id}, found {sorted(roots)}')
    root_file = roots.pop().with_suffix('.json')
    try:
        root_bytes = root_file.read_bytes()
        edges = defaultdict(list)
        for _, name, _, fingerprint in json.loads(root_bytes)['deps']:
            # Cargo stores the numeric dependency fingerprint as little-endian hex on disk.
            if type(fingerprint) is not int or not 0 <= fingerprint < 2**64:
                raise ValueError(f'invalid dependency fingerprint for {name}')
            edges[name].append(fingerprint.to_bytes(8, 'little').hex())
    except (OSError, KeyError, ValueError, TypeError) as exc:
        raise ValueError(f'cannot read Cargo root library dependencies from {root_file}: {exc}') from exc

    libs = {}
    for dep in node['deps']:
        if not any(k['kind'] is None for k in dep['dep_kinds']):
            continue
        pkg, name = dep['pkg'], dep['name']
        if len(edges[name]) != 1 or name in libs:
            raise ValueError(f'expected one Cargo root library edge for {name} ({pkg}) in {root_file}')
        expected, = edges[name]
        matches = set()
        for artifact in by_package[pkg]:
            stem, stamp = cargo_unit(artifact, packages[pkg])
            try:
                value = stamp.read_text(encoding='ascii')
            except (OSError, UnicodeError) as exc:
                raise ValueError(f'cannot read Cargo fingerprint for {name}: {stamp}') from exc
            if not re.fullmatch('[0-9a-f]{16}', value):
                raise ValueError(f'invalid Cargo fingerprint for {name}: {stamp}')
            if value == expected:
                # A workspace library can also be published as release/libNAME.rlib.
                # Use its unit-specific output even when Cargo reports that public alias.
                outputs = [stem.with_suffix(p.suffix) for p in map(Path, artifact['filenames'])
                           if p.suffix in ('.rlib', '.dylib', '.so')]
                if len(outputs) != 1 or not outputs[0].is_file():
                    raise ValueError(f'expected one linkable library for {name} at {stem}, found {outputs}')
                matches.add(str(outputs[0]))
        if len(matches) != 1:
            raise ValueError(f'expected one linked artifact for {name} ({pkg}) with Cargo fingerprint '
                             f'{expected} from {root_file}, found {sorted(matches)}')
        libs[name] = matches.pop()
    return libs, dict(path=str(root_file), sha256=sha(root_bytes))


def build(cargo_json, out, repo=None, *, arm_bridge=False, legacy_observer=False, s1m=False, s1m_arm=False,
          s2_bridge=False, s3a_bridge=False, s3b_bridge=False, s4a_bridge=False, s4b_bridge=False, s5_bridge=False, java_profile=False, s5_profile=False, s6_bridge=False, s6_profile=False, s6w_bridge=False, s7_bridge=False, s7_profile=False):
    if sum(map(bool, (arm_bridge, legacy_observer, s1m, s1m_arm, s2_bridge, s3a_bridge, s3b_bridge, s4a_bridge, s4b_bridge, s5_bridge, s6_bridge, s6w_bridge, s7_bridge))) > 1:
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
    if s2_bridge or s3a_bridge or s3b_bridge or s4a_bridge or s4b_bridge or s5_bridge or s6_bridge or s6w_bridge or s7_bridge:
        bridge = s2_arm(repo, overlay, revision=S7_BASE if s7_bridge else S6W_BASE if s6w_bridge else S6_BASE if s6_bridge else S5_BASE if s5_bridge else S4B_BASE if s4b_bridge else S4A_BASE if s4a_bridge else S3B_BASE if s3b_bridge else S3A_BASE if s3a_bridge else S2_BASE)
    if java_profile or s5_profile:
        from observer_overlay import put
        module = 'src/data_flow/build/alias_occurrence/mod.rs'
        probe = (HERE/'s3a/alias_probe.rs').read_bytes()
        if s5_profile:
            probe += b'\n' + (HERE/'s5/alias_probe.rs').read_bytes()
        put(overlay, module, (repo/module).read_bytes() + b'\n' + probe)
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
        if s5_profile and name == 'corpus_driver.rs':
            from observer_overlay import replace_once
            anchor = b'        timing("navigation");'
            raw = replace_once(raw, anchor, anchor + b'\n        s5_profile(&index, &repo.files, out, &census, &name, &family);')
            raw += b'\n' + (HERE/'s5/profile_driver.rs').read_bytes()
        if s6_profile and name == 'corpus_driver.rs':
            from observer_overlay import replace_once
            anchor = b'        timing("navigation");'
            raw = replace_once(raw, anchor, anchor + b'\n        s6_profile(&index, &repo.files, out, &census, &name);')
            raw += b'\n' + (HERE/'s6/profile_driver.rs').read_bytes()
        if s7_profile and name == 'corpus_driver.rs':
            from observer_overlay import replace_once
            anchor = b'        timing("navigation");'
            raw = replace_once(raw, anchor, anchor + b'\n        s7_profile(&repo.files, &census, out, &name);')
            for part in ('raw_sites.rs', 'profile_driver.rs'):
                raw += b'\n' + (HERE/'s7'/part).read_bytes()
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
    artifacts, env = [], dict(os.environ)
    cargo_bytes = cargo_json.read_bytes()
    for line in cargo_bytes.splitlines():
        r = json.loads(line)
        if r.get('reason') == 'compiler-artifact':
            profile = r.get('profile', {})
            if any(type(profile.get(k)) is not type(v) or profile[k] != v
                   for k, v in RELEASE_PROFILE.items() if k != 'name'):
                raise ValueError('Cargo JSON requires release-profile artifacts: ' + r['package_id'] + ' ' + repr(profile))
            artifacts.append(r)
        if r.get('reason') == 'build-script-executed' and r['package_id'] == root_id:
            env.update(r['env'])
    libs, root_fingerprint = select_libraries(metadata, root_id, artifacts)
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
    inputs = dict(profile=RELEASE_PROFILE, cargo_json_sha256=sha(cargo_bytes),
        cargo_root_fingerprint=root_fingerprint, commands=commands,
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
    parser.add_argument('--s7-profile', action='store_true', help='capture raw conditional targets and transfers')
    parser.add_argument('--s7-arm', action='store_true', help='install the intervention on admitted S6w')
    parser.add_argument('--s6w-arm', action='store_true', help='install the intervention on admitted S6')
    parser.add_argument('--s6-arm', action='store_true', help='install the intervention on the pinned S6 base')
    parser.add_argument('--s6-profile', action='store_true', help='capture builtin recovery sites and graph twins')
    parser.add_argument('--s5-arm', action='store_true', help='install the survey intervention on the exact S5 base')
    parser.add_argument('--s5-profile', action='store_true', help='capture update, alias and RD evidence on S5 lanes')
    parser.add_argument('--s4b-arm',action='store_true',help='install the survey intervention on the exact S4b base')
    parser.add_argument('--s4a-arm',action='store_true',help='install the survey intervention on the exact S4a base')
    parser.add_argument('--s3b-arm',action='store_true',help='install the survey intervention on the exact S3b base')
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
               s1m=args.s1m,s1m_arm=args.s1m_arm,s2_bridge=args.s2_arm,s3a_bridge=args.s3a_arm,s3b_bridge=args.s3b_arm,s4a_bridge=args.s4a_arm,s4b_bridge=args.s4b_arm,java_profile=args.java_profile,s5_bridge=args.s5_arm,s5_profile=args.s5_profile,s6_bridge=args.s6_arm,s6w_bridge=args.s6w_arm,s7_bridge=args.s7_arm,s6_profile=args.s6_profile,s7_profile=args.s7_profile)
