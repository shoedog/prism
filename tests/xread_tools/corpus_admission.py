"""Freeze-time mirror of repo_loader::walk admission; Rust parity is controller-tested."""
import os
from pathlib import Path


def source_bytes(path):
    return os.readlink(path).encode() if path.is_symlink() else path.read_bytes()


def scope_paths(root, scope):
    # Include symlink directory entries without following them; .git is metadata.
    paths = []
    for directory, dirs, names in os.walk(root / scope, followlinks=False):
        dirs[:] = sorted(d for d in dirs if d != '.git')
        paths.extend(Path(directory) / n for n in sorted(names + [d for d in dirs if (Path(directory) / d).is_symlink()]))
    return paths


def production_skip(root, path, data):
    parts = path.relative_to(root).parts
    for i, name in enumerate(parts[:-1]):
        parent = root.joinpath(*parts[:i + 1])
        if name in ('.git', 'vendor', 'target', 'node_modules') or i == 0 and name in ('build', 'dist'):
            return 'Ignored'
        if parent.is_symlink():
            return 'Symlink'
        if name.startswith('.'):
            return 'Hidden'
    if path.is_symlink():
        return 'Symlink'
    if path.name in ('Cargo.toml', 'go.mod', 'go.work'):
        return 'Unsupported manifest'
    if len(data) > 2 * 1024**2:
        return 'TooLarge'
    if path.suffix == '.go' and 'testdata' in parts:
        return 'GoTestdata'
    try:
        data.decode('utf-8')
    except UnicodeDecodeError:
        return 'NotUtf8'
