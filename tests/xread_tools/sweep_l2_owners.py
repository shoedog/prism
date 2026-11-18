"""Static grammar sweep only: no Prism binary, DFG, navigation, or span extraction.

Load controller-supplied grammar libraries built from Cargo.lock's cached C sources.
The name projection mirrors languages/mod.rs for C/Cpp/Java; the owner query is
read directly from queries.rs. Native tests remain the authority for DFG binding.
"""
import argparse
from collections import Counter, defaultdict
import ctypes
import json
from pathlib import Path
import re
import warnings


def languages(folder):
    from tree_sitter import Language
    result = {}
    for name in ('c', 'cpp', 'java'):
        lib = ctypes.CDLL(str(Path(folder).resolve()/(name+'.dylib')))
        entry = getattr(lib, 'tree_sitter_'+name); entry.restype = ctypes.c_void_p
        with warnings.catch_warnings():
            warnings.simplefilter('ignore', DeprecationWarning)
            result[name] = Language(entry())
    return result


def walk(root):
    stack = [root]
    while stack:
        node = stack.pop(); yield node
        stack.extend(reversed(node.named_children))


def declarator_name(n):
    if n.type in ('identifier', 'field_identifier'): return n
    if n.type == 'qualified_identifier':
        ids = [c for c in n.children if c.type in ('identifier', 'template_function')]
        return ids[-1] if ids else None
    if n.type == 'destructor_name':
        return next((c for c in n.children if c.type == 'identifier'), None)
    inner = n.child_by_field_name('declarator')
    if inner is not None: return declarator_name(inner)
    for c in n.children:
        if c.type in ('identifier', 'field_identifier'): return c
        if c.type in ('pointer_declarator', 'function_declarator', 'array_declarator',
                      'parenthesized_declarator', 'reference_declarator'):
            found = declarator_name(c)
            if found is not None: return found


def owner_name(n, language):
    if language == 'java': return n.child_by_field_name('name')
    if n.type == 'template_declaration':
        n = next((c for c in n.children if c.type == 'function_definition'), None)
        if n is None: return None
    d = n.child_by_field_name('declarator')
    return declarator_name(d) if d is not None else None


def inspect(source, language, grammar, query_source):
    from tree_sitter import Parser
    root = Parser(grammar).parse(source).root_node
    if hasattr(grammar, 'query'):
        nodes = grammar.query(query_source).captures(root).get('func', [])
    else:
        from tree_sitter import Query, QueryCursor
        nodes = QueryCursor(Query(grammar, query_source)).captures(root).get('func', [])
    nodes.sort(key=lambda n: (n.start_byte, -n.end_byte))
    owners = [(n, owner_name(n, language)) for n in nodes]
    owners = [(n, source[name.start_byte:name.end_byte].decode()) for n, name in owners if name is not None]
    groups = defaultdict(list); lines = defaultdict(list)
    for n, name in owners:
        groups[(name, n.start_point.row+1)].append(n)
        lines[n.start_point.row+1].append(n)
    collisions = []
    for (name, line), ns in groups.items():
        if len(ns)<2: continue
        template = len(ns)==2 and ns[0].type=='template_declaration' and ns[1].type=='function_definition' and ns[1].parent==ns[0]
        disjoint = all(a.end_byte<=b.start_byte for a,b in zip(ns, ns[1:]))
        collisions.append(dict(name=name, line=line, disposition='template-pair' if template else 'byte-disjoint' if disjoint else 'AMBIGUOUS'))
    kinds = Counter(n.type for n in walk(root))
    return dict(parse_error=root.has_error, queried=len(nodes), owners=[dict(kind=n.type, start=n.start_byte, end=n.end_byte,
        name=name, line=n.start_point.row+1, nested=any(a.start_byte<=n.start_byte and n.end_byte<=a.end_byte and a!=n for a,_ in owners)) for n,name in owners],
        collisions=collisions, multiple_owner_lines=[line for line,ns in lines.items() if len(ns)>1],
        zero_byte_owners=sum(n.start_byte==n.end_byte for n,_ in owners),
        forms={k:v for k,v in kinds.items() if k in ('static_initializer','lambda_expression','constructor_declaration','compact_constructor_declaration','template_declaration')},
        instance_initializers=sum(n.type=='block' and n.parent is not None and n.parent.type=='class_body' for n in walk(root)),
        anonymous_classes=sum(n.type=='class_body' and n.parent is not None and n.parent.type=='object_creation_expression' for n in walk(root)))


def sweep(root, grammars, repo):
    from corpus_manifest import LANG, sha
    text = (repo/'src/queries.rs').read_text()
    queries = {'c':'(function_definition) @func'}
    for lang, rust in [('cpp','Cpp'), ('java','Java')]:
        queries[lang] = re.search(r'Language::'+rust+r' => \{\s*r#"(.*?)"#', text, re.S)[1]
    rows = []
    for lang in ('c', 'cpp', 'java'):
        for path in sorted((root/lang).glob('*')):
            if not path.is_file(): continue
            expected = {'c':'C','cpp':'Cpp','java':'Java'}[lang]
            source = path.read_bytes()
            assert LANG.get(path.suffix)==expected, str(path)
            rows.append(dict(path=str(path.relative_to(root)), sha256=sha(source), language=expected,
                             **inspect(source, lang, grammars[lang], queries[lang])))
    return dict(files=rows, counts=dict(Counter(r['language'] for r in rows)),
                source_rule_sha256={f:sha((repo/f).read_bytes()) for f in
                    ('src/queries.rs','src/languages/mod.rs','src/data_flow/build/file.rs')})


if __name__ == '__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--grammars',type=Path,required=True);p.add_argument('--out',type=Path,required=True)
    a=p.parse_args();repo=Path(__file__).resolve().parents[2]
    result=sweep(repo/'tests/fixtures/dfg_xread',languages(a.grammars),repo)
    with a.out.open('x') as out:json.dump(result,out,indent=2)
    print(json.dumps(dict(files=len(result['files']),counts=result['counts'])))
