"""Effective arm identity and evidence required for gate claim credit."""

from __future__ import annotations

from . import gate_review_args
from .gate_expect import expectation_scopes, matching, metric_path, scope_counts

# Metrics a step's coverage minimum already requires, per kind. Expecting only these is not a claim.
COVERAGE_FIELDS = {
    "diff-edges": {("base_edges",), ("head_edges",)},
    "diff-stats": {("base_leaves",), ("head_leaves",), *(("tables", table, f"{arm}_leaves")
                                                          for table in ("dfg", "call") for arm in ("base", "head"))},
    "review-diff": {("ok",)},
}
# Metrics fixed by the registered input (the population, the selection, the draw) rather than measured.
INPUT_DETERMINED = {
    "review-diff": {("population",), ("selected",), ("sample_size",), ("seed",)},
}


def paired_runs(step):
    if "base" in step and "head" in step:
        return step["base"], step["head"]
    return ()


def require_difference(step, configurations):
    if configurations and configurations[0] == configurations[1] and not step.get("identity_control"):
        raise ValueError(f"{step['id']}: identical arms require identity_control:true")


def check_identities(decision):
    for step in decision.steps:
        if step["do"] == "review-diff":
            configs = [(decision.binaries[arm["binary"]]["sha256"], effective)
                       for arm, effective in zip(step["arms"], gate_review_args.configurations(step))]
        else:
            refs = paired_runs(step)
            if step["do"] == "oracle ts-edges" and "changes" in step:
                if decision.by_id[step["changes"]].get("identity_control"):
                    continue
                refs = paired_runs(decision.by_id[step["changes"]])
            arms = [decision.by_id[ref] for ref in refs]
            if arms:
                base, head = arms
                if any(base.get(key, False) != head.get(key, False) for key in ("no_bytes", "sites")):
                    raise ValueError(f"{step['id']}: run pairing has different analysis options")
                pins = [decision.entries[arm["corpus"]]["tree_sha256"] for arm in arms]
                if all(pins) and pins[0] != pins[1]:
                    raise ValueError(f"{step['id']}: run pairing has different pinned corpus digests")
            configs = [(decision.binaries[arm["binary"]]["sha256"],) for arm in arms]
        require_difference(step, configs)


def positive_wrong_expect(step, metrics):
    bound = step.get("expect", {}).get("denominators.wrong")
    return bound is not None and metrics["denominators"]["wrong"] > 0


def oracle_credit(step, metrics):
    if positive_wrong_expect(step, metrics):
        return "control"
    rows = metrics["denominators"]["scopes"]
    quality = step.get("quality", [])
    bounded = [item["scope"] for item in quality if item["max_wrong"][0] < item["max_wrong"][1]]
    # A vacuous bound (p == q) admits every verdict mix. It lets the step pass but never
    # shelters WRONG verdicts from the credit rule.
    unsheltered = sum(row["WRONG"] for row in rows if not any(matching(row, scope) for scope in bounded))
    if unsheltered == 0:
        if any(scope_counts(rows, scope)["CORRECT"] > 0 for scope in bounded):
            return "product"
        if any(scope_counts(rows, scope)["CORRECT"] > 0 for scope in expectation_scopes(step)):
            return "product"
        # `graded` and `decided` are the coverage minimum itself, so they are not claims.
        global_claims = {"denominators." + field for field in ("correct", "wrong")}
        if global_claims.intersection(step.get("expect", {})) and metrics["denominators"]["correct"] > 0:
            return "product"
    return "control" if step.get("absence") or quality else "execution"


def cannot_fail(bound):
    """A lower bound at or below zero on a count is satisfied by every observation."""
    return type(bound) is dict and set(bound) == {"min"} and bound["min"] <= 0


def claims(step):
    """Expectation paths that can fail on a product-output metric beyond the coverage minimum."""
    kind, found = step["do"], []
    for text, bound in step.get("expect", {}).items():
        path = metric_path(text)
        if path in COVERAGE_FIELDS.get(kind, ()) or path in INPUT_DETERMINED.get(kind, ()) or cannot_fail(bound):
            continue
        if kind == "diff-stats" and "allow" not in step and path[-1] == "forbidden":
            continue  # forbidden is defined against an allow-list only
        found.append(path)
    return found


def step_credit(step, metrics, waived, predecessors):
    if (waived or step.get("identity_control")
            or any(previous["claim_scope"] == "control" for previous in predecessors)):
        return "control"
    kind = step["do"]
    if kind.startswith("oracle "):
        return oracle_credit(step, metrics)
    if kind == "review-diff" and not metrics["eligible_ordinals"]:
        return "control"
    if kind == "diff-stats" and "allow" in step or kind in ("diff-edges", "diff-stats", "review-diff") and claims(step):
        return "product"
    return "execution"
