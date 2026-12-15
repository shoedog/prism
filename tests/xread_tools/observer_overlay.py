"""Scratch-only S1p bridge for the immutable survey lineage; no checkout writes.

The bridge is the exact, zero-semantic-change S1p foundation, not S1a's classifier.
Every transformed arm site is count-checked and recorded in build-inputs.json.
"""
from pathlib import Path
import subprocess

from corpus_manifest import REPO

S1P = '878bda793b8cf287af742674ea404e39f11733d9'
OLD = '09237a13'
MAIN = 'a0f2c42747b08e4d23dc1c7886ff14a1d8fdd8dc'
ARM = 'c6e99fde2430772def7d86bb871829fcf969f8b7'


def git_bytes(revision, relative):
    return subprocess.check_output(['git', 'show', revision + ':' + relative], cwd=REPO)


def replace_once(raw, old, new):
    if raw.count(old) != 1:
        raise ValueError('overlay anchor not unique: ' + old.decode())
    return raw.replace(old, new)


def put(overlay, relative, raw):
    """Materialize symlink parents before writing; never follow them for mutation."""
    relative = Path(relative)
    if relative.is_absolute() or '..' in relative.parts:
        raise ValueError('overlay path escapes source')
    current = overlay
    for part in relative.parts[:-1]:
        current /= part
        if current.is_symlink():
            target = current.resolve(strict=True)
            current.unlink()
            current.mkdir()
            for child in target.iterdir():
                (current / child.name).symlink_to(child, target_is_directory=child.is_dir())
        else:
            current.mkdir(exist_ok=True)
    dest = overlay / relative
    if dest.is_symlink():
        dest.unlink()
    dest.write_bytes(raw)


def arm_foundation(repo, overlay):
    head = subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=repo, text=True).strip()
    if head != ARM:
        raise ValueError('arm requires pinned S0d/S0f/S0h descendant ' + ARM)
    lineage = subprocess.check_output(['git', 'merge-base', 'b9f5fbaf', ARM], cwd=repo, text=True).strip()
    if not lineage.startswith('b9f5fbaf'):
        raise ValueError('arm lineage mismatch')
    replacements = {}
    for relative in ('src/ast.rs', 'src/ast/assignments.rs'):
        # The arm descends from main a0f2c427; 09237a13 only adds a cfg(test) module line.
        if (repo / relative).read_bytes() not in (git_bytes(OLD, relative), git_bytes(MAIN, relative)):
            raise ValueError('arm foundation input drift: ' + relative)
        replacements[relative] = git_bytes(S1P, relative)
    for name in ('mod.rs', 'legacy.rs', 'context.rs', 'tests.rs'):
        relative = 'src/ast/def_sites/' + name
        replacements[relative] = git_bytes(S1P, relative)
    relative = 'src/data_flow/build/file.rs'
    if (repo / relative).read_bytes() != git_bytes(ARM, relative):
        raise ValueError('arm producer input drift')
    replacements[relative] = replace_once((repo / relative).read_bytes(),
        b'parsed.assignment_lvalue_spans_on_lines(&func_node, &all_lines)',
        b'parsed.assignment_lvalue_spans_with_census(&func_node, &all_lines, c_census)')
    relative = 'src/data_flow/build/xread_survey.rs'
    raw = (repo / relative).read_bytes()
    if raw != git_bytes(ARM, relative):
        raise ValueError('arm catalogue input drift')
    raw = bind_census(raw)
    replacements[relative] = raw
    for relative, raw in replacements.items():
        put(overlay, relative, raw)
    return dict(kind='S1p foundation plus explicit-census arm seam/catalogue',
                lineage=lineage, revision=head, foundation=S1P,
                paths=sorted(replacements))


def bind_census(raw):
    # Keep the transport's census identity string and add the actual collection input.
    return explicit_survey_census(raw)


def explicit_survey_census(raw):
    for old, new in (
        (b'fn file_inventory(f: &str, p: &crate::ast::ParsedFile, census: &str)',
         b'fn file_inventory(f: &str, p: &crate::ast::ParsedFile, census: &str, macros: &crate::call_graph::c::macro_census::CMacroCensus)'),
        (b'.assignment_lvalue_spans_on_lines(&n, &(a..=b).collect())',
         b'.assignment_lvalue_spans_with_census(&n, &(a..=b).collect(), macros)'),
        (b'    census: &str,\n) {', b'    census: &str,\n    macros: &crate::call_graph::c::macro_census::CMacroCensus,\n) {'),
        (b'file_inventory(f, files[*f], census)', b'file_inventory(f, files[*f], census, macros)'),
        (b'file_inventory(name, p, &digest)', b'file_inventory(name, p, &digest, census)'),
        (b'write_inventory(&mut out, files, &digest)', b'write_inventory(&mut out, files, &digest, census)'),
    ):
        raw = replace_once(raw, old, new)
    return raw

S2_BASE = '6cbea1844edd5e5e6e6203ed4186f66429d58988'


S3A_BASE = '3539d59a0bf263a4f9716a363bcff6eb759e034e'


S3B_BASE = '96e33778719551c732ba1c48f3f17b3516e06c7e'


S4A_BASE = 'b6ff9c2173334dd718f861d541c06826d510d50e'


S4B_BASE = 'd6e51ca99606602437de3b467ad2565c2cfe9eae'


S5_BASE = '7c5ee203b87b5a157b3ead743a18b5316cffa3ff'


S7_BASE = '7dd3e6bbeb45b462aee8d8d519323ad5a815927a'
S6W_BASE = '6a80d1666b773bc471060f5a4359aca5f1f3ee53'
S6_BASE = '32984cc96ceb45dd10798f78bd28978803770d4c'


def s2_arm(repo, overlay, *, revision=S2_BASE):
    """Install only the pinned replacement seam in a scratch observer on the S2 base."""
    head = subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=repo, text=True).strip()
    if revision not in (S2_BASE, S3A_BASE, S3B_BASE, S4A_BASE, S4B_BASE, S5_BASE, S6_BASE, S6W_BASE, S7_BASE) or head != revision:
        raise ValueError('incremental arm requires the exact pre-slice revision')
    dirty = subprocess.check_output(['git', 'status', '--porcelain', '--', 'src', 'crates',
                                    'build.rs', 'Cargo.toml', 'Cargo.lock'], cwd=repo)
    if dirty:
        raise ValueError('incremental arm requires clean base production inputs')
    module, file, survey = ('src/data_flow/build/'+f+'.rs' for f in ('mod', 'file', 'xread_survey'))
    raw = git_bytes(revision, module)
    raw = replace_once(raw, b'mod aliases;', b'mod aliases;\nmod xread_survey;')
    anchor = b'let _profile = crate::profile::Phase::serial("dfg");'
    raw = replace_once(raw, anchor, anchor+b'\n        xread_survey::prepare(files, c_census);')
    put(overlay, module, raw)
    anchor = b'parsed.assignment_lvalue_spans_with_census(&func_node, &all_lines, c_census);'
    apply = next(line.strip() for line in git_bytes(ARM, file).splitlines() if b'xread_survey::apply(' in line)
    put(overlay, file, replace_once(git_bytes(revision, file), anchor, anchor+b'\n            '+apply))
    put(overlay, survey, bind_census(git_bytes(ARM, survey)))
    label = {S2_BASE:'S2',S3A_BASE:'S3a',S3B_BASE:'S3b',S4A_BASE:'S4a',S4B_BASE:'S4b', S5_BASE:'S5', S6_BASE:'S6', S6W_BASE:'S6w', S7_BASE:'S7'}[revision]
    return dict(kind=f'{label} base with explicit-census survey intervention', revision=head,
                survey=ARM, paths=sorted([module, file, survey]))
