"""Reproduce the S7 compiler inventory, retaining types and conversions at each conditional."""
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys

HERE = Path(__file__).resolve().parent
CPP = ['clang++','-std=gnu++20','-fsyntax-only','-Wno-everything','-Xclang','-ast-dump=json']
C = ['clang','-x','c','-std=gnu17','-fsyntax-only','-Wno-everything','-Xclang','-ast-dump=json']


def source(key):
    lang, stem = key.split('/')
    if key == 'cpp/s02_scope':
        return HERE.parents[1]/'fixtures/dfg_xread/cpp/s02_scope.cpp'
    return HERE/f'{stem}.{lang}'


def nodes(n, parent=None):
    if 'kind' in n:
        yield n, parent
    for child in n.get('inner', []):
        yield from nodes(child, parent if n['kind']=='ParenExpr' else n)


def describe(node):
    return ' '.join(str(v) for v in (node['kind'],node.get('opcode'),node.get('castKind'),
                                      node.get('type',{}).get('qualType'),node.get('valueCategory')) if v)


DISCARDED = ('cpp/ctor', 'cpp/direct', 'cpp/gnu', 'cpp/qualified',
             'cpp/newtype', 'cpp/attr', 'cpp/gnukey', 'cpp/mod',
             'cpp/defaults', 'cpp/member', 'cpp/outofline', 'cpp/qmember', 'cpp/fptr',
             'cpp/declsuffix', 'cpp/typed', 'cpp/boundok', 'cpp/aliasok', 'cpp/templatealias',
             'cpp/alignment', 'cpp/ext', 'cpp/offsetcall', 'cpp/declchain', 'cpp/macrochain',
             'cpp/m1', 'cpp/m3', 'cpp/opened')
# Active-only controls. Their disabled ASTs prove erasure, without making
# claims about the raw grammar or removal on a rewritten source twin.
STANDALONE = ('cpp/offsetok', 'cpp/free', 'cpp/ctorparam', 'cpp/m2',
              'cpp/proxy', 'cpp/paste', 'cpp/multi', 'cpp/headerhead')
DISABLED = DISCARDED + STANDALONE


def inspect(key, guard, output, *, no_drop=False):
    path = source(key)
    src = path.read_bytes()
    cpp = key.startswith('cpp/')
    flags = ['-DNO_DROP'] if no_drop else []
    result = subprocess.run(guard + (CPP if cpp else C) + flags + [path], capture_output=True)
    if output:
        prefix = output/(key.replace('/', '-') + ('-no-drop' if no_drop else ''))
        prefix.with_suffix('.ast').write_bytes(result.stdout)
        prefix.with_suffix('.warnings').write_bytes(result.stderr)
    if not cpp:
        if result.returncode == 0 or b'expression is not assignable' not in result.stderr:
            raise ValueError(f'{key}: expected a C lvalue diagnostic')
        return ['C: expression is not assignable']
    if result.returncode:
        raise ValueError(result.stderr.decode())
    root = json.loads(result.stdout)
    found = []
    for node, parent in nodes(root):
        if node['kind'] not in ('ConditionalOperator','BinaryConditionalOperator'):
            continue
        start = node['range']['begin']
        if 'includedFrom' in start:
            continue
        cond = node['inner'][0]
        parts = [describe(n) for n,_ in nodes(cond) if n['kind']!='ParenExpr']
        if key.endswith(('/operators','/minus')):
            allowed = {'UnaryOperator','BinaryOperator','CompoundAssignOperator','DeclRefExpr',
                       'ImplicitCastExpr','IntegerLiteral','CharacterLiteral','FloatingLiteral',
                       'CXXBoolLiteralExpr','CXXNullPtrLiteralExpr','ParenExpr'}
            if any(n['kind'] not in allowed or n.get('castKind')=='UserDefinedConversion'
                   for n,_ in nodes(cond)):
                raise ValueError(f'{key}: non-builtin condition {parts}')
        location = 'spellingLoc' if key in STANDALONE else 'expansionLoc'
        loc = start.get(location, start)['offset']
        end = cond['range']['end']
        end = end.get(location, end)
        text = src[loc:end['offset']+end['tokLen']].decode()
        row = [loc, text, describe(parent), describe(node), parts]
        if row not in found:
            found.append(row)
    if key in DISABLED and not no_drop:
        if found:
            raise ValueError(f'{key}: discarding macro left a conditional')
        return []
    if not found and not key.endswith('/c12'):
        raise ValueError(f'{key}: missing conditional')
    if key.endswith('/operators') and len(found) != 60:
        raise ValueError('operator enumeration drift')
    if key.endswith('/compare') and not any('CXXOperatorCallExpr' in str(r[-1]) for r in found):
        raise ValueError('missing overloaded comparison')
    return found


def render(guard, output=None):
    frames = json.loads((HERE/'witness-owners.json').read_text())
    removals = json.loads((HERE/'removals.json').read_text())
    version = subprocess.check_output(guard+['clang++','--version'],text=True).splitlines()[0]
    lines = ['{', '  "compiler": '+json.dumps(version)+',', '  "cpp": '+json.dumps(CPP)+',',
             '  "c": '+json.dumps(C)+',',
             '  "columns": ["offset","condition","parent","conditional","condition AST in preorder"],',
             '  "cases": {']
    cases = []
    disabled = {}
    actual = {}
    for key, frame in frames.items():
        evidence = inspect(key,guard,output)
        actual[key] = evidence
        if key in DISABLED:
            disabled[key] = inspect(key,guard,output,no_drop=True)
        if frame['sha256'] != sha256(source(key).read_bytes()).hexdigest():
            raise ValueError('source drift '+key)
        for ident in removals:
            if ident.split('@')[0] != key:
                continue
            at = int(ident.split('@')[1])
            if not any(lo <= at < lo+len(text.encode()) and parent.startswith('BinaryOperator = ')
                       and parent.endswith(' lvalue') and target.endswith(' lvalue')
                       and any(v.startswith('DeclRefExpr ') for v in parts)
                       for lo,text,parent,target,parts in evidence):
                raise ValueError(f'{ident}: no enclosing builtin assignment {evidence}')
        cases.append('    '+json.dumps(key)+': [\n'+',\n'.join('      '+json.dumps(v) for v in evidence)+'\n    ]')
    if set(disabled) != set(DISABLED):
        raise ValueError('missing -DNO_DROP arm')
    for key in DISCARDED:
        if actual.get(key+'_keep') != disabled[key]:
            raise ValueError(f'{key}: -DNO_DROP twin drift')
    for key in STANDALONE:
        rows = disabled[key]
        if len(rows) != 1 or rows[0][:2] != [source(key).read_bytes().index(b'c ?'), 'c'] or rows[0][2:4] != ['BinaryOperator = int lvalue',
                                               'ConditionalOperator int lvalue']:
            raise ValueError(f'{key}: disabled store drift {rows}')
    return '\n'.join(lines+ [',\n'.join(cases),'  },','  "standalone_disabled": ' +
                       json.dumps({k:disabled[k] for k in STANDALONE}, sort_keys=True),'}', ''])


if __name__=='__main__':
    if len(sys.argv)==1:
        print(render([]),end='')
    else:
        folder = Path(sys.argv[2])
        folder.mkdir()
        if render([sys.argv[1],'8'],folder) != (HERE/'verdicts.json').read_text():
            raise ValueError('compiler verdict drift')
        print('S7 compiler inventory verified')
