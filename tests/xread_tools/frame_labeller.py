"""Strict offline truth on S0c's locked TU; no guessed modes or activating defines."""
import json
from bisect import bisect_left
from collections import defaultdict
import os
from pathlib import Path
import re
import subprocess
from corpus_manifest import digest, sha
from truth import dedupe, add_lines
from truth_clang import CClassifier
from truth_const import constant_conditions, refused_arm_ranges
from truth_lex import lex_ranges
from truth_cache_provenance import BoundRefusal
from policy_context import facts
from config_allowance import allowed as purge_allowed


def inspect(lane, file, coverage, classify=False, *, coverage_row=None, cache_audit=None):
    c = file.get('config')
    if not c or (file['labeller_language'] != 'Java' and
                 any(k not in c for k in ('flags','includes','defines','language_mode','dialect'))):
        raise ValueError('missing frame configuration')
    path = Path(lane['root']) / file['path']
    src = path.read_bytes()
    source_digest = sha(src)
    if source_digest != file['sha256']: raise ValueError('source hash mismatch')
    row = coverage_row if coverage_row is not None else next(r for r in coverage['files'] if r['path']==file['path'])
    if row['path'] != file['path']: raise ValueError('coverage path mismatch')
    receipt = dict(status='invalid-oracle', labels=[], mapped=[], source=src, configuration=digest(c))
    if file['labeller_language']=='Java':
        binary=os.environ.get('XREAD_TRUTH_JAVA')
        if not binary or b'\\u' in src: return dict(receipt, reason='unsupported Java or missing syntactic oracle')
        receipt['oracle_binary']=sha(Path(binary).read_bytes())
        # The pinned path-based helper opens its own stdin. The pipe carries
        # exactly the immutable bytes checked above, even if the path changes.
        argv=[binary,'/dev/stdin','--strict' if classify else '--geometry']
        receipt['helper_input_sha256'] = source_digest
        p=subprocess.run(argv,input=src,capture_output=True)
        lines=[json.loads(s) for s in p.stdout.splitlines()] if not p.returncode else []
        if not lines or lines[0]!={'oracle':'java-syntax-v1','complete':True}: return dict(receipt,reason='invalid Java syntax/oracle',diagnostics=p.stderr.decode(errors='replace'))
        mapped=[[o['start'],o['end']] for o in lines[1:]]; labels=lines[1:] if classify else []
    else:
        mode={'C':'c','Cpp':'c++'}[file['labeller_language']]
        if c['language_mode']!=mode: raise ValueError('labeller mode mismatch')
        if c.get('configuration_status')!='locked': return dict(receipt,reason='unconfigured')
        if row['status']!='clean': return dict(receipt,reason=row['status'])
        version=subprocess.run(['clang','--version'],capture_output=True,text=True)
        if version.returncode or version.stdout!=coverage['compiler']: return dict(receipt,reason='compiler identity drift')
        tu=Path(row['label_tu'])
        artifacts={n:h for n,h in c.get('artifacts',{}).items() if not purge_allowed(n,h)}
        for name,expected in {**artifacts,**row['include_closure'],str(tu):row['context_sha256']}.items():
            if sha(Path(name).read_bytes())!=expected: raise ValueError('context/configuration hash mismatch')
        argv=['clang','-x',mode,'-std='+c['dialect'],*c['flags'],*['-I'+s for s in c['includes']],*['-D'+s for s in c['defines']]]
        if c.get('prefix'): argv+=['-include',c['prefix']]
        argv+=['-fsyntax-only','-Xclang','-ast-dump=json',str(tu)]
        p=subprocess.run(argv,cwd=lane['root'],capture_output=True,text=True)
        receipt.update(argv=argv,diagnostics=p.stderr,returncode=p.returncode)
        if p.returncode: return dict(receipt,reason='compiler error; partial AST refused')
        tree=json.loads(p.stdout)
        if tree.get('kind')!='TranslationUnitDecl': return dict(receipt,reason='partial AST')
        # Clang elides repeated file names across locations. Resolve them before
        # stripping include-context markers; never let foreign offsets index src.
        current=None; mapped=[]
        def location(loc, emit=True):
            nonlocal current
            # Macro leaves participate in Clang's filename-elision stream even
            # though their tokens must never earn original-byte truth credit.
            if any(k in loc for k in ('spellingLoc','expansionLoc')):
                for k in ('spellingLoc','expansionLoc'):
                    if k in loc: location(loc[k],False)
                expansion=loc.get('expansionLoc',{})
                if current==str(path) and 'offset' in expansion:
                    return dict(constant_offset=expansion['offset'],constant_length=expansion.get('tokLen',0))
                return {}
            current=loc.get('file',current)
            if not emit or current!=str(path) or 'offset' not in loc: return {}
            s=loc['offset']; e=s+loc.get('tokLen',0)
            if 0<=s<e<=len(src): mapped.append([s,e])
            return {k:v for k,v in loc.items() if k not in ('includedFrom','file')}
        def visit(n):
            if 'loc' in n: n['loc']=location(n['loc'])
            if 'range' in n: n['range']={k:location(v) for k,v in n['range'].items()}
            for ch in n.get('inner',[])+n.get('array_filler',[]): visit(ch)
        visit(tree)
        labels=[]
        try:
            audit = {} if cache_audit is None else {'cache_audit': cache_audit}
            constants=constant_conditions(src,str(path),tree.get('inner',[]),argv=argv,cwd=lane['root'],receipt=receipt,**audit)
        except (ValueError,OSError) as error:
            if cache_audit is not None:
                cache_audit.append('constant evaluator exception')
            # Keep unrelated truth, but no conditional-arm token may earn
            # credit from an unsuccessful constant-evaluation compile.
            conditional_ids=[]
            def conditional_arms(n):
                if n.get('kind') in ('ConditionalOperator','BinaryConditionalOperator'):
                    conditional_ids.append(n.get('id'))
                for ch in n.get('inner',[])+n.get('array_filler',[]): conditional_arms(ch)
            conditional_arms(tree)
            receipt['conditional_refusal']=str(error)
            constants=dict.fromkeys(conditional_ids)
        arms=refused_arm_ranges(tree,constants)
        mapped=[r for r in mapped if not any(b<=r[0] and r[1]<=e for b,e in arms)]
        failed=[ident for ident,value in constants.items() if value is None]
        if failed:
            receipt.setdefault('conditional_refusal','constant truth unavailable; only affected condition arms refused')
            receipt['refused_conditions']=failed
        if classify:
            from truth_cindex import sizeof_types
            try:
                sizeof_types([tree], path, tu, argv, lane['root'], coverage['compiler'])
            except (OSError, ValueError) as exc:
                if cache_audit is not None:
                    cache_audit.append('sizeof type unavailable: ' + str(exc))
            cl=CClassifier(src,str(path)); cl.run(tree.get('inner',[]),constant_values=constants)
            labels=dedupe(cl.occs,lex_ranges(src))
            labels_by_span = defaultdict(list)
            for label in labels:
                labels_by_span[label['start'], label['end']].append(label)
            def contexts(n,stack):
                stack=stack+[n]; kind=n.get('kind')
                name=(n.get('referencedDecl') or {}).get('name') if kind=='DeclRefExpr' else n.get('name')
                if name and kind in ('DeclRefExpr','MemberExpr','VarDecl','BindingDecl'):
                    rng=cl.decl_range(n) if kind in ('VarDecl','BindingDecl') else cl.name_range(n,name)
                    for o in labels_by_span.get(rng, ()):
                        o['context']=facts(src,stack)
                for ch in n.get('inner',[]): contexts(ch,stack)
            contexts(tree,[])
            # Supplement correctness only. Never enlarge mapped/eligibility from
            # lexer tokens or infer non-variable truth from an empty label list.
            from truth_nonvariable import supplement
            try:
                nonvariables, proof = supplement(src,path,tu,argv,lane['root'],coverage['compiler'],tree,mapped,cl.occs)
                labels += nonvariables
                receipt['nonvariable_oracle'] = proof
            except (ValueError,OSError,AttributeError) as error:
                if cache_audit is not None:
                    if isinstance(error, BoundRefusal) and hasattr(cache_audit, 'bound_nonvariable'):
                        known = {*row['include_closure'], *c.get('artifacts', {}), str(tu)}
                        cache_audit.bound_nonvariable = set(error.files) <= known
                        if not cache_audit.bound_nonvariable:
                            cache_audit.append('unbound libclang inclusion')
                    else:
                        cache_audit.append('nonvariable ' + type(error).__name__)
                receipt['nonvariable_refusal'] = str(error)
        active=set(row['active_line_numbers'])
        newlines = [m.start() for m in re.finditer(b'\n', src)]
        mapped=[r for r in mapped if bisect_left(newlines, r[0])+1 in active]
        if active and not mapped: return dict(receipt,status='refused',reason='no mapped tokens')
    mapped = set(map(tuple, mapped))
    labels=[o for o in labels if (o['start'],o['end']) in mapped and src[o['start']:o['end']].decode()==o['text']]
    add_lines(labels,src)
    return dict(receipt,status='valid',argv=argv,labels=labels,mapped=sorted(mapped))
