"""Fetch a public Git pin into a fresh checkout before publishing it."""

from __future__ import annotations

import ctypes
import os
from pathlib import Path, PurePosixPath
import sys
from tempfile import TemporaryDirectory
from urllib.parse import urlsplit

from .corpora import local_candidates, query_root, verify_checkout
from .inputs import PinError, git, git_env


def isolated_git_env(protocol=""):
    return dict(git_env(), GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1",
                GIT_TERMINAL_PROMPT="0", GIT_ASKPASS="", GIT_ALLOW_PROTOCOL=protocol,
                GIT_CONFIG_COUNT="5",
                GIT_CONFIG_KEY_0="core.hooksPath", GIT_CONFIG_VALUE_0=os.devnull,
                GIT_CONFIG_KEY_1="core.fsmonitor", GIT_CONFIG_VALUE_1="false",
                GIT_CONFIG_KEY_2="submodule.recurse", GIT_CONFIG_VALUE_2="false",
                GIT_CONFIG_KEY_3="credential.helper", GIT_CONFIG_VALUE_3="",
                GIT_CONFIG_KEY_4="http.followRedirects", GIT_CONFIG_VALUE_4="false")


def verify_local(key, entry, candidate):
    checkout = candidate.resolve()
    root = query_root(checkout, entry["root"])
    if not root.is_dir():
        raise PinError("existing candidate has no local query root")
    env = isolated_git_env()
    if os.path.lexists(checkout / ".git"):
        # An existing checkout can define its own clean or process filters.
        names = git(checkout, "config", "--null", "--name-only", "--list", env=env)
        count = int(env["GIT_CONFIG_COUNT"])
        for name in sorted(set(os.fsdecode(names).split("\0"))):
            driver, _, setting = name.rpartition(".")
            if driver.startswith("filter.") and setting in {"clean", "smudge", "process", "required"}:
                env[f"GIT_CONFIG_KEY_{count}"] = name
                env[f"GIT_CONFIG_VALUE_{count}"] = "false" if setting == "required" else ""
                count += 1
        env["GIT_CONFIG_COUNT"] = str(count)
    return verify_checkout(key, entry, checkout, root, env=env)


def fetch_checkout(checkout, address, commit, *, protocol="https"):
    env = isolated_git_env(protocol)
    git(checkout, "init", "--quiet", "--template=", "--object-format=sha1", env=env)
    git(checkout, "fetch", "--depth=1", "--no-tags", "--no-auto-gc",
        "--recurse-submodules=no", "--", address, commit, env=env)
    # Keep checkout bytes equal to the pinned blobs even with tracked attributes.
    attributes = checkout / ".git/info/attributes"
    attributes.parent.mkdir(exist_ok=True)
    attributes.write_text("* -text -crlf -ident -filter -working-tree-encoding\n", encoding="ascii")
    git(checkout, "-c", "core.autocrlf=false", "checkout", "--quiet", "--detach",
        "--no-recurse-submodules", commit, "--", env=isolated_git_env())


def publish(checkout, destination):
    # POSIX rename can replace even an empty directory created during verification.
    source, target = os.fsencode(checkout), os.fsencode(destination)
    libc = ctypes.CDLL(None, use_errno=True)
    if sys.platform == "darwin":
        result = libc.renamex_np(source, target, 4)  # RENAME_EXCL
    elif sys.platform == "linux" and hasattr(libc, "renameat2"):
        result = libc.renameat2(-100, source, -100, target, 1)  # AT_FDCWD, RENAME_NOREPLACE
    elif os.name == "nt":
        checkout.rename(destination)
        return
    else:
        raise PinError("atomic publication without replacement is unavailable on this platform")
    if result:
        error = ctypes.get_errno()
        raise OSError(error, os.strerror(error), destination)


def fetch_one(key, entry, base):
    if key.startswith("SB."):
        raise PinError("security benchmark entries cannot be fetched")
    if entry["kind"] != "git":
        raise PinError("tree entries cannot be fetched")
    address = entry["url"]
    if address is not None:
        url = urlsplit(address)
        if url.scheme != "https" or not url.hostname or url.username is not None:
            raise PinError("fetch requires an HTTPS address without credentials")

    folder = PurePosixPath(entry["local"][0]).name
    if not folder:
        raise PinError("first local path must name a checkout folder")
    base = base.resolve()
    destination = base / folder
    for candidate in local_candidates(entry, [base]):
        if os.path.lexists(candidate):
            return f"existing {verify_local(key, entry, candidate).pin_check}"
    if address is None:
        raise PinError("fetch requires a registered HTTPS address")

    base.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix=".measure-fetch-", dir=base) as temporary:
        checkout = Path(temporary)
        fetch_checkout(checkout, address, entry["commit"])
        corpus = verify_local(key, entry, checkout)
        try:
            publish(checkout, destination)
        except FileExistsError:
            return f"existing {verify_local(key, entry, destination).pin_check}"
    return f"fetched {corpus.pin_check}"


def fetch_corpora(entries, keys, base):
    exit_code = 0
    for key in keys:
        try:
            if exit_code == 130:
                raise PinError("skipped after interrupt")
            if key.startswith("SB."):
                raise PinError("security benchmark entries cannot be fetched")
            if key not in entries:
                raise PinError("unknown corpus key")
            detail = fetch_one(key, entries[key], base)
        except KeyboardInterrupt:
            print(key, "refused", "interrupted", sep="\t")
            exit_code = 130
        except (ValueError, OSError, RuntimeError) as error:
            print(key, "refused", " ".join(str(error).split()), sep="\t")
            exit_code = exit_code or 3
        else:
            print(key, "ok", detail, sep="\t")
    return exit_code
