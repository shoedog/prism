"""Strict wire readers and §2 corpus input bindings."""

from __future__ import annotations

from collections import defaultdict, deque
from contextlib import contextmanager
from dataclasses import dataclass, field
import gzip
import hashlib
import io
import json
import math
import os
import re
import shutil
import stat
import subprocess
import zlib

SHA256 = re.compile(r"[0-9a-f]{64}")
CHUNK = 1024 * 1024
DIRECTORY = os.O_DIRECTORY | os.O_NOFOLLOW | os.O_RDONLY
# Hosts refuse paths that expand more than a few dozen links (ELOOP). A tree
# whose links expand past this many hops cannot be resolved boundedly.
MAX_LINK_HOPS = 256


class PinError(ValueError):
    """A corpus cannot be bound to the requested pin."""


class UnboundLink(PinError):
    """A link can traverse outside the bound tree or participate in a cycle."""


class ArtifactDrift(ValueError):
    """Bytes decoded by a comparator differ from the receipt-admitted bytes."""


class AliasedInput(PinError):
    """A hard-linked file may be read or deduplicated through another path."""


def unique_object(pairs):
    obj = {}
    for key, value in pairs:
        if key in obj:
            raise ValueError(f"duplicate JSON field {key!r}")
        obj[key] = value
    return obj


def finite_float(text):
    value = float(text)
    if not math.isfinite(value):
        raise ValueError(f"non-finite JSON number {text!r}")
    return value


class NumberToken:
    """A finite JSON number in a member the caller ignores, kept undecoded."""

    __slots__ = ("text",)

    def __init__(self, text):
        self.text = text


class IntegerToken(NumberToken):
    """An undecoded JSON integer; a caller that projects it converts it with `wire_int`."""

    __slots__ = ()


def wire_int(value):
    """Convert a deferred integer token to an int; any other value is returned as is."""
    return int(value.text) if isinstance(value, IntegerToken) else value


def json_object(data, numbers=finite_float):
    deferred = numbers is NumberToken
    obj = json.loads(data.decode("utf-8"), object_pairs_hook=unique_object,
                     parse_constant=finite_float, parse_float=numbers,
                     parse_int=IntegerToken if deferred else int)
    if not isinstance(obj, dict):
        raise ValueError("expected a JSON object")
    return obj


class HashedReader(io.RawIOBase):
    """Hash exactly the stored bytes that a decoder pulls through it."""

    def __init__(self, stream):
        self.stream = stream
        self.digest = hashlib.sha256()
        self.size = 0
        self.pending = b""

    def readable(self):
        return True

    def push_back(self, data):
        self.pending = data + self.pending

    def readinto(self, buffer):
        if self.pending:
            data, self.pending = self.pending[:len(buffer)], self.pending[len(buffer):]
        else:
            data = self.stream.read(len(buffer))
            self.digest.update(data)
            self.size += len(data)
        buffer[:len(data)] = data
        return len(data)

    def finish(self, path, expect):
        """Consume the rest of the file, then compare it with the receipt."""
        while self.read(CHUNK):
            pass
        if expect is not None and (self.digest.hexdigest(), self.size) != (
                expect["sha256"], expect["bytes"]):
            raise ArtifactDrift(f"run binding: {path.name} differs from the receipt")


def transport_lines(path, expect=None):
    """Yield byte-LF records, verifying concatenated gzip members through EOF.

    With `expect` ({sha256, bytes} from the admitted receipt), the bytes that
    were decoded must be the admitted bytes: a mismatch is raised after the last
    record, before a caller can publish anything.
    """
    try:
        with path.open("rb") as file:
            raw = HashedReader(file)
            if path.suffix == ".gz":
                magic = raw.read(2)
                if magic != b"\x1f\x8b":
                    raise ValueError(f"missing gzip member in {path.name}")
                raw.push_back(magic)
                with gzip.GzipFile(fileobj=raw, mode="rb") as stream:
                    yield from stream
            else:
                yield from io.BufferedReader(raw)
            raw.finish(path, expect)
    except (OSError, EOFError, zlib.error) as error:
        raise ValueError(f"cannot decode {path.name}: {error}") from error


def jsonl_objects(path, expect=None, numbers=finite_float):
    for line in transport_lines(path, expect):
        if line.strip(b" \t\r\n"):
            yield json_object(line, numbers)


def sha256_file(path):
    with path.open("rb") as stream:
        return stream_hash(stream)


def stream_hash(stream):
    digest = hashlib.sha256()
    for block in iter(lambda: stream.read(CHUNK), b""):
        digest.update(block)
    return digest.hexdigest()


def frame(digest, value):
    digest.update(len(value).to_bytes(8, "big"))
    digest.update(value)


def record_header(digest, kind, name, size):
    digest.update(kind)
    frame(digest, name)
    digest.update(size.to_bytes(8, "big"))


def add_bytes(digest, stream, size, member_digest=None):
    remaining = size
    while remaining:
        block = stream.read(min(CHUNK, remaining))
        if not block:
            raise OSError("input became shorter while hashing")
        digest.update(block)
        if member_digest is not None:
            member_digest.update(block)
        remaining -= len(block)


@contextmanager
def directory(root, parts=()):
    fd = os.open(root, DIRECTORY)
    try:
        for part in parts:
            next_fd = os.open(part, DIRECTORY, dir_fd=fd)
            os.close(fd)
            fd = next_fd
        yield fd
    finally:
        os.close(fd)


@contextmanager
def input_file(root, parts):
    with directory(root, parts[:-1]) as parent:
        fd = os.open(parts[-1], os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=parent)
    with os.fdopen(fd, "rb") as stream:
        info = os.fstat(stream.fileno())
        if not stat.S_ISREG(info.st_mode) or not info.st_mode & 0o444:
            raise OSError(f"unreadable or special member {os.fsdecode(parts[-1])!r}")
        if info.st_nlink != 1:
            raise AliasedInput(f"hard-linked member {os.fsdecode(parts[-1])!r}")
        yield stream, info


@dataclass(frozen=True)
class Member:
    kind: bytes
    info: os.stat_result
    target: bytes = b""


def gitlink_parts(gitlinks):
    """The gitlink mapping (posix path -> object id) as {parts tuple: value bytes}."""
    return {tuple(os.fsencode(path).split(b"/")): b"160000 " + oid.encode("ascii")
            for path, oid in (gitlinks or {}).items()}


def tree_members(root, gitlinks=None):
    """Inventory the tree. `gitlinks` maps parts tuples to the `G` record value: those
    paths are opaque, a directory (never entered) or absent, anything else refuses."""
    members = {}
    opaque = gitlinks or {}

    def walk(fd, parts):
        for name in os.listdir(fd):
            name = os.fsencode(name)
            if name == b".git":
                continue
            location = (*parts, name)
            info = os.stat(name, dir_fd=fd, follow_symlinks=False)
            if location in opaque:
                if not stat.S_ISDIR(info.st_mode):
                    raise OSError(
                        f"gitlink path is not a directory: {os.fsdecode(b'/'.join(location))!r}")
                members[location] = Member(b"G", info, opaque[location])
            elif stat.S_ISDIR(info.st_mode):
                members[location] = Member(b"D", info)
                child = os.open(name, DIRECTORY, dir_fd=fd)
                try:
                    walk(child, location)
                finally:
                    os.close(child)
            elif stat.S_ISLNK(info.st_mode):
                members[location] = Member(b"L", info, os.readlink(name, dir_fd=fd))
            elif stat.S_ISREG(info.st_mode):
                members[location] = Member(b"F", info)
            else:
                raise OSError(f"special member {os.fsdecode(b'/'.join(location))!r}")

    with directory(root) as fd:
        members[()] = Member(b"D", os.fstat(fd))
        walk(fd, ())
    return members


def inode(info):
    return info.st_dev, info.st_ino


def link_states(root, members):
    paths = {inode(member.info): parts for parts, member in members.items()}
    states = {}
    edges = defaultdict(list)

    def refuse(parts):
        raise UnboundLink(f"unbound-link: {os.fsdecode(b'/'.join(parts))!r}")

    def resolve(link):
        # Resolve relative to the containing directory, expanding a hop before
        # applying any subsequent '..'. Continue checking hops after ENOENT.
        position = link[:-1]
        pending = deque()
        active = set()
        dangling = False
        hops = 0

        def expand(parts, target):
            nonlocal hops
            hops += 1
            if parts in active or target.startswith(b"/") or not target or hops > MAX_LINK_HOPS:
                refuse(link)
            active.add(parts)
            pending.extendleft(reversed([*target.split(b"/"), parts]))

        expand(link, members[link].target)
        while pending:
            part = pending.popleft()
            if isinstance(part, tuple):
                active.remove(part)
                continue
            if position in members and members[position].kind != b"D":
                dangling = True
            if part in (b"", b"."):
                continue
            if part == b"..":
                if not position:
                    refuse(link)
                position = position[:-1]
                continue
            if part == b".git":
                refuse(link)
            candidate = (*position, part)
            if candidate not in members:
                # lstat checks the actual filesystem's case/normalization
                # behavior. Resolve aliases only to inventoried members.
                try:
                    with directory(root, position) as fd:
                        actual = os.stat(part, dir_fd=fd, follow_symlinks=False)
                except (FileNotFoundError, NotADirectoryError):
                    dangling = True
                else:
                    candidate = paths.get(inode(actual))
                    if candidate is None:
                        refuse(link)
            member = members.get(candidate)
            if member and member.kind == b"L":
                position = candidate[:-1]
                expand(candidate, member.target)
            else:
                position = candidate
        # An opaque directory is the same state as an absent one.
        if dangling or members[position].kind == b"G":
            return (b"missing", ())
        return (members[position].kind, position)

    for parts, member in members.items():
        if parts and member.kind == b"D":
            edges[parts[:-1]].append(parts)
        if member.kind == b"L":
            state = states[parts] = resolve(parts)
            if state[0] == b"D":
                edges[parts[:-1]].append(state[1])

    # A directory may be revisited through links without any single link
    # pointing directly at itself. Check the whole directory traversal graph.
    directories = {parts: 0 for parts, member in members.items() if member.kind == b"D"}
    for destinations in edges.values():
        for target in destinations:
            directories[target] += 1
    ready = deque(path for path, degree in directories.items() if degree == 0)
    while ready:
        current = ready.popleft()
        for target in edges[current]:
            directories[target] -= 1
            if directories[target] == 0:
                ready.append(target)
        del directories[current]
    if directories:
        raise UnboundLink("unbound-link: cyclic or ancestor directory link")
    return states


def has_git_member(root):
    """True when any file, link or directory of the tree is named `.git`."""
    return any(".git" in (*directories, *names)
               for _, directories, names in os.walk(root, followlinks=False))


def remove_tree(path):
    """Delete a private snapshot whose directories may be read-only."""
    def unlock(directory):
        os.chmod(directory, 0o700)
        with os.scandir(directory) as entries:
            children = [entry.path for entry in entries if entry.is_dir(follow_symlinks=False)]
        for child in children:
            unlock(child)

    unlock(path)
    shutil.rmtree(path)


def manifest_hash(root, members=None):
    """The perf-cloud digest over bound regular files, with GNU escapes."""
    members = tree_members(root) if members is None else members
    digest = hashlib.sha256()
    for parts in sorted(members, key=b"/".join):
        if members[parts].kind != b"F":
            continue
        name = b"/".join(parts)
        escaped = name.replace(b"\\", b"\\\\").replace(b"\n", b"\\n")
        prefix = b"\\" if escaped != name else b""
        with input_file(root, parts) as (stream, _):
            digest.update(prefix + stream_hash(stream).encode() + b"  " + escaped + b"\n")
    return digest.hexdigest()


@dataclass(frozen=True)
class TreeBinding:
    sha256: str
    state_sha256: str
    members: dict[tuple[bytes, ...], Member]
    gitlinks: dict = field(default_factory=dict)


def corpus_gitlinks(corpus):
    """The opaque entries a receipt's corpus record names (none when it has no such member)."""
    return dict(corpus.get("gitlinks", {}))


def bind_tree(root, *, file_digests=None, gitlinks=None):
    opaque = gitlink_parts(gitlinks)
    members = tree_members(root, opaque)
    states = link_states(root, members)
    content = hashlib.sha256()
    structure = hashlib.sha256()
    for parts in sorted({*members, *opaque}, key=b"/".join):
        name = b"/".join(parts)
        if parts in opaque:
            value = opaque[parts]
            record_header(content, b"G", name, len(value))
            content.update(value)
            structure.update(b"G")
            frame(structure, name)
            frame(structure, value)
            continue
        member = members[parts]
        structure.update(member.kind)
        frame(structure, name)
        if member.kind == b"L":
            record_header(content, b"L", name, len(member.target))
            content.update(member.target)
            kind, target = states[parts]
            frame(structure, kind)
            frame(structure, b"/".join(target))
        else:
            structure.update(stat.S_IMODE(member.info.st_mode).to_bytes(2, "big"))
            if member.kind == b"F":
                with input_file(root, parts) as (stream, info):
                    if inode(info) != inode(member.info) or info.st_mode != member.info.st_mode:
                        raise OSError(f"input changed while hashing {os.fsdecode(name)!r}")
                    record_header(content, b"F", name, info.st_size)
                    member_digest = hashlib.sha256() if file_digests is not None else None
                    add_bytes(content, stream, info.st_size, member_digest)
                    if member_digest is not None:
                        file_digests[b"/".join(parts).decode("utf-8")] = member_digest.hexdigest()
                    if stream.read(1):
                        raise OSError(f"input grew while hashing {os.fsdecode(name)!r}")
    return TreeBinding(content.hexdigest(), structure.hexdigest(), members, dict(gitlinks or {}))


def copy_snapshot(source, destination, binding):
    # Create directories before their contents and copy only the inventoried
    # regular files and literal links. No working-tree checkout filters run.
    # An opaque gitlink path (present or not) becomes an empty directory.
    opaque = gitlink_parts(binding.gitlinks)
    entries = dict(binding.members)
    for parts in opaque:
        for count in range(1, len(parts) + 1):
            entries.setdefault(parts[:count], None)
    for parts, member in sorted(entries.items()):
        path = destination.joinpath(*(os.fsdecode(part) for part in parts))
        if not parts and path.is_dir() and not any(path.iterdir()):
            continue  # the caller's empty destination is the root
        if member is None or member.kind in (b"D", b"G"):
            path.mkdir(mode=0o700)
        elif member.kind == b"L":
            os.symlink(member.target, path)
        else:
            with input_file(source, parts) as (stream, _), path.open("xb") as output:
                shutil.copyfileobj(stream, output, CHUNK)
            path.chmod(stat.S_IMODE(member.info.st_mode))
    for parts, member in reversed(sorted(binding.members.items())):
        if member.kind == b"D":
            destination.joinpath(*(os.fsdecode(part) for part in parts)).chmod(
                stat.S_IMODE(member.info.st_mode))


def git_env():
    env = {name: value for name, value in os.environ.items() if not name.startswith("GIT_")}
    env.update(GIT_OPTIONAL_LOCKS="0", GIT_NO_REPLACE_OBJECTS="1", GIT_NO_LAZY_FETCH="1")
    return env


def git_args(checkout, *args):
    return ["git", "-C", str(checkout), *args]


def git(checkout, *args, env=None):
    result = subprocess.run(git_args(checkout, *args), env=git_env() if env is None else env,
                            capture_output=True)
    if result.returncode:
        raise PinError(result.stderr.decode("utf-8", "replace").strip() or "git command failed")
    return result.stdout


def git_tree_digest(checkout, commit, root):
    return git_tree_inventory(checkout, commit, root)[0]


def git_tree_inventory(checkout, commit, root, *, env=None):
    """(digest, gitlinks) of a pinned Git tree: blob records plus one opaque `G` record per gitlink."""
    tree = f"{commit}^{{tree}}" if root == "." else f"{commit}:{root}"
    if git(checkout, "cat-file", "-t", tree, env=env) != b"tree\n":
        raise PinError("the pinned query root is not a Git tree")
    entries = {}
    gitlinks = {}
    for row in git(checkout, "ls-tree", "-rz", tree, env=env).split(b"\0"):
        if not row:
            continue
        metadata, name = row.split(b"\t", 1)
        mode, kind, oid = metadata.split()
        if mode == b"160000" and kind == b"commit":
            if b".git" in name.split(b"/"):
                continue
            try:
                path = name.decode("utf-8")
            except UnicodeDecodeError:
                raise PinError(f"gitlink path is not UTF-8: {os.fsdecode(name)!r}") from None
            gitlinks[path] = oid.decode("ascii")
        elif kind != b"blob" or mode not in (b"100644", b"100755", b"120000"):
            raise PinError(f"unsupported Git entry: {os.fsdecode(name)!r}")
        elif b".git" not in name.split(b"/"):
            entries[name] = (mode, oid)
    for path in gitlinks:
        pieces = path.split("/")
        for count in range(1, len(pieces)):
            if "/".join(pieces[:count]) in gitlinks:
                raise PinError(f"nested gitlinks: {'/'.join(pieces[:count])!r} and {path!r}")

    records = [(name, False, mode, oid) for name, (mode, oid) in entries.items()]
    records += [(os.fsencode(path), True, b"160000", oid.encode("ascii"))
                for path, oid in gitlinks.items()]
    digest = hashlib.sha256()
    with subprocess.Popen(git_args(checkout, "cat-file", "--batch"),
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=subprocess.DEVNULL, env=git_env() if env is None else env) as blobs:
        try:
            for name, opaque, mode, oid in sorted(records):
                if opaque:
                    value = b"160000 " + oid
                    record_header(digest, b"G", name, len(value))
                    digest.update(value)
                    continue
                blobs.stdin.write(oid + b"\n")
                blobs.stdin.flush()
                fields = blobs.stdout.readline().split()
                if len(fields) != 3 or fields[:2] != [oid, b"blob"]:
                    raise PinError(f"cannot read pinned blob for {os.fsdecode(name)!r}")
                size = int(fields[2])
                record_header(digest, b"L" if mode == b"120000" else b"F", name, size)
                add_bytes(digest, blobs.stdout, size)
                if blobs.stdout.read(1) != b"\n":
                    raise PinError("incomplete Git blob")
        finally:
            blobs.stdin.close()
            # On a read/validation error, do not wait on unread pipe data.
            blobs.stdout.close()
        if blobs.wait():
            raise PinError("cannot read pinned Git tree")
    return digest.hexdigest(), gitlinks
