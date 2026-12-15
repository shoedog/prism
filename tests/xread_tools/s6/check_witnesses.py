"""Authenticate the full base RED population and compare both routes on candidate."""
import argparse
from collections import Counter, defaultdict
import hashlib
import json
import re
from pathlib import Path

HERE = Path(__file__).resolve().parent
FIXTURES = HERE.parents[1] / "fixtures/dfg_xread"
ROUTES = ("Manual", "Query")
# Canonical {id: [token, state]} from s6-plan/witnesses/offsets.json plus
# cpp/w31_reference_to_array@43. The extra eight pa sites have a separate pin.
PLAN = "a5480290b5953e200a0c5a50b88f6781a0568b1ccaf9be8b00385743093d9d05"
UNMARKED = "d01c5d466a9e15c45432ea5c691ca34947bc2b6ccb37734bae07d7cdf4a401fa"
RED_LIB = {
    "pointer_and_reference_to_array_define",
    "direct_init_defines",
    "later_declarators_define",
    "for_init_and_init_statement_define",
    "statement_hosts_define",
    "keywords_define",
    "macro_values_define",
    "shadowing_declaration_defines",
    "evaluated_contexts_define",
    "routes_and_owners_agree",
    "gain_reaches_use",
    "parity_with_parsed_twin",
    "alias_witness",
    "literal_spellings",
    "macro_interval",
    "macro_list",
    "macro_value_positions",
    "refusal_trace",
    "discard_and_lambda_scope",
    "enclosing_callee",
    "keyword_prefix",
    "hidden_qualification",
    "identifier_spellings",
    "incomplete_and_digit_separator",
}


def read(path):
    return json.loads(path.read_bytes())


def inventory(include_unmarked=False):
    allocation = read(HERE.parent / "slice_allocation.json")["allocations"]
    assigned = {i for i, s in allocation.items() if s == "S6"}
    positions = [json.loads(line) for line in (FIXTURES / "positions.jsonl").read_bytes().splitlines()]
    rows = {r["id"]: [r["text"], "gain"] for r in positions if r["id"] in assigned}
    groups = [read(HERE / (group + ".json")) for group in ("additions", "controls")]
    assert list(map(len, [rows, *groups])) == [1, 34, 83]
    for group in groups:
        assert rows.keys().isdisjoint(group)
        rows.update(group)
    if hashlib.sha256(json.dumps(rows, sort_keys=True).encode()).hexdigest() != PLAN:
        raise ValueError("manifest differs from reviewed plan markers")
    if include_unmarked:
        extra = read(HERE / "unmarked.json")
        if hashlib.sha256(json.dumps(extra, sort_keys=True).encode()).hexdigest() != UNMARKED:
            raise ValueError("unmarked gain inventory changed")
        rows.update(extra)
    frames = read(HERE / "witness-owners.json")
    assert set(frames) == {i.split("@")[0] for i in rows}
    keys = {}
    for fixture, frame in frames.items():
        lang, stem = fixture.split("/")
        path = HERE / f"{stem}.{lang}"
        if not path.exists():
            path = (FIXTURES / fixture).with_suffix("." + lang)
        src = path.read_bytes()
        assert hashlib.sha256(src).hexdigest() == frame["sha256"], fixture
        owners = frame["owners"]
        assert len(set(owners)) == len(owners) and f"0..{len(src)}" in owners, fixture
        for ident, (token, state) in rows.items():
            stem, byte = ident.split("@")
            if stem != fixture:
                continue
            start = int(byte)
            end = start + len(token.encode())
            assert src[start:end] == token.encode(), ident
            inside = []
            for owner in owners:
                lo, hi = map(int, owner.split(".."))
                if lo <= start and end <= hi:
                    inside.append(owner)
            assert len(inside) >= 2, ident
            for route in ROUTES:
                for owner in inside:
                    keys[ident, route, owner] = state
    return keys


def observations(raw):
    rows = {}
    for match in re.finditer(r"\bS6ROW (\{.*\})$", raw, re.M):
        row = json.loads(match[1])
        key = row["id"], row["route"], row["owner"]
        if key in rows:
            raise ValueError(f"duplicate observation {key}")
        rows[key] = row
    return rows


def full_observations(raw, expected, frames, candidate):
    # Both passes over shared fixtures must cover all owners, even disjoint
    # owners and those emitting nothing. The Rust side validates gain geometry.
    groups = set()
    gains = defaultdict(Counter)
    for (ident, route, owner), state in expected.items():
        fixture = ident.split("@")[0]
        groups.add(("gains" if state == "gain" else "controls", fixture))
        if candidate and state == "gain":
            gains[fixture, route, owner][ident] += 1
    wanted = {(group, fixture, route, owner) for group, fixture in groups
              for route in ROUTES for owner in frames[fixture]["owners"]}
    result = {}
    additions = {}
    for match in re.finditer(r"\bS6FULL (\{.*\})$", raw, re.M):
        row = json.loads(match[1])
        key = row["group"], row["fixture"], row["route"], row["owner"]
        if key in result or key not in wanted:
            raise ValueError(f"duplicate or unexpected full observation {key}")
        if Counter(row["gains"]) != gains[key[1:]]:
            raise ValueError(f"full observation gain mismatch {key}: {row['gains']}")
        if row["route"] == "Query" and (not isinstance(row["live"], list) or row["live"] != row["projected"]):
            raise ValueError(f"live spans differ from projection {key}")
        # The additions test validates each record's exact fields. Compare
        # entire ordered contributions across passes, including the controls.
        records = row["records"]
        if (not isinstance(records, list) or len(records) != len(row["gains"])
                or additions.setdefault(key[1:], records) != records):
            raise ValueError(f"added records differ across passes {key}")
        result[key] = Counter(row["retained"]), Counter(row["removed"])
    if result.keys() != wanted:
        raise ValueError(f"missing full observations {sorted(wanted - result.keys())}")
    return result


def selected(raw, passed, failed):
    summaries = re.findall(r"^test result: (.*)$", raw, re.M)
    status = "FAILED" if failed else "ok"
    return passed > 0 and len(summaries) == 1 and summaries[0].startswith(
        f"{status}. {passed} passed; {failed} failed; 0 ignored;")


def check(directory, candidate=False):
    expected = inventory(include_unmarked=True)
    base_raw = (directory / "base-red.txt").read_text()
    base = observations(base_raw)
    errors = []

    def require(ok, message):
        if not ok:
            errors.append(str(message))

    def compare_keys(label, actual, wanted):
        require(set(actual) == set(wanted),
                f"{label} missing={sorted(set(wanted)-set(actual))} extra={sorted(set(actual)-set(wanted))}")

    def owner_frames(raw):
        frames = {}
        for match in re.finditer(r"\bS6FRAME (\{.*\})$", raw, re.M):
            doc = json.loads(match[1])
            name, actual = doc["fixture"], doc["owners"]
            require(frames.setdefault(name, actual) == actual, ("inconsistent owner census", name))
        return frames

    pins = read(HERE / "witness-owners.json")
    prior = full_observations(base_raw, expected, pins, False)
    native = owner_frames(base_raw)
    observed_frames = {k: dict(sha256=pins[k]["sha256"], owners=v) for k,v in native.items() if k in pins}
    if not candidate:
        (directory / "base-witness-owners.json").write_text(json.dumps(observed_frames, sort_keys=True, indent=2)+"\n")
    require(observed_frames == pins and native.keys() == pins.keys(), "pinned base owner census")
    compare_keys("base ownership", base, expected)
    require(selected(base_raw, 1, 2), "base AST test selection/result")
    expected_failures = {k for k, state in expected.items() if state == "gain"}
    failures = {k for k, row in base.items() if not row["ok"]}
    compare_keys("base failed IDs, routes and owners", failures, expected_failures)
    for k in sorted(expected_failures & base.keys()):
        require(not base[k]["cover"] and base[k]["exact"] == base[k]["gains"] == 0, ("base already defines", k))
    lib = (directory / "base-lib-red.txt").read_text()
    # --nocapture can place the final OK on a separate line. The summary names
    # every failing test, and the exact denominator proves the controls ran too.
    failed = set(re.findall(r"^    [\w:]+::xread_s6_(\w+)$", lib, re.M))
    compare_keys("base lib failure set", failed, RED_LIB)
    lib_src = "\n".join((HERE.parents[2] / "src/ast/def_sites" / name).read_text()
                        for name in ("builtin_declarators_tests.rs", "builtin_r1_tests.rs", "builtin_r2_tests.rs"))
    all_lib = set(re.findall(r"^fn xread_s6_(\w+)\(", lib_src, re.M))
    require(RED_LIB <= all_lib and len(all_lib) == 42 and selected(lib, 18, 24),
            "base lib test selection/result")
    if candidate:
        raw = (directory / "candidate-witnesses.txt").read_text()
        require(owner_frames(raw) == native, "candidate owner census drift")
        current = observations(raw)
        require(selected(raw, 3, 0), "candidate AST test selection/result")
        full = full_observations(raw, expected, pins, True)
        for k in prior:
            require(prior[k] == full[k], ("full observation changed", k))
        compare_keys("candidate ownership", current, expected)
        for k in sorted(expected.keys() & base.keys() & current.keys()):
            old, new = base[k], current[k]
            gain = expected[k] == "gain"
            require(new["ok"] and new["gains"] == int(gain)
                    and new["exact"] == old["exact"] + int(gain)
                    and (not gain or new["valid"]), ("candidate expectation", k))
            require(all(new[f] == old[f] for f in ("previous", "removed")),
                    ("existing contribution or grammar changed", k))
    if errors:
        print(json.dumps({"failed_base_rows": sorted(failures), "failed_base_lib": sorted(failed),
                          "validation_errors": errors}, indent=2), flush=True)
        raise ValueError("\n".join(errors))
    return sorted(failures)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--candidate", action="store_true")
    args = parser.parse_args()
    failures = check(args.directory, args.candidate)
    print(json.dumps({"failed_base_rows": failures, "distinct_per_route": {
        r: len({i for i, route, _ in failures if r == route}) for r in ROUTES},
        "controls": 83}, indent=2))
