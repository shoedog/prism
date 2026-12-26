"""`measure oracle c-calls`: admit the runs, parse in the guarded worker, join and report."""

from __future__ import annotations

import json
import os
from pathlib import Path, PurePosixPath
import platform
import subprocess
import sys
from tempfile import TemporaryDirectory
from types import SimpleNamespace

from . import c_calls_verdict as verdicts
from .c_calls_clang import Clang, ClangUnavailable
from .edges import canonical
from .inputs import git, json_object, jsonl_objects, sha256_file
from .oracle_inputs import source
from .receipt import HOST_ENV, admit, gate_binding
from .run import DEFAULT_GUARD, claim_output, guard_env, guarded, kit_dirty

SCHEMA = "prism.measure.c-calls/1"
SCRIPTS = Path(__file__).resolve().parents[1]
# The worker is isolated (-I): it gets this kit's directory and nothing from the environment.
WORKER = ("import runpy, sys; sys.path.insert(0, sys.argv.pop(1)); "
          "runpy.run_module('measure.c_calls_parse', run_name='__main__')")
LIMIT_GB = 8
UNIT_KEYS = {"file", "include_dirs", "defines", "overlay", "sysroot"}


class Refusal(ValueError):
    def __init__(self, code, reason):
        super().__init__(reason)
        self.code = code


def register(actions):
    parser = actions.add_parser("c-calls", help="grade C call targets with libclang (PROVISIONAL)")
    parser.add_argument("--run", required=True, type=Path, help="a `run --sites` directory")
    parser.add_argument("--base", type=Path, help="a second run: also list the transitions")
    parser.add_argument("--repo", required=True, type=Path, help="the files libclang reads")
    parser.add_argument("--units", required=True, type=Path, help="JSON: the files to parse")
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--libclang", type=Path)


def load_units(path, repo):
    """One compile run per unit. Relative paths are from the repo for `file` and
    `include_dirs`, or from the resolved units file for `overlay` and `sysroot`."""
    data = json_object(path.read_bytes())
    if not isinstance(data, dict) or set(data) != {"units"} or not isinstance(data["units"], list) \
            or not data["units"]:
        raise ValueError('units: expected {"units": [UNIT, ...]} with at least one unit')

    def strings(value):
        return isinstance(value, list) and all(
            isinstance(item, str) and item and "\0" not in item for item in value)

    for unit in data["units"]:
        if not isinstance(unit, dict) or not isinstance(unit.get("file"), str):
            raise ValueError("units: each unit is an object with a file")
        extra = unit.keys() - UNIT_KEYS
        if extra:
            raise ValueError(f"units: unknown member {sorted(extra)[0]!r} in {unit['file']}")
        name = PurePosixPath(unit["file"])
        main = (repo / name).resolve()
        if (name.is_absolute() or ".." in name.parts or repo not in main.parents
                or not main.is_file()):
            raise ValueError(f"units: {unit['file']} is not a file below --repo")
        for member in ("include_dirs", "defines"):
            if not strings(unit.get(member, [])):
                raise ValueError(f"units: {member} of {unit['file']} is not a list of strings")
        for member in ("overlay", "sysroot"):
            directory = unit.get(member)
            if directory is not None and not (isinstance(directory, str) and directory
                                              and (path.parent / directory).is_dir()):
                raise ValueError(f"units: {member} of {unit['file']} is not a directory: {directory}")
    return data["units"]


def admit_run(directory, entries):
    """(receipt, its digest, C call sites) of a successful run with a call-site dump."""
    record, digest = admit(directory, entries=entries, with_digest=True)
    if not record["options"]["sites"]:
        raise ValueError(f"{directory}: the run has no call-site dump; use `measure run --sites`")
    records = jsonl_objects(directory / "sites.jsonl.gz", record["artifacts"]["sites.jsonl.gz"])
    return record, digest, verdicts.load_sites(records)


def discover_sdkroot():
    if platform.system() != "Darwin":
        return None
    if sdkroot := os.environ.get("SDKROOT"):
        return sdkroot
    try:
        result = subprocess.run(["xcrun", "--show-sdk-path"], capture_output=True, text=True)
    except OSError:
        return None
    return (result.stdout.strip() or None) if result.returncode == 0 else None


def parse_units(job, stage):
    """Run the parse worker in the memory guard; the records are in job["out"]."""
    host = {key: os.environ[key] for key in HOST_ENV if key in os.environ}
    host["LC_ALL"] = "C"
    request = stage / "job.json"
    request.write_text(json.dumps(job), encoding="ascii")
    log = stage / "worker.stderr"
    attempt = guarded(DEFAULT_GUARD, LIMIT_GB,
                      [sys.executable, "-I", "-B", "-c", WORKER, str(SCRIPTS), str(request)],
                      guard_env(host, {}, DEFAULT_GUARD), stage / "worker.stdout", log)
    status = attempt["guard_status"]
    if status and status["kind"] == "host_quiet":
        raise Refusal(75, "host-quiet: the parse was not launched")
    if not status or status["kind"] != "child" or attempt["exit"] != 0:
        detail = log.read_text(encoding="utf-8", errors="replace").strip()
        raise Refusal(1, f"parse failed: {detail or attempt['exit']}")


def check_sources(run, records):
    """The files libclang read must be the bytes that prism read, or byte offsets mean nothing."""
    entry, _ = source(SimpleNamespace(receipt=run))
    if not entry["matches"]:
        raise ValueError("the run's source snapshot no longer matches its receipt")
    outside = set()
    for record in records():
        for file, digest in record["read"].items():
            if file not in entry["files"]:
                outside.add(file)
            elif entry["files"][file] != digest:
                raise ValueError(f"--repo differs from the run's snapshot: {file}")
    return sorted(outside)


def write_jsonl(path, rows):
    with path.open("wb") as stream:
        for row in rows:
            stream.write(canonical(row) + b"\n")


def report(totals):
    for origin in ("direct", "indirect"):
        for confidence, states in totals.get(origin, {}).items():
            for state, counts in states.items():
                text = ", ".join(f"{name} {count}" for name, count in counts.items())
                print(f"{origin} {confidence} {state}: {text}")


def judge(args, entries, stage, clang, gate):
    repo = args.repo.resolve()
    units_path = args.units.resolve(strict=True)
    units = load_units(units_path, repo)
    runs = dict(head=admit_run(args.run, entries))
    if args.base:
        runs["base"] = admit_run(args.base, entries)
        for key in ("key", "input_sha256"):
            if runs["base"][0]["corpus"][key] != runs["head"][0]["corpus"][key]:
                raise ValueError(f"--base and --run differ in their corpus {key}")
    parsed = stage / "parse.jsonl.gz"
    sdkroot = discover_sdkroot()
    parse_units(dict(libclang=clang.info["path"], repo=str(repo), units=units,
                     base=str(units_path.parent), out=str(parsed), sdkroot=sdkroot), stage)

    def records():
        return jsonl_objects(parsed)

    outside = check_sources(runs["head"][0], records)
    judges = {arm: verdicts.Judge(run[2]) for arm, run in runs.items()}
    health = dict(clean=0, with_errors=0)
    example = None
    for record in records():
        health["with_errors" if record["errors"] else "clean"] += 1
        if example is None and record["errors"]:
            diagnostic = record["diagnostics"][0]
            location = diagnostic["file"] or record["unit"]["file"]
            message = " ".join(diagnostic["message"].splitlines())
            example = f"{location}:{diagnostic['line']}: {message}"
        for item in judges.values():
            item.define(record)
    for record in records():
        for item in judges.values():
            item.read(record)
    rows = {arm: item.rows() for arm, item in judges.items()}
    totals = dict(verdicts.totals(rows["head"]), units=health,
                  sites=dict(total=len(runs["head"][2]),
                             without_target=sum(not s["targets"] for s in runs["head"][2])))
    if health["with_errors"] > health["clean"]:
        count = f"{health['with_errors']} of {sum(health.values())} parsed units had errors"
        warning = f"{count}. {example}"
        totals["warning"] = warning
        print(f"warning: {warning}", file=sys.stderr)
    files = ["parse.jsonl.gz", "verdicts.jsonl", "totals.json"]
    write_jsonl(stage / "verdicts.jsonl", rows["head"])
    if args.base:
        changes = verdicts.transitions(rows["base"], rows["head"])
        totals["transitions"] = verdicts.transition_totals(changes)
        write_jsonl(stage / "transitions.jsonl", changes)
        files.append("transitions.jsonl")
    (stage / "totals.json").write_bytes(canonical(totals) + b"\n")
    receipt = dict(
        schema=SCHEMA, libclang=clang.info, python=platform.python_version(),
        kit_commit=git(SCRIPTS, "rev-parse", "HEAD").decode("ascii").strip(),
        kit_dirty=kit_dirty(), gate_sha256=gate[0], gate_step_id=gate[1],
        inputs=dict(repo=str(repo), units_sha256=sha256_file(units_path),
                    files_not_in_run=outside,
                    runs=[dict(arm=arm, receipt_sha256=run[1], binary=run[0]["binary"]["sha256"])
                          for arm, run in runs.items()]),
        artifacts={name: sha256_file(stage / name) for name in files})
    if sdkroot is not None:
        receipt["sdkroot"] = sdkroot
    (stage / "c-calls-receipt.json").write_bytes(canonical(receipt) + b"\n")
    for name in (*files, "c-calls-receipt.json"):
        (stage / name).replace(args.out / name)
    report(totals)


def run(args, entries, *, gate_sha256=None, gate_step_id=None):
    try:
        gate_binding(gate_sha256, gate_step_id)
        try:
            clang = Clang(args.libclang)
        except ClangUnavailable as error:
            raise Refusal(3, str(error)) from error
        repo = args.repo.resolve(strict=True)
        out = args.out.resolve()
        if out == repo or repo in out.parents:
            raise ValueError("--out must be outside --repo")
        with claim_output(args.out), TemporaryDirectory(prefix=".stage-", dir=args.out) as stage:
            judge(args, entries, Path(stage), clang, (gate_sha256, gate_step_id))
        return 0
    except Refusal as error:
        print(f"measure oracle c-calls: {error}", file=sys.stderr)
        return error.code
    except (OSError, ValueError, KeyError, TypeError, RuntimeError) as error:
        print(f"measure oracle c-calls: {error}", file=sys.stderr)
        return 2
