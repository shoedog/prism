"""Authenticate the full base RED population and compare both routes on candidate."""
import argparse
import hashlib
import json
import re
from pathlib import Path

HERE = Path(__file__).resolve().parent
FIXTURES = HERE.parents[1] / "fixtures/dfg_xread"
ROUTES = ("Manual", "Query")
RED_LIB = {
    "later_declarators_define", "for_init_and_condition_define", "masked_first_declarators_define",
    "initializer_bodies_define", "inner_carrier_inside_method_defines", "bare_member_defines",
    "evaluated_bounds_define", "unknown_callee_argument_defines", "routes_and_owners_agree",
    "gain_kills_stale_edge", "alias_witnesses", "evaluation_gate", "builtin_gain_refusals", "parenthesized_java_alias",
    "deferred_lambda_arguments",
}


def read(path):
    return json.loads(path.read_bytes())


def inventory():
    allocation = read(HERE.parent / "slice_allocation.json")["allocations"]
    assigned = {i for i, s in allocation.items() if s == "S5"}
    positions = [json.loads(line) for line in (FIXTURES / "positions.jsonl").read_bytes().splitlines()]
    rows = {r["id"]: [r["text"], "gain"] for r in positions if r["id"] in assigned}
    groups = [read(HERE / (group + ".json")) for group in ("additions", "controls", "grammar")]
    assert list(map(len, [rows, *groups])) == [5, 39, 51, 2]
    for group in groups:
        assert rows.keys().isdisjoint(group)
        rows.update(group)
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
    for match in re.finditer(r"\bS5ROW (\{.*\})$", raw, re.M):
        row = json.loads(match[1])
        key = row["id"], row["route"], row["owner"]
        if key in rows:
            raise ValueError(f"duplicate observation {key}")
        rows[key] = row
    return rows


def check(directory, candidate=False):
    expected = inventory()
    base_raw = (directory / "base-red.txt").read_text()
    base = observations(base_raw)
    errors = []

    def require(ok, message):
        if not ok:
            errors.append(str(message))

    def compare_keys(label, actual, wanted):
        require(set(actual) == set(wanted),
                f"{label} missing={sorted(set(wanted)-set(actual))} extra={sorted(set(actual)-set(wanted))}")

    compare_keys("base ownership", base, expected)
    require("2 passed; 2 failed" in base_raw, "base AST test selection/result")
    expected_failures = {k for k, state in expected.items() if state == "gain"}
    failures = {k for k, row in base.items() if not row["ok"]}
    compare_keys("base failed IDs, routes and owners", failures, expected_failures)
    for k in sorted(expected_failures & base.keys()):
        require(base[k]["exact"] == base[k]["gains"] == 0, ("base already defines", k))
    lib = (directory / "base-lib-red.txt").read_text()
    # --nocapture can place the final OK on a separate line. The summary names
    # every failing test, and the exact denominator proves the controls ran too.
    failed = set(re.findall(r"^    [\w:]+::xread_s5_(\w+)$", lib, re.M))
    compare_keys("base lib failure set", failed, RED_LIB)
    lib_src = (HERE.parents[2] / "src/ast/def_sites/updates_tests.rs").read_text()
    all_lib = set(re.findall(r"^fn xread_s5_(\w+)\(", lib_src, re.M))
    require(f"{len(all_lib)-len(RED_LIB)} passed; {len(RED_LIB)} failed" in lib,
            "base lib test selection/result")
    if candidate:
        raw = (directory / "candidate-witnesses.txt").read_text()
        current = observations(raw)
        require("4 passed; 0 failed" in raw, "candidate AST test selection/result")
        compare_keys("candidate ownership", current, expected)
        for k in sorted(expected.keys() & base.keys() & current.keys()):
            old, new = base[k], current[k]
            gain = expected[k] == "gain" or (
                expected[k] == "grammar" and old["paren"] and old["exact"] == 0)
            require(new["ok"] and new["gains"] == int(gain)
                    and new["exact"] == old["exact"] + int(gain)
                    and (not gain or new["valid"]), ("candidate expectation", k))
            require(all(new[f] == old[f] for f in ("previous", "removed", "paren")),
                    ("existing contribution or grammar changed", k))
    if errors:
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
        "controls": 51, "grammar": 2}, indent=2))
