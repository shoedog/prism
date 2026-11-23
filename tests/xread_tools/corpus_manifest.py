#!/usr/bin/env python3
"""Immutable X-READ selections and offline compiler configurations (never product inputs)."""
import argparse
import fnmatch
import hashlib
import json
import os
import re
from pathlib import Path
import subprocess
from corpus_admission import production_skip, scope_paths, source_bytes
from coverage_accounting import active_lines, include_closure, strata, verify_coverage
from config_allowance import allowed as purge_allowed
try:
    import tomllib
except ModuleNotFoundError:
    import tomli as tomllib

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[1]
OUT = Path('/private/tmp/xread-s0c')
CENSUS = Path.home() / 'code/prism-evidence-repo/x-read-818/inventory/k1/tools/run_corpus.sh'
KEY = ('lane', 'path', 'sha256', 'language', 'grammar', 'config', 'census_scope', 'census_digest', 'owner')
LANG = {'.c': 'C', '.h': 'C', '.cc': 'Cpp', '.cpp': 'Cpp', '.cxx': 'Cpp', '.hpp': 'Cpp',
        '.hxx': 'Cpp', '.hh': 'Cpp', '.java': 'Java', '.ts': 'TypeScript',
        '.tsx': 'Tsx', '.js': 'JavaScript', '.jsx': 'JavaScript', '.mjs': 'JavaScript',
        '.cjs': 'JavaScript', '.rs': 'Rust', '.go': 'Go', '.py': 'Python'}


def sha(data):
    return hashlib.sha256(data).hexdigest()


def digest(value):
    # Contract shared with corpus_driver.rs: sorted compact JSON, ASCII escaping.
    return sha(json.dumps(value, sort_keys=True, separators=(',', ':')).encode())


def write_new(path, value):
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open('x') as stream:
        json.dump(value, stream, sort_keys=True, indent=2)
        stream.write('\n')


def run(argv, cwd=None):
    return subprocess.run(list(map(str, argv)), cwd=cwd, capture_output=True, text=True)


def selections():
    bench = Path.home() / 'code/bench-repos'
    targets = [('redis', 'redis', 'src', ['.c', '.h']), ('cpython', 'cpython', 'Objects', ['.c', '.h']),
               ('leveldb', 'leveldb', '.', ['.cc', '.h']), ('leveldb_hpp_only', 'leveldb', '.', ['.h']),
               ('googletest', None, 'src', ['.cc']), ('guava', 'guava', 'guava/src/com/google/common', ['.java']),
               ('vitess_java', 'vitess', 'java', ['.java']), ('cockroach_java', 'cockroach', 'pkg/acceptance/testdata/java', ['.java'])]
    specs = [dict(lane=n, root=str(bench / repo) if repo else str(Path.home() / 'prism-evidence/issue-roi/529/scratch-googletest'),
                  scope=scope, extensions=ext, forced=n == 'leveldb_hpp_only',
                  excludes=['*third_party*'] if n.startswith('leveldb') else []) for n, repo, scope, ext in targets]
    corpora = tomllib.loads((REPO / 'eval/corpora.toml').read_text())['corpus']
    for name, ext in [('excalidraw-ts', ['.ts', '.tsx']), ('excalidraw-js', ['.js', '.jsx', '.mjs', '.cjs']),
                      ('ripgrep', ['.rs']), ('caddy', ['.go']), ('black', ['.py'])]:
        c = corpora[name]
        specs.append(dict(c, lane=name, root=str(Path(c['path']).expanduser()), scope='.', extensions=ext, forced=False))
    return specs


def configuration(lane, root, language):
    name = lane.split('_hpp')[0]
    inc = [root]
    defines = []
    generated = OUT / 'config' / name
    if name == 'redis':
        inc += [root / 'src', *sorted(p for p in (root / 'deps').iterdir() if p.is_dir()), root / 'deps/lua/src']
        defines = ['_DEFAULT_SOURCE', '_DARWIN_C_SOURCE']
    if name == 'cpython':
        inc += [generated, root / 'Include', root / 'Include/internal', root / 'Include/internal/mimalloc']
        defines = ['Py_BUILD_CORE']
    if name == 'leveldb':
        inc += [root / 'include', generated / 'include', generated,
                root / 'third_party/googletest/googletest/include', root / 'third_party/googletest/googlemock/include']
        defines = ['LEVELDB_PLATFORM_POSIX=1']
    if name == 'googletest':
        inc += [root / 'include']
    mode = 'c++' if language == 'Cpp' else 'c' if language == 'C' else None
    receipt = generated / 'receipt.json'
    artifacts = json.loads(receipt.read_text())['outputs'] if receipt.exists() else {}
    if receipt.exists():
        artifacts[str(receipt)] = sha(receipt.read_bytes())
    return dict(language_mode=mode, dialect='c++17' if mode == 'c++' else 'gnu11' if mode else None,
                includes=list(map(str, inc)), defines=defines, flags=['-Wno-everything'], generated=str(generated),
                artifacts=artifacts, configuration_status=('locked' if json.loads(receipt.read_text())['status'] == 0 else 'failed') if receipt.exists() else 'not-generated')


def lock_external(spec):
    root = Path(spec['root']).resolve()
    head = run(['git', '-C', root, 'rev-parse', 'HEAD'])
    if head.returncode or head.stdout.strip() != spec['pinned_sha']:
        raise ValueError('external commit mismatch')
    clean = run(['git', '--no-optional-locks', '-C', root, 'status', '--porcelain'])
    if clean.returncode or clean.stdout.strip():
        raise ValueError('external checkout is not clean')
    includes = [root / lib / 'include' for lib in ('googletest', 'googlemock')]
    if not all((p / h).is_file() for p, h in zip(includes, ('gtest/gtest.h', 'gmock/gmock.h'))):
        raise ValueError('external includes missing')
    return dict(root=str(root), git_head=head.stdout.strip(), includes=list(map(str, includes)),
                artifacts={str(p): sha(p.read_bytes()) for d in includes for p in sorted(d.rglob('*')) if p.is_file()})


def including_contexts(root, scope='Objects'):
    """Literal include graph; select real outer TUs, never synthesize fragment prerequisites."""
    parents = {}
    sources = sorted(p for p in (root / scope).rglob('*') if p.suffix in ('.c', '.h'))
    for p in sources:
        for target in re.findall(r'^\s*#\s*include\s*"([^"]+)"', p.read_text(errors='replace'), re.M):
            for base in (p.parent, root / scope, root):
                child = (base / target).resolve()
                if child.is_file():
                    parents.setdefault(child, set()).add(p)
                    break
    def outer(p):
        pending, seen, result = [p], set(), set()
        while pending:
            q = pending.pop()
            if q in seen:
                continue
            seen.add(q)
            if q in parents:
                pending.extend(parents[q])
            elif q.suffix == '.c':
                result.add(q.relative_to(root).as_posix())
        return sorted(result)
    return {p.relative_to(root).as_posix(): outer(p) for p in sources}


def freeze_lane(spec, blobs, grammar):
    root = Path(spec['root']).resolve()
    if not (root / spec['scope']).is_dir():
        raise ValueError(f'missing selection: {root}')
    head = run(['git', '-C', root, 'rev-parse', 'HEAD'])
    revision = head.stdout.strip() if head.returncode == 0 else None
    pin = spec.get('pinned_sha')
    source_manifest = spec.get('source_manifest')
    source_hashes = {}
    if source_manifest:
        sm = Path(source_manifest).expanduser()
        if sha(sm.read_bytes()) != spec['source_manifest_sha256']:
            raise ValueError('source manifest hash mismatch')
        source_hashes = dict((line.split('  ', 1)[1], line.split('  ', 1)[0]) for line in sm.read_text().splitlines())
    if pin and revision and not revision.startswith(pin):
        raise ValueError(f'git pin mismatch: {spec["lane"]}')
    files, skips = [], []
    contexts = including_contexts(root, 'Objects' if spec['lane'] == 'cpython' else 'src') if spec['lane'] in ('cpython', 'redis') else {}
    external = [lock_external(spec['external_googletest'])] if spec.get('external_googletest') else []
    inventory = scope_paths(root, spec['scope'])
    for path in inventory:
        name = path.name
        rel = path.relative_to(root).as_posix()
        data = source_bytes(path)
        h = sha(data)
        reason = 'suffix outside selection' if path.suffix not in spec['extensions'] else None
        if any(fnmatch.fnmatch(rel, pat) for pat in spec.get('excludes', [])):
            reason = 'selection exclude'
        if spec.get('reject_node_modules') and 'node_modules' in path.parts:
            reason = 'node_modules excluded'
        language = 'Cpp' if spec.get('forced') else LANG.get(path.suffix)
        row = dict(path=rel, bytes=len(data), sha256=h, language=language)
        blob = Path(blobs) / h
        blob.parent.mkdir(parents=True, exist_ok=True)
        if not blob.exists():
            blob.write_bytes(data)
        if reason:
            skips.append(dict(row, reason=reason, blob=str(blob)))
            continue
        refusal = production_skip(root, path, data)
        if refusal:
            raise ValueError(f'production skip: {rel}: {refusal}')
        if source_manifest and source_hashes.get(rel) != h:
            raise ValueError(f'source hash mismatch: {rel}')
        labeller = 'Cpp' if spec['lane'].startswith('leveldb') else language
        c = configuration(spec['lane'], root, labeller)
        for ext in external:
            c['includes'] += ext['includes']
        if external:
            c['external_inputs_sha256'] = digest(external)
        candidates = contexts.get(rel, [])
        if spec['lane'] in ('cpython', 'redis'):
            c['contexts'] = ([rel] + [p for p in candidates if p != rel]) if spec['lane'] == 'redis' else candidates or [rel]
            c['context'] = c['contexts'][0]
            c['prefix'] = str(root / 'Include/Python.h') if spec['lane'] == 'cpython' and not candidates and path.suffix == '.h' else None
            c['artifacts'].update({str(root / p): sha((root / p).read_bytes()) for p in c['contexts']})
            if c['prefix'] and Path(c['prefix']).is_file():
                c['artifacts'][c['prefix']] = sha(Path(c['prefix']).read_bytes())
        if spec['lane'] == 'redis' and name in ('cli_common.c', 'redis-cli.c', 'redis-benchmark.c'):
            # These tools request Hiredis's <sds.h> after sdscompat.h.
            c['includes'].insert(0, str(root / 'deps/hiredis'))
            c['artifacts'].update({str(p): sha(p.read_bytes()) for p in (root / 'deps/hiredis').glob('*.h')})
        row.update(blob=str(blob), labeller_language=labeller, config=c)
        files.append(row)
    if not files:
        raise ValueError(f'empty selection: {spec["lane"]}')
    body = dict(lane=spec['lane'], root=str(root), git_head=revision, pinned_sha=pin,
                revision_status='git' if revision else 'archive pin; no .git' if pin else 'UNKNOWN: no .git',
                grammar=grammar, census_scope='forced-selection' if spec.get('forced') else 'native-selection+hybrid-texts',
                census_rule='selected-only' if spec.get('forced') else 'production-hybrid: src/repo_loader/c_census.rs',
                forced=spec.get('forced', False), external_inputs=external, files=sorted(files, key=lambda f: f['path']),
                skips=sorted(skips, key=lambda f: f['path']), selection=spec,
                scope_inventory=sorted(p.relative_to(root).as_posix() for p in inventory))
    return dict(body, sha256=digest(body))


def verify_lane(lane):
    if digest({k: v for k, v in lane.items() if k != 'sha256'}) != lane['sha256']:
        raise ValueError('manifest hash mismatch')
    head = run(['git', '-C', lane['root'], 'rev-parse', 'HEAD'])
    revision = head.stdout.strip() if head.returncode == 0 else None
    if revision != lane['git_head']:
        raise ValueError('native commit mismatch')
    current = {p.relative_to(lane['root']).as_posix() for p in scope_paths(Path(lane['root']), lane['selection']['scope'])}
    added = sorted(current - set(lane.get('scope_inventory', [r['path'] for r in lane['files'] + lane['skips']])))
    if added:
        raise ValueError(f'selection scope added files (selection immutable): {added}')
    if revision:
        state = run(['git', '--no-optional-locks', '-C', lane['root'], 'status', '--porcelain', '--untracked-files=all'])
        if state.returncode or state.stdout.strip():
            raise ValueError(f'native checkout is not clean: {state.stdout}')
    for ext in lane.get('external_inputs', []):
        head = run(['git', '-C', ext['root'], 'rev-parse', 'HEAD'])
        if head.returncode or head.stdout.strip() != ext['git_head']:
            raise ValueError('external commit mismatch')
        current = {str(p) for d in ext['includes'] for p in Path(d).rglob('*') if p.is_file()}
        if current != set(ext['artifacts']):
            raise ValueError('external configuration hash inventory mismatch')
        for path, expected in ext['artifacts'].items():
            if sha(Path(path).read_bytes()) != expected:
                raise ValueError(f'configuration hash mismatch: {path}')
    for row in lane['files'] + lane['skips']:
        if sha(source_bytes(Path(lane['root']) / row['path'])) != row['sha256']:
            raise ValueError(f'source hash mismatch: {row["path"]}')
        if 'blob' in row and sha(Path(row['blob']).read_bytes()) != row['sha256']:
            raise ValueError(f'snapshot hash mismatch: {row["path"]}')
        for path, expected in row.get('config', {}).get('artifacts', {}).items():
            if purge_allowed(path, expected):
                continue
            if sha(Path(path).read_bytes()) != expected:
                raise ValueError(f'configuration hash mismatch: {path}')


def compare_identity(before, after):
    if any(before[k] != after[k] for k in KEY):
        raise ValueError('observation identity mismatch')


def configure(lane):
    """Commands and outputs are locked separately; never infer success from partial output."""
    root = Path(lane['root'])
    c = lane['files'][0]['config']
    dest = Path(c['generated'])
    dest.mkdir(parents=True, exist_ok=False)
    command = ([root / 'configure', '--without-ensurepip'] if lane['lane'] == 'cpython' else
               ['cmake', '-S', root, '-B', dest, '-DLEVELDB_BUILD_TESTS=OFF', '-DLEVELDB_BUILD_BENCHMARKS=OFF']
               if lane['lane'].startswith('leveldb') else None)
    result = run(command, dest) if command else None
    outputs = {str(p): sha(p.read_bytes()) for p in sorted(dest.rglob('*')) if p.is_file()}
    receipt = dict(command=list(map(str, command or [])), cwd=str(dest), status=result.returncode if result else 0,
                   stdout=result.stdout if result else '', stderr=result.stderr if result else '', outputs=outputs,
                   compiler=run(['clang', '--version']).stdout, generator_sha256=sha(Path(__file__).read_bytes()))
    write_new(dest / 'receipt.json', receipt)
    return receipt


def coverage(lane, dest):
    verify_lane(lane)
    rows = []
    for f in lane['files']:
        c = f['config']
        if not c['language_mode']:
            rows.append(dict(path=f['path'], status='not-C-family; Java syntactic oracle separate'))
            continue
        if c.get('configuration_status') != 'locked':
            rows.append(dict(path=f['path'], status='unconfigured'))
            continue
        argv = ['clang', '-x', c['language_mode'], '-std=' + c['dialect'], *c['flags']]
        argv += ['-I' + p for p in c['includes']] + ['-D' + d for d in c['defines']]
        if c.get('prefix'):
            argv += ['-include', c['prefix']]
        source = Path(lane['root']) / f['path']
        # Headers are context TUs; their #include maps tokens back to unchanged original bytes.
        context = Path(dest) / (f['sha256'] + ('.cpp' if c['language_mode'] == 'c++' else '.c'))
        context.parent.mkdir(parents=True, exist_ok=True)
        context.write_text('#include ' + json.dumps(str(source)) + '\n')
        attempts = []
        for candidate in c.get('contexts', [f['path']]):
            target = Path(lane['root']) / candidate if candidate != f['path'] else context if source.suffix == '.h' else source
            command = [*argv, '-H', '-fsyntax-only', str(target)]
            r = run(command, lane['root'])
            reached = target == source or any(line.lstrip('. ').strip() == str(source) for line in r.stderr.splitlines())
            status = 'missing header' if 'file not found' in r.stderr else 'compile error' if r.returncode else 'clean' if reached else 'context not reached'
            closure = include_closure(r.stderr, target, lane['root'])
            if c.get('prefix'):
                closure[c['prefix']] = sha(Path(c['prefix']).read_bytes())
            accounting = dict(active_lines=None, active_line_numbers=None, label_tu=str(target),
                              total_lines=len(source.read_bytes().splitlines()), include_closure=closure,
                              compile_clean=status == 'clean')
            if status == 'clean':
                pp_command = [*argv, '-E', str(target)]
                pp = run(pp_command, lane['root'])
                lines = active_lines(pp.stdout, source, lane['root']) if pp.returncode == 0 else None
                accounting.update(active_lines=len(lines) if lines is not None else None, active_line_numbers=lines,
                                  preprocess=dict(command=pp_command, returncode=pp.returncode, diagnostics=pp.stderr))
                status = 'preprocess error' if pp.returncode else 'clean' if lines else 'clean-but-inactive'
            attempts.append(dict(command=command, status=status, returncode=r.returncode, diagnostics=r.stderr,
                                 **accounting, first_diagnostic=next((line for line in r.stderr.splitlines() if 'error:' in line), status)))
            if status == 'clean':
                break
        chosen = next((a for a in attempts if a['status'] == 'clean'),
                      next((a for a in attempts if a['status'] == 'clean-but-inactive'), attempts[0]))
        target = Path(chosen['command'][-1])
        row = dict(path=f['path'], **chosen, attempts=attempts, cwd=lane['root'], context_sha256=sha(target.read_bytes()),
                   source_map=dict(context=str(target), original=str(source), original_sha256=f['sha256']))
        row['first_diagnostic'] = attempts[0]['first_diagnostic']
        rows.append(row)
    for f, row in zip(lane['files'], rows):
        row.setdefault('first_diagnostic', row['status'])
        row.setdefault('active_lines', None)
        row.setdefault('total_lines', len((Path(lane['root']) / f['path']).read_bytes().splitlines()))
        row.setdefault('label_tu', None)
    return dict(lane=lane['lane'], manifest=lane['sha256'], compiler=run(['clang', '--version']).stdout,
                clean=sum(r['status'] == 'clean' for r in rows), total=len(rows), files=rows,
                compile_clean_upper_bound=sum(any(a['compile_clean'] for a in r.get('attempts', [])) for r in rows),
                strata=strata(lane['files'], rows),
                occurrence_mapping='UNVERIFIED: S0e active-region/original-byte labeller required; clean files alone give no truth credit')


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('command', choices=['freeze', 'verify', 'configure', 'coverage', 'compare'])
    p.add_argument('--selection', type=Path)
    p.add_argument('--manifest', type=Path)
    p.add_argument('--lane')
    p.add_argument('--out', type=Path, required=True)
    p.add_argument('--other', type=Path)
    p.add_argument('--coverage', type=Path, help='verify saved per-TU include closures as well as the frozen selection')
    p.add_argument('--leveldb-googletest', type=Path, help='read-only external checkout at the locked LevelDB submodule commit')
    a = p.parse_args()
    if a.command == 'freeze':
        specs = json.loads(a.selection.read_text()) if a.selection else selections()
        if a.leveldb_googletest:
            for spec in specs:
                if spec['lane'].startswith('leveldb'):
                    spec['external_googletest'] = dict(root=str(a.leveldb_googletest.resolve()), pinned_sha='a35bc7693c117a048152beeb34f6aac354b9423f')
        grammar = sha((REPO / 'Cargo.lock').read_bytes())
        lanes = [freeze_lane(s, a.out.parent / 'blobs', grammar) for s in specs]
        write_new(a.out, dict(schema=1, lanes=lanes, cargo_lock=grammar, census_driver_sha256=sha(CENSUS.read_bytes()),
                              corpora_toml_sha256=sha((REPO / 'eval/corpora.toml').read_bytes())))
    elif a.command == 'compare':
        before = [json.loads(l) for l in a.manifest.read_text().splitlines()]
        after = [json.loads(l) for l in a.other.read_text().splitlines()]
        if not before or len(before) != len(after):
            raise ValueError('incomplete observation population')
        for b, c in zip(before, after):
            compare_identity(b, c)
        write_new(a.out, dict(files=len(before), identity='equal', observations_equal=before == after))
    else:
        lanes = json.loads(a.manifest.read_text())['lanes']
        if a.lane and not any(l['lane'] == a.lane for l in lanes):
            raise ValueError('unknown lane')
        for lane in lanes:
            if a.lane and lane['lane'] != a.lane:
                continue
            verify_lane(lane)
            if a.coverage:
                verify_coverage(lane, json.loads((a.coverage / (lane['lane'] + '.json')).read_text()))
            if a.command == 'configure':
                configure(lane)
            if a.command == 'coverage':
                write_new(a.out / (lane['lane'] + '.json'), coverage(lane, a.out / 'contexts'))
        if a.command == 'verify':
            write_new(a.out, dict(verified={l['lane']: l['sha256'] for l in lanes if not a.lane or l['lane'] == a.lane}))


if __name__ == '__main__':
    main()
