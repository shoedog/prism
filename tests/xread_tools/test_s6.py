"""S6 has one frozen span obligation and no newly allocated edge rows."""
from collections import Counter
from pathlib import Path
import json

import pytest

from s2_controls import staging
from s6.check_witnesses import inventory


def test_s6_staging():
    old, new = staging("S5"), staging("S6")
    for key in ("rows", "issues", "spans", "anchors"):
        assert old[key] == new[key]
    assert Counter(new["rows"].values()) == {"fixed": 193, "main": 142}
    assert "S6" in new["completed"]


def test_s6_manifests():
    keys = inventory()
    cases = {ident: state for (ident, _, _), state in keys.items()}
    assert len(cases) == 118 and Counter(cases.values())["gain"] == 35
    assert cases["cpp/w31_reference_to_array@43"] == "gain"
    assert cases["cpp/builtin@5368"] == "absent"
    for (ident, route, owner), state in keys.items():
        assert keys[ident, "Manual" if route == "Query" else "Query", owner] == state
    completion = json.loads((Path(__file__).parent / "completed_slices.json").read_bytes())
    assert ("S6" in completion["completed"]) != ("S6" in completion["required_before_admission"])


def test_s6_profile_lists_corpus_sites_before_stop():
    from s6_profile import summarize, stop_on_sites
    site = dict(path="a.cpp", start=24, end=25, name="p", line=2,
                source="  int (*p)[2] = 0;", host="expression_statement",
                ground="copy", assignment_capture=True, twins=["q"])
    result = summarize("redis", [site])
    assert result["hosts"] == {"expression_statement": 1}
    assert result["grounds"] == {"copy": 1}
    assert result["assignment_capture"] == {"present": 1}
    assert result["sites"] == [site]
    with pytest.raises(ValueError, match=r"a.cpp:2.*int \(\*p\)"):
        stop_on_sites(result)
    stop_on_sites(summarize("redis", []))
