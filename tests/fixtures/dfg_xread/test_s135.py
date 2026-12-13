"""Check the S7 read and both write controls against the frozen fixture itself."""
import json
from pathlib import Path


def test_s135_condition_and_arms():
    root = Path(__file__).parent
    source = (root / "cpp/s02_scope.cpp").read_bytes()
    positions = map(json.loads, (root / "positions.jsonl").read_bytes().splitlines())
    actual = [(row["start"], source[row["start"]:row["end"]], row["truth"], row["role"], row["rows"])
              for row in positions if row["fixture"] == "cpp/s02_scope" and row["line"] == 10]
    assert actual == [(206, b"o", "READ", "target-cond", ["S135"]),
                      (210, b"x", "WRITE", "assign-target", ["S135B"]),
                      (214, b"y", "WRITE", "assign-target", ["S135C"])]
