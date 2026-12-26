"""The C programs, saved parse records and prism-shaped call sites of the C oracle tests.

After a change to a fixture program or to what a record holds, write the records again from
`scripts/`: `python3 -m measure.tests.c_calls_fixtures`."""

from __future__ import annotations

import json
from pathlib import Path
import unittest

from .helpers import MEASURE

FIXTURES = MEASURE / "fixtures" / "c_calls"


def libclang():
    """The loaded libclang, or a skip: parse tests need it, verdict tests do not."""
    from ..c_calls_clang import Clang, ClangUnavailable

    try:
        return Clang()
    except ClangUnavailable as error:
        raise unittest.SkipTest(str(error)) from error


class Case:
    def __init__(self, name, *, fixtures=FIXTURES):
        self.root = fixtures / name
        self.repo = self.root / "repo"

    def units(self, units="units"):
        return json.loads((self.root / f"{units}.json").read_text(encoding="utf-8"))["units"]

    def records(self, units="units"):
        """The saved parse records: what a fresh parse of these units wrote."""
        text = (self.root / f"{units}.records.jsonl").read_text(encoding="utf-8")
        return [json.loads(line) for line in text.splitlines()]

    def site(self, file, snippet, *targets, nth=0, callee=None, origin="Source"):
        """A call site as `nav call-stats --dump-sites` writes it, for the nth `snippet` in `file`."""
        data = (self.repo / file).read_bytes()
        start = -1
        for _ in range(nth + 1):
            start = data.index(snippet.encode(), start + 1)
        line = data.count(b"\n", 0, start) + 1
        name = callee or snippet.split("(")[0]
        return {
            "record_kind": "call_site", "origin": origin, "call_kind": "Call",
            "callee_text": name, "source_callee_text": name, "drop": None, "exact_target": None,
            "caller": {"file": file, "name": "caller", "start_line": line, "end_line": line},
            "source_span": {"file": file, "line": line, "start_byte": start,
                            "end_byte": start + len(snippet.encode())},
            "resolved_targets": list(targets),
        }


def target(file, name, start_line, end_line=None, confidence="exact"):
    return {"function_id": {"file": file, "name": name, "start_line": start_line,
                            "end_line": end_line or start_line},
            "confidence": confidence, "kind": "free_single"}


def verdicts(sites, records):
    """{(file, line, callee, target file, target line): (verdict, reason)} for the judged sites."""
    from ..c_calls_verdict import judge_sites, load_sites

    rows = judge_sites(load_sites(sites), records)
    return {(row["file"], row["line"], row["callee"], row["target"]["file"],
             row["target"]["start_line"]): (row["verdict"], row["reason"]) for row in rows}


def only(sites, records):
    """The single row of one site with one target."""
    from ..c_calls_verdict import judge_sites, load_sites

    rows = judge_sites(load_sites(sites), records)
    if len(rows) != 1:
        raise AssertionError(rows)
    return rows[0]


def outcome(site, records):
    row = only([site], records)
    return row["verdict"], row["reason"]


def write_jsonl(path: Path, records):
    path.write_text("".join(json.dumps(record) + "\n" for record in records), encoding="utf-8")


def saved_units():
    for path in sorted(FIXTURES.glob("*/units*.json")):
        yield path.parent.name, path.stem


def regenerate():
    from ..c_calls_clang import Clang
    from ..c_calls_parse import parse_unit

    clang = Clang()
    for name, units in saved_units():
        case = Case(name)
        write_jsonl(case.root / f"{units}.records.jsonl",
                    [parse_unit(clang, unit, case.repo, case.root) for unit in case.units(units)])


if __name__ == "__main__":
    regenerate()
