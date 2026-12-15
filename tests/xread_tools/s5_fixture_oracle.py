"""Independent libclang evidence for three unmarked operands in the frozen L2 sources."""
import subprocess

from corpus_manifest import sha
from truth_cindex import translation_unit

# These source-bound queries select evidence. An entry alone supplies no label.
SITES = {
    'c/s03_writes': ('95bc2ec7dd40ddd562b0e8d31a5e0bd440fa87d4f126c31c611ec220382cad4c',477,b'p++',b'd = *p++'),
    'c/t06_span': ('f3a7f129f855940788bda4c6be56866a4a99a80914cb99a04d7a826062a90a1c',199,b'o++',b'int n = sizeof(int[o++])'),
    'c/t07_forms': ('bf5e93def3f7b3068b9f582ceff1733e542d7f24d118df69cd3754e5b9d826da',282,b'o++',b'int a[o++]'),
}


def inspect(path, case):
    pin, start, update, decl = SITES[case]
    source = path.read_bytes()
    if sha(source) != pin or source[start:start+len(update)] != update:
        raise ValueError('S5 fixture source differs from frozen compiler input')
    # These three standalone files have no include dependencies.
    flags = ['clang','-x','c','-std=gnu11','-nostdinc','-fsyntax-only','-Xclang','-ast-dump=json',str(path)]
    version = subprocess.check_output(['clang','--version'],text=True)
    hits = set()
    with translation_unit(path,path,flags,path.parent,version) as (api,tu,file,proof):
        def walk(node, stack):
            def visit(c, parent, data):
                lo, hi = api.span(api.getCursorExtent(c),file)
                if lo is None or hi is None or not lo <= start < hi:
                    return 1
                kind = api.kind(c)
                chain = (*stack,(kind,lo,hi))
                if kind == 'DeclRefExpr' and (lo,hi) == (start,start+1):
                    hits.add((chain,api.kind(api.getCursorReferenced(c))))
                walk(c,chain)
                return 1
            api.visitChildren(node,api.visitor(visit),None)
        walk(api.getTranslationUnitCursor(tu),())
    if len(hits) != 1:
        raise ValueError('missing or conflicting compiler reference')
    chain, target = hits.pop()
    carriers = [source[a:b] for k,a,b in chain if k == 'VarDecl']
    if (target != 'ParmDecl' or carriers != [decl] or
            chain[-2] != ('UnaryOperator',start,start+len(update))):
        raise ValueError('unexpected fixture reference, update or declaration')
    # Apply the same VarDecl child test as the C labeller. The C API visits VLA
    # children which clang's JSON dump can omit. Retain their precise carrier.
    return dict(start=start,end=start+1,line=source.count(b'\n',0,start)+1,text=update[:1].decode(),
                label='WRITE',role='update-nested-init',basis='libclang:declaration-contained-update',
                evidence=dict(source_sha256=pin,libclang_sha256=proof['sha256'],version=proof['version'],
                              argv=flags[1:-4],cursors=chain,referenced=target,declaration=decl.decode()))
