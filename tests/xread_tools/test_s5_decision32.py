"""Decision 32 binds two different source definitions to the same exact use."""
from copy import deepcopy
import hashlib
from pathlib import Path

import pytest

from compare_layers import lines
from fixture_root import fixture_root
from run_layers import check_l2_edge
from s0b_locks import validate_lock
from s1a_l2_effects import check_removals, check_rows, load_effects
from s2_controls import staging

ROOT = fixture_root()
DECISION = "s5_l2_t064.v1.json"
SOURCE = ROOT / "c/t07_forms.c"
PIN = next(r for r in lines(ROOT / "rows.jsonl") if r["id"] == "T064")


def entry():
    entries = load_effects(ROOT, completed=("S5",), subset_ids={"T064"})
    assert "T064" in entries
    return entries["T064"]


def test_amendment_binds_frozen_source_annotation_and_decision_bytes():
    assert PIN["tag"] == "PIN" and PIN["def"]["line"] == 9
    assert "T064" not in load_effects(ROOT, completed=("S4b",))
    record = entry()
    assert record["annotation"] == PIN
    assert hashlib.sha256(SOURCE.read_bytes()).hexdigest() == record["source_sha256"]
    assert SOURCE.read_bytes()[282:285] == b"o++"
    raw = (Path(__file__).parent / DECISION).read_bytes()
    assert validate_lock(DECISION, raw)["rows"]["T064"] == record
    with pytest.raises(ValueError, match="SHA-256"):
        validate_lock(DECISION, raw + b"\n")
    damaged = deepcopy(PIN)
    damaged["use_line"] += 1
    with pytest.raises(ValueError):
        check_rows([damaged], {"T064": record}, published=True)


@pytest.mark.parametrize("side", ["historical", "bound", "parameter"])
@pytest.mark.parametrize("fault", [None, "missing", "confidence", "doubt", "kill_line",
                                   "from.file", "to.file", "from.start_byte", "from.end_byte",
                                   "to.start_byte", "to.end_byte", "duplicate", "extra"])
def test_t064_exact_endpoints_and_killer(side, fault):
    record = entry()
    row, = check_rows([PIN], {"T064": record}, published=True)
    base = lines(ROOT / "goldens/c/t07_forms.edges.jsonl")
    historical, = [e for e in base if (e["from"]["start_byte"], e["to"]["start_byte"]) == (241,299)]
    candidate = deepcopy(base)
    parameter = next(e for e in candidate if e == historical)
    parameter.update(confidence="nameonly", doubt="killed", kill_line=10)
    bound = deepcopy(historical)
    bound["from"].update(line=10, start_byte=282, end_byte=283)
    candidate.append(bound)
    edges = base if side == "historical" else candidate
    selected = {"historical": historical, "bound": bound, "parameter": parameter}[side]
    if fault == "missing":
        edges.remove(selected)
    elif fault == "duplicate":
        edges.append(deepcopy(selected))
    elif fault == "extra":
        extra = deepcopy(bound if side == "historical" else selected)
        if side != "historical":
            extra["to"]["start_byte"] += 1
            extra["to"]["end_byte"] += 1
        edges.append(extra)
    elif fault == "doubt":
        selected["doubt"] = "sameline"
    elif fault == "kill_line":
        selected["kill_line"] = 9
    elif fault == "confidence":
        selected["confidence"] = "unknown"
    elif fault:
        endpoint, field = fault.split(".")
        selected[endpoint][field] = "other.c" if field == "file" else selected[endpoint][field] + 1
    errors, provisional = [], []
    check_l2_edge(row, base, candidate, SOURCE.read_text(), False, errors, provisional)
    assert not provisional
    assert bool(errors) == bool(fault), (side, fault, errors)


def test_t064_exact_owner_span_delta():
    record = entry()
    def obs(spans):
        return {"files":[{"path":"t07_forms.c", "sha256":record["source_sha256"], "owners":[
            {"owner":["function_definition", 228, 356, "t064"], "root":False, "spans":spans}]}]}
    gain = dict(start=282, end=283, path="o", text="o", line=10)
    base = obs([])
    check_removals(record, base, obs([gain]))
    for bad in [[], [gain,gain], [dict(gain,end=285)], [dict(gain,path="a")],
                [gain,dict(gain,start=285,end=286)], [dict(gain,line=9)]]:
        with pytest.raises(ValueError):
            check_removals(record, base, obs(bad))


def test_t064_staging_rejects_tampered_route():
    from l2_routing import validate_routing
    for stage, expected in [("S4b","main"), ("S5","fixed")]:
        route = staging(stage)
        assert route["rows"]["T064"] == expected
        route["rows"]["T064"] = "main" if expected == "fixed" else "fixed"
        with pytest.raises(ValueError):
            validate_routing(route, route["completed"])
