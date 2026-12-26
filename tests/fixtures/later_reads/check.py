"""Run with python3.13 -B check.py SCRATCH PROBE after oracle.py.

Build PROBE from probe.rs using a release build of Prism.
"""

import json
import os
from pathlib import Path
import re
import subprocess
import sys


FORMALS = {
    "single": "g/p",
    "positional": "g/p",
    "nested_argument": "g/p",
    "keyword": "g/p",
    "bare_after_attribute": "g/p",
    "constructor_positional": "__init__/p",
    "constructor_keyword": "__init__/p",
    "statements": "g/p",
    "false_feed": "seen/p",
    "false_wrapped": "seen/p",
    "assigned_call": "value/p",
    "sum_identity": "right/p",
    "sum_constant": "right/p",
    "returned_call": "value/p",
    "same_callee": "g/p",
    "three_reads": {"py": "g3/c", "go": "three/c"},
    "wrapped_call": "g/p",
    "comprehension_call": "g/p",
    "literal_bound": "g/p",
    "literal_callback": "g/p",
    "literal_iife": "g/p",
    "literal_goroutine": "g/p",
    "literal_defer": "g/p",
    "literal_capture": "g/p",
    "literal_then_outside": "g/p",
    "nested_own": "g/p",
    "nested_capture": "g/p",
    "nested_method": "g/p",
}
CALLABLE_REFUSALS = {
    "literal_outside_first", "literal_inside_first", "sibling_literals",
    "literal_capture_write", "literal_outer_write", "nested_capture_write",
}
REFUSED = {
    "attribute_keyword", "composite_literal", "receiver", "return_operand",
    "assignment", "sink_operands", "comprehension", "loop_analogue", "condition",
    "walrus", "write_before", "write_between", "write_after", "shadow", "default",
    "field", "address_taken", "field_write", "index_write", "pointer_write",
}
STORAGE_REFUSALS = {
    "escaped_store": "g/p",
    "implicit_address": "number/p",
    "aliased_field_write": "showBox/p",
}


def section(output, mark):
    return re.search(rf"^{mark} .*(?:\n  .*)*", output, re.MULTILINE).group()


def exact_formal(section_output, formal):
    return f"  out DataFlow(Exact) {formal}/Def:" in section_output


def checks(row, output):
    case, arm, language = (row[key] for key in ("name", "arm", "lang"))
    final = section(output, "read")
    formal = FORMALS.get(case)
    if isinstance(formal, dict):
        formal = formal[language]
    if formal:
        yield "argument's own exact formal", exact_formal(final, formal)
        reached = f"reached {formal}/Def:" in output
        if case in {"nested_capture", "nested_method"}:
            yield "split baseline also lacks a walk from the outer definition", not reached
        else:
            yield "the argument's formal is reached by the walk", reached
        if arm == "one" and case != "single":
            edge_rows = final.splitlines()[1:]
            yield "physical Use participates only in DataFlow", all(
                row.lstrip().startswith(("in DataFlow(", "out DataFlow("))
                for row in edge_rows
            )
    if arm == "one" and case in REFUSED:
        yield "later Use remains absent", final == "read absent"
    if case in CALLABLE_REFUSALS:
        if arm == "one":
            yield "later Use remains absent", final == "read absent"
        else:
            yield "split control binds the argument", exact_formal(final, "g/p")
    if case == "literal_then_outside":
        outside = section(output, "outside")
        if arm == "one":
            yield "the outside read cannot borrow the literal's Use", outside == "outside absent"
        else:
            yield "the separate outside read binds its own formal", exact_formal(outside, "seen/p")
    if arm == "split" and case in {"field_write", "index_write", "pointer_write"}:
        target = "g/p" if language == "py" else {
            "field_write": "showBox/p",
            "index_write": "showSlice/p",
            "pointer_write": "showPointer/p",
        }[case]
        yield "split projected-write control binds the argument", exact_formal(final, target)
    if arm == "split" and case == "field_write" and language == "go":
        incoming = [line for line in final.splitlines() if "in DataFlow" in line and "/x.id/Def:" in line]
        second_write = Path(row["path"]).read_text().splitlines().index("    x.id = 2") + 1
        yield "only the second field definition reaches the later read", len(incoming) == 1 and f"/x.id/Def:{second_write}:" in incoming[0]
    if case in STORAGE_REFUSALS:
        if arm == "one":
            yield "later Use remains absent", final == "read absent"
        else:
            yield "split control binds the argument", exact_formal(final, STORAGE_REFUSALS[case])
    if case == "aliased_field_write" and arm == "split":
        yield "the old field label matches the split baseline", "in DataFlow(Exact) realMain/x.id/Def:" in final
    if case in {"false_feed", "false_wrapped"}:
        yield "unrelated assignment stays unreachable", "reached=false" in section(output, "sink")
    if case == "first_formal":
        yield "first formal stays reachable", "reached first/p/Def:" in output
        yield "no edge to unused second formal", "  out DataFlow" not in final
    if case == "conditional_order":
        if language == "py":
            yield "earlier argument keeps its edge", exact_formal(section(output, "first"), "value/p")
            if arm == "one":
                yield "else operand remains absent", final == "read absent"
        else:
            yield "existing branch argument keeps its edge", exact_formal(final, "g/p")
    if case in {"assigned_call", "sum_identity", "sum_constant"}:
        yield "the returned value reaches the sink", "reached=true" in section(output, "sink")
    if case == "escaped_store" and arm == "split":
        incoming = "NameOnly(CfgIncomplete)" if language == "py" else "Exact"
        yield "split-line label reaches the argument", f"in DataFlow({incoming})" in final
    if case == "three_reads":
        middle_formal = "g3/b" if language == "py" else "three/b"
        yield "middle argument's own exact formal", exact_formal(section(output, "middle"), middle_formal)


root, probe = map(Path, sys.argv[1:])
os.environ.setdefault("RAYON_NUM_THREADS", "1")
failures = []
total = 0
with (root / "graph.txt").open("w") as receipt:
    for row in json.loads((root / "cases.json").read_text()):
        label = (row["lang"], row["name"], row["arm"])
        marks = [f"{key}={byte}" for key, byte in row["marks"].items()]
        result = subprocess.check_output([probe, row["path"], *marks], text=True)
        print(*label, file=receipt)
        print(result, end="", file=receipt)
        for description, ok in checks(row, result):
            total += 1
            if not ok:
                failures.append((*label, description))
for failure in failures:
    print(*failure)
print(f"{total - len(failures)}/{total} graph assertions passed")
sys.exit(bool(failures))
