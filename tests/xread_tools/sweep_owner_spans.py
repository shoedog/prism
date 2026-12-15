"""Static assignment-capture line-gate sweep, never Prism or lvalue extraction."""
import argparse
from collections import Counter
import json
from pathlib import Path
import re
from corpus_manifest import sha
from sweep_l2_owners import inspect, languages, walk


def queries(repo):
    text = (repo/'src/queries.rs').read_text()
    functions = text.split('fn function_query(')[1].split('fn call_query(')[0]
    assignments = text.split('fn assignment_query(')[1].split('fn ')[0]
    def quoted(body, key):
        return re.search(key+r' => \{\s*r#"(.*?)"#', body, re.S)[1]
    return {lang: (('(function_definition) @func' if lang == 'c' else
                   quoted(functions, 'Language::'+rust)),
                  quoted(assignments, 'Language::Java' if lang == 'java' else
                         r'Language::C \| Language::Cpp'))
            for lang, rust in [('c', 'C'), ('cpp', 'Cpp'), ('java', 'Java')]}


def inspect_spans(source, lang, grammar, owner_query, assignment_query):
    from tree_sitter import Parser, Query, QueryCursor
    root = Parser(grammar).parse(source).root_node
    rows = inspect(source, lang, grammar, owner_query)['owners']
    nodes = {(n.start_byte, n.end_byte): n for n in walk(root)}
    forms = []
    def in_owner(n):
        return any(o['start'] <= n.start_byte and n.end_byte <= o['end'] for o in rows)
    for n in walk(root):
        form = None
        if n.type == 'lambda_expression': form = 'lambda'
        elif n.type == 'class_body' and n.parent.type == 'object_creation_expression': form = 'anonymous-class'
        elif n.type in ('class_declaration', 'class_specifier', 'struct_specifier') and n.child_by_field_name('body') is not None and in_owner(n):
            form = 'local-struct' if lang == 'c' else 'local-class'
        elif n.type in ('try_statement', 'try_block') and n.parent.type == 'function_definition': form = 'function-try-block'
        elif n.type == 'field_initializer_list': form = 'member-initializer-list'
        elif n.type == 'function_definition' and any(o['start'] < n.start_byte and n.end_byte < o['end'] for o in rows): form = 'nested-function'
        if form: forms.append(dict(form=form, kind=n.type, start=n.start_byte, end=n.end_byte, line=n.start_point.row+1))
    for o in rows:
        n = nodes[(o['start'], o['end'])]
        cursor = QueryCursor(Query(grammar, assignment_query))
        cursor.set_byte_range(n.start_byte, n.end_byte)
        captures = sorted(cursor.captures(root).get('assign', []), key=lambda c: (c.start_byte, c.end_byte))
        def record(c): return dict(kind=c.type, start=c.start_byte, end=c.end_byte, line=c.start_point.row+1)
        o.update(end_line=n.end_point.row+1, captures=len(captures),
                 excluded_ancestor_captures=[record(c) for c in captures
                     if not n.start_point.row <= c.start_point.row <= n.end_point.row],
                 same_line_ancestor_captures=[record(c) for c in captures
                     if c.start_byte < n.start_byte and c.start_point.row == n.start_point.row])
    return dict(parse_error=root.has_error, forms=forms, owners=rows)


def sweep(root, grammars, repo):
    rules = queries(repo); rows = []
    for lang in ('c', 'cpp', 'java'):
        for path in sorted((root/lang).iterdir()):
            if not path.is_file(): continue
            source = path.read_bytes()
            rows.append(dict(path=str(path.relative_to(root)), sha256=sha(source),
                             **inspect_spans(source, lang, grammars[lang], *rules[lang])))
    return dict(files=rows, counts=dict(Counter(r['path'].split('/')[0] for r in rows)),
                source_rule_sha256={f:sha((repo/f).read_bytes()) for f in
                    ('src/queries.rs', 'src/languages/mod.rs', 'src/ast.rs',
                     'src/ast/assignments.rs', 'src/ast/lvalues.rs', 'src/data_flow/build/file.rs')})


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--grammars', type=Path, required=True); p.add_argument('--out', type=Path, required=True)
    a = p.parse_args(); repo = Path(__file__).resolve().parents[2]
    result = sweep(repo/'tests/fixtures/dfg_xread', languages(a.grammars), repo)
    with a.out.open('x') as out: json.dump(result, out, indent=2)
    print(json.dumps(dict(files=len(result['files']), counts=result['counts'])))
