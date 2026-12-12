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


def test_s6_update_member_is_free_of_the_campaign_directory():
    # attempt-01 stopped at check-samples: the strict oracle's inspection receipt of a Java fixture
    # update names the campaign's own copy (configuration digest, source path), so the S5 members
    # did not match although every count, span, capture and source digest did.
    from s6_samples import update_member
    from s3a_samples import fixture_config
    lane = "java/t03_declarations"
    trace = dict(rule="plain-update", version=1, disposition="binding-write",
                 macro_calls=[], baseline_id="c")
    def member(campaign):
        campaign = Path(campaign)
        config = fixture_config(lane, campaign, "Java")
        key = dict(lane=lane, language="Java", config=config, path="t03_declarations.java")
        receipt = dict(labellable=True, inspection=dict(
            configuration=config, mode="--geometry", source_sha256="b07",
            source_path=str(campaign / "captures/l2/sources" / lane / "t03_declarations.java")))
        return update_member(key, dict(start=469, end=470), trace, receipt, campaign)
    assert member("/private/tmp/xread-s5/attempt-08") == member("/private/tmp/xread-s6/attempt-01")
    with pytest.raises(ValueError):
        campaign = Path("/a")
        config = fixture_config(lane, campaign, "Java")
        update_member(dict(lane=lane, language="Java", config=config), {}, trace,
                      dict(inspection=dict(configuration=config, source_path="/elsewhere/x.java")), campaign)
