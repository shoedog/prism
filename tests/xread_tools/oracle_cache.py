"""Content-addressed storage for projected X-READ inspections."""
import ast
import fcntl
from functools import lru_cache
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import sys
import tempfile

from corpus_manifest import digest, sha
from fixture_root import fixture_root
from oracle_pool import invalid_receipt
import truth_cindex
from truth_cache_provenance import CacheAudit, bound_failures

HERE = Path(__file__).resolve().parent
FIELDS = ('inspection', 'line_breaks', 'status', 'mapped', 'labels', 'reason', 'oracle_binary', 'argv', 'configuration',
          'diagnostics', 'returncode', 'constant_argv', 'constant_diagnostics', 'constant_returncode',
          'conditional_refusal', 'nonvariable_refusal', 'nonvariable_oracle', 'constant_attempts')


def module_hashes(directory=HERE):
    """Follow local import edges, including imports inside classifier functions."""
    pending = [directory/'frame_labeller.py', directory/'fixture_oracle.py', *directory.glob('truth*.py')]
    hashes = {}
    while pending:
        path = pending.pop()
        if path.name in hashes:
            continue
        data = path.read_bytes()
        hashes[path.name] = sha(data)
        for node in ast.walk(ast.parse(data, filename=str(path))):
            names = ([alias.name for alias in node.names] if isinstance(node, ast.Import)
                     else [node.module] if isinstance(node, ast.ImportFrom) and node.module else [])
            for name in names:
                local = directory/(name.split('.')[0] + '.py')
                if local.is_file():
                    pending.append(local)
    return hashes


def identity(libclang=None):
    return digest(dict(modules=module_hashes(), libclang=truth_cindex.library_identity() if libclang is None else libclang,
                       python=sys.version, interpreter=sys.executable, XREAD_LIBCLANG=os.environ.get('XREAD_LIBCLANG')))


def file_hash(path):
    h = hashlib.sha256()
    with open(path, 'rb') as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b''):
            h.update(chunk)
    return h.hexdigest()


@lru_cache(maxsize=8192)
def observed_hash(path, signature):
    return file_hash(path)


def live_hash(path):
    st = os.stat(path)
    return observed_hash(os.path.abspath(path), (st.st_dev, st.st_ino, st.st_size, st.st_mtime_ns, st.st_ctime_ns))


def compiler_inputs(root, version):
    # --version runs in the caller's cwd; the AST and overlay run in lane.root.
    paths = set()
    for cwd in (Path.cwd(), root):
        search = os.pathsep.join(str(cwd / p) for p in os.get_exec_path())
        driver = shutil.which('clang', path=search)
        if not driver:
            raise FileNotFoundError('clang')
        paths.add(str(Path(driver).resolve()))
    for line in version.splitlines():
        if line.startswith('InstalledDir: '):
            paths.add(str((Path(line.removeprefix('InstalledDir: ')) / 'clang').resolve()))
    names = ('DEVELOPER_DIR', 'TOOLCHAINS', 'SDKROOT', 'CPATH', 'C_INCLUDE_PATH',
             'CPLUS_INCLUDE_PATH', 'MACOSX_DEPLOYMENT_TARGET', 'COMPILER_PATH',
             'CCC_OVERRIDE_OPTIONS', 'SOURCE_DATE_EPOCH', 'LANG', 'LC_ALL', 'LC_MESSAGES')
    return dict(binaries={p:live_hash(p) for p in paths}, environment={n:os.environ.get(n) for n in names})


def canonical(payload):
    return json.dumps(payload, sort_keys=True, separators=(',', ':')).encode()


def normalized(payload):
    # clang's JSON node IDs are process-local addresses. Preserve batch order,
    # membership and retry identity while comparing only these pointer slots.
    if 'constant_attempts' in payload:
        ids = {}
        def condition(node):
            if isinstance(node, str) and re.fullmatch(r'0x[0-9a-fA-F]+', node):
                return {'node': ids.setdefault(node, len(ids))}
            return node
        payload = dict(payload, constant_attempts=[
            dict(a, conditions=[condition(node) for node in a['conditions']])
            for a in payload['constant_attempts']])
    root = re.escape(os.fsencode(tempfile.gettempdir()).rstrip(b'/'))
    prefixes = rb'xread-(?:constant|hidden|requires-scope|requires-expression)-'
    pattern = rb'(?<![^\s"\'=])(' + root + rb'/' + prefixes + rb')[a-z0-9_]{8}(?=/|["\'\s]|$)'
    return re.sub(pattern, rb'\g<1><TEMP>', canonical(payload))


DEFAULT_FRESH_SAMPLE = 16
# S0e source-hashes.json and receipt-hashes.json bind the audited native helper.
# A replacement executable can consult additional files or the clock.
JAVA_HELPER = '577ce7f5568a4592ab3e9e0bb28d49279b61b9251932750d9060495c594f6901'


def run_report(stage, pin, oracle_identity, cache):
    return dict(stage=stage, lock_sha256=pin, oracle_identity=oracle_identity,
                counts=cache.counts if cache else {}, fresh_sample=cache.fresh if cache else
                dict(files=[], verdict='cache-disabled'))


def request(lane, file, coverage, classify, row):
    language = file.get('labeller_language')
    fields = ('path', 'sha256', 'config', 'labeller_language', 'frozen_l1_fixture', 's5_fixture_update')
    return dict(lane={k: lane[k] for k in ('lane', 'root') if k in lane},
                file={k: file[k] for k in fields if k in file}, classify=classify, coverage_row=row,
                coverage={k: coverage[k] for k in ('compiler',) if k in coverage and language in ('C', 'Cpp')})


def projected(req):
    """Keep propagation of fatal worker errors. Recoverable exceptions retain their original reason."""
    import fixture_oracle
    import frame_labeller
    lane, file = req['lane'], req['file']
    audit = CacheAudit(req)
    try:
        if file.get('frozen_l1_fixture'):
            result = fixture_oracle.inspect(lane, file, req['classify'])
        elif req['coverage_row'] is None:
            return invalid_receipt(KeyError(file['path'])), True
        else:
            result = frame_labeller.inspect(lane, file, req['coverage'], req['classify'],
                                            coverage_row=req['coverage_row'], cache_audit=audit)
            from java_inspection import bind
            result = bind(result,lane,file,req['classify'])
    except OSError as error:
        return invalid_receipt(error), False
    except (KeyError, ValueError) as error:
        language = file.get('labeller_language')
        unsupported = (isinstance(error, KeyError) and language not in ('C','Cpp','Java')
                       and error.args == (language,))
        return invalid_receipt(error), unsupported or str(error) in ('missing frame configuration', 'labeller mode mismatch')
    reason = result.get('reason')
    row = req['coverage_row']
    cacheable = (result['status'] == 'valid' or reason in ('unconfigured', 'no mapped tokens',
                 'unsupported Java or missing syntactic oracle') or row and reason == row.get('status'))
    if result.get('returncode'):
        cacheable = reason == 'compiler error; partial AST refused'
    if 'nonvariable_refusal' in result and not audit.bound_nonvariable:
        cacheable = False
    if (cacheable and not audit and result.get('argv') and
            (result.get('returncode') or result.get('nonvariable_refusal') or result.get('constant_returncode'))):
        audit.check_inputs(result['argv'], attempt=result)
    cacheable = cacheable and not audit and bound_failures(req, result, audit.confirmed)
    return {k: result[k] for k in FIELDS if k in result}, bool(cacheable)


@lru_cache(maxsize=None)
def fixture_inputs(root, case):
    # Frozen reference data is fixed for the lifetime of a worker process.
    return dict(root=str(root), positions=file_hash(root/'positions.jsonl'),
                originals={ext: file_hash(root/(case+ext)) for ext in ('.c', '.cpp', '.java')
                           if (root/(case+ext)).is_file()})


class CacheError(ValueError):
    pass


class OracleCache:
    def __init__(self, directory, oracle_identity=None):
        self.directory = Path(directory)
        self.identity = oracle_identity or identity()
        self.counts = {}
        self.fresh = dict(files=[], verdict='not-run')
        self.implementation = digest([file_hash(__file__),file_hash(HERE/"java_inspection.py")])
        self.java = None
        binary = os.environ.get('XREAD_TRUTH_JAVA')
        if binary:
            try:
                # inspect hashes the supplied argument. exec also searches PATH for a bare name.
                path = Path(binary).resolve()
                invoked = Path(shutil.which(binary) or binary).resolve()
                binary_sha = file_hash(path)
                self.java = dict(argument=binary, bytes=binary_sha, invoked=dict(path=str(invoked),
                                 sha256=binary_sha if path == invoked else file_hash(invoked),
                                 executable=os.access(invoked, os.X_OK)))
            except OSError:
                self.java = dict(unavailable=binary)

    def key(self, req, *, reusable=False):
        file = req['file']
        try:
            root = Path(req['lane']['root'])
            source = (root/file['path']).read_bytes()
            if sha(source) != file['sha256']:
                return None
            inputs = dict(oracle_identity=self.identity, implementation=self.implementation, request=req)
            if not root.is_absolute():
                inputs['resolved_root'] = str(root.resolve())
            if file.get('frozen_l1_fixture'):
                inputs['fixture'] = fixture_inputs(fixture_root(), file['frozen_l1_fixture'])
            elif file.get('labeller_language') == 'Java':
                inputs['java'] = self.java
                if reusable and self.java and b'\\u' not in source:
                    helper = self.java.get('invoked', {})
                    if helper.get('sha256') != JAVA_HELPER or not helper.get('executable'):
                        return None
            elif file.get('labeller_language') in ('C', 'Cpp'):
                # constant_argv contains <actual temp root>/xread-constant-*/overlay.json.
                inputs['temp_root'] = tempfile.gettempdir()
                row = req['coverage_row'] or {}
                config = file.get('config') or {}
                if row.get('status') == 'clean' and config.get('configuration_status') == 'locked':
                    inputs['driver'] = compiler_inputs(root, req['coverage']['compiler'])
                    if reusable:
                        dependencies = {**config.get('artifacts', {}), **row['include_closure'],
                                        row['label_tu']: row['context_sha256']}
                        if any(live_hash(p) != expected for p, expected in dependencies.items()):
                            return None
                # inspect opens the recorded paths in Python before running clang in lane.root.
                paths = [*config.get('artifacts', {}), *row.get('include_closure', {})]
                if row.get('label_tu'):  # controller fix: fixture rows carry label_tu=None
                    paths.append(row['label_tu'])
                if any(not os.path.isabs(p) for p in paths):
                    inputs['cwd'] = os.getcwd()
            return digest(inputs)
        except (AttributeError, KeyError, OSError, UnicodeError):
            # An unavailable input delegates to the original inspection and its refusal rules.
            return None

    def read(self, key):
        path = self.directory/(key+'.json')
        try:
            raw = path.read_bytes()
        except FileNotFoundError:
            if path.is_symlink():
                raise CacheError(f'broken oracle cache entry: {path}')
            return None
        try:
            def unique(pairs):
                obj = dict(pairs)
                if len(obj) != len(pairs):
                    raise ValueError('duplicate JSON field')
                return obj
            entry = json.loads(raw, object_pairs_hook=unique)
            if not isinstance(entry, dict) or entry.keys() != {
                    'key', 'payload', 'payload_sha256', 'request', 'request_sha256'}:
                raise ValueError('invalid cache envelope')
            if (entry['key'] != key or digest(entry['payload']) != entry['payload_sha256']
                    or digest(entry['request']) != entry['request_sha256']):
                raise ValueError('key or checksum mismatch')
            payload = entry['payload']
            if (payload.keys() - set(FIELDS) or not isinstance(payload['status'], str)
                    or not isinstance(payload['labels'], list) or not isinstance(payload['mapped'], list)):
                raise ValueError('invalid payload')
            if 'constant_attempts' in payload:
                if not isinstance(payload['constant_attempts'], list):
                    raise ValueError('invalid constant attempts')
                for a in payload['constant_attempts']:
                    if (a.keys() != {'conditions','argv','diagnostics','returncode'} or
                            not isinstance(a['conditions'], list) or not isinstance(a['argv'], list) or
                            not isinstance(a['diagnostics'], str) or type(a['returncode']) is not int):
                        raise ValueError('invalid constant attempt')
        except (AttributeError, KeyError, TypeError, ValueError) as error:
            raise CacheError(f'invalid oracle cache entry {path}: {error}') from error
        return entry

    def publish(self, key, req, payload):
        directory = self.directory
        directory.mkdir(parents=True, exist_ok=True)
        entry = dict(key=key, request=req, request_sha256=digest(req), payload=payload,
                     payload_sha256=digest(payload))
        fd = os.open(directory, os.O_RDONLY)
        try:
            with tempfile.NamedTemporaryFile(dir=directory, delete=False) as scratch:
                path = Path(scratch.name)
                try:
                    scratch.write(canonical(entry))
                    scratch.flush()
                    fcntl.flock(fd, fcntl.LOCK_EX)
                    prior = self.read(key)
                    if prior is None:
                        os.replace(path, directory/(key+'.json'))
                    elif prior['request'] != req or normalized(prior['payload']) != normalized(payload):
                        raise CacheError(f'oracle cache drift: {key}')
                finally:
                    path.unlink(missing_ok=True)
        finally:
            os.close(fd)

    def lookup(self, key, req):
        if not key:
            return None
        entry = self.read(key)
        if entry is not None and entry['request'] != req:
            raise CacheError(f'oracle cache request mismatch: {key}')
        return entry

    def inspect(self, lane, file, coverage, classify, row):
        req = request(lane, file, coverage, classify, row)
        key = self.key(req, reusable=True)
        entry = self.lookup(key, req)
        if entry is not None:
            return entry['payload'], 'hits'
        payload, cacheable = projected(req)
        if key and cacheable:
            self.publish(key, req, payload)
        return payload, 'misses'

    def count(self, phase, event):
        counters = self.counts.setdefault(phase, dict(hits=0, misses=0))
        counters[event] += 1

    def verify_selected(self, selected, lanes, coverage, pin, count):
        if count < 0:
            raise ValueError('--fresh-sample must be nonnegative')
        files = {(r['key']['lane'], r['key']['path']) for r in selected}
        chosen = sorted(files, key=lambda f: (digest([818, pin, *f]), f))[:count]
        self.fresh = dict(files=[list(f) for f in chosen], verdict='pending')
        if not chosen:
            self.fresh['verdict'] = 'empty'
            return
        frames = {l['lane']:l for l in lanes}
        inputs = {(l['lane'], f['path']):f for l in lanes for f in l['files']}
        covered = {(name, r['path']):r for name, c in coverage.items() for r in c['files']}
        drift = []
        for name, path in chosen:
            for classify in (False, True):
                req = request(frames[name], inputs[name, path], coverage[name], classify, covered.get((name, path)))
                key = self.key(req, reusable=True)
                entry = self.lookup(key, req)
                mode = 'labels' if classify else 'geometry'
                self.count('fresh-reference-'+mode, 'misses' if entry is None else 'hits')
                expected = projected(req)[0] if entry is None else entry['payload']
                fresh, _ = projected(req)
                self.count('fresh-inspection-'+mode, 'misses')
                if normalized(expected) != normalized(fresh):
                    drift.append([name, path, mode])
        if drift:
            self.fresh.update(verdict='oracle cache drift', differences=drift)
            raise CacheError(f'oracle cache drift: {json.dumps(drift)}')
        self.fresh['verdict'] = 'pass'

    def verify_directory(self, sample):
        if not self.directory.is_dir():
            raise CacheError(f'missing oracle cache: {self.directory}')
        keys = sorted(p.relative_to(self.directory) for p in self.directory.rglob('*.json'))
        if not keys:
            raise CacheError('no oracle cache entries to verify')
        if sample != 'all':
            count = int(sample)
            if count < 1:
                raise ValueError('--sample must be positive or all')
            keys = sorted(keys, key=lambda k: (digest([818, str(k)]), k))[:count]
        drift = []
        for path in keys:
            key = path.stem
            if path.parent != Path('.'):
                raise CacheError(f'unexpected oracle cache entry location: {path}')
            entry = self.read(key)
            if entry is None:
                raise CacheError(f'oracle cache entry disappeared: {key}')
            req = entry['request']
            stale = self.key(req, reusable=True) != key
            if not stale:
                fresh, reusable = projected(req)
                stale = not reusable or normalized(fresh) != normalized(entry['payload'])
            if stale:
                drift.append([req['lane'].get('lane'), req['file']['path'], req['classify'], key])
        if drift:
            raise CacheError(f'oracle cache drift: {json.dumps(drift)}')
        return dict(verified=len(keys), keys=[p.stem for p in keys], verdict='pass', oracle_identity=self.identity)
