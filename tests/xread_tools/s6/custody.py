"""Bind the checked-out candidate, including dirty and added files, to this attempt."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys


def inventory():
    listing = subprocess.check_output(
        ["git", "ls-files", "-t", "-z", "--cached", "--others", "--exclude-standard"])
    # An ignored module or fixture can still be compiled or read. Exclude
    # interpreter caches, not user-ignored source files under these roots.
    listing += subprocess.check_output([
        "git", "ls-files", "-t", "-z", "--others", "--ignored", "--exclude-standard", "--",
        "src", "crates", "vendor", "examples", "tests", "scripts", ".cargo", "Cargo.*", "build.rs",
        ":(exclude)**/__pycache__/**", ":(exclude)**/.pytest_cache/**"])
    files = {}
    for entry in listing.split(b"\0"):
        if not entry:
            continue
        name = os.fsdecode(entry[2:])
        path = Path(name)
        if entry.startswith(b"S ") and not path.exists():  # sparse checkout
            continue
        if path.is_symlink() or not path.is_file():
            raise ValueError(f"missing or non-regular candidate input: {name}")
        files[name] = hashlib.sha256(path.read_bytes()).hexdigest()
    if not files:
        raise ValueError("empty candidate inventory")
    return files


def main(action, receipt):
    current = inventory()
    if action == "record":
        with receipt.open("x") as out:
            json.dump(current, out, indent=2, sort_keys=True)
            out.write("\n")
        print(f"Custody recorded {len(current)} candidate inputs")
    elif action == "check":
        saved = json.loads(receipt.read_bytes())
        drift = sorted(k for k in saved.keys() | current.keys() if saved.get(k) != current.get(k))
        if drift:
            raise ValueError("candidate input drift: " + ", ".join(drift))
    else:
        raise ValueError(action)


if __name__ == "__main__":
    main(sys.argv[1], Path(sys.argv[2]))
