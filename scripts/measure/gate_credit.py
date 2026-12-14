"""Effective arm identity and evidence required for gate claim credit."""

from __future__ import annotations

from . import gate_review_args
from .gate_expect import matching, metric_path, scope_counts
from .oracle_inputs import RESULTS

# Metrics a step's coverage minimum already requires, per kind. Expecting only these is not a claim.
COVERAGE_FIELDS = {
    "diff-edges": {("base_edges",), ("head_edges",)},
    "diff-stats": {("base_leaves",), ("head_leaves",), *(("tables", table, f"{arm}_leaves")
                                                          for table in ("dfg", "call") for arm in ("base", "head"))},
    "review-diff": {("ok",), ("distinct_diffs",)},
}
# Metrics fixed by the registered input (the population, the selection, the draw) rather than measured.
INPUT_DETERMINED = {
    "review-diff": {("population",), ("selected",), ("sample_size",), ("seed",)},
}


# The oracle expectation paths whose bound is a quality claim (the ONE place oracle credit reads
# an expectation). A placeholder names the scope member a component selects. `decided` is the
# coverage minimum itself and is not a claim.
RELATION, PROPERTY, CONFIDENCE, KIND = "<relation>", "<property>", "<confidence>", "<kind>"
ORACLE_CREDIT_PATHS = (
    *(("tuples", RELATION, PROPERTY, verdict) for verdict in RESULTS),
    *(("denominators", "populations", CONFIDENCE, "kinds", KIND, field) for field in (*RESULTS, "graded")),
    *(("denominators", "populations", CONFIDENCE, "missing_kind", field) for field in (*RESULTS, "graded")),
    ("denominators", "correct"),
    ("denominators", "wrong"),
)
SCOPE_MEMBERS = {RELATION: "relation", PROPERTY: "property", CONFIDENCE: "confidence", KIND: "kind"}


def credit_scope(path):
    """The scope an expectation path claims: a dict, {} for a global count, None for no claim."""
    for template in ORACLE_CREDIT_PATHS:
        if len(template) == len(path) and all(
                part in SCOPE_MEMBERS or part == actual for part, actual in zip(template, path)):
            scope = {SCOPE_MEMBERS[part]: actual for part, actual in zip(template, path) if part in SCOPE_MEMBERS}
            if "missing_kind" in template:
                scope["kind"] = None
            return scope
    return None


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
            configs = [(decision.binaries[arm["binary"]]["sha256"], key)
                       for arm, key in zip(step["arms"], gate_review_args.credit_keys(step))]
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


def credit_claims(step):
    """(scopes, global) claimed by the expectations that can fail; a bound no observation can
    violate (a sole lower bound at or below zero) claims nothing on any path."""
    scopes, found_global = [], False
    for text, bound in step.get("expect", {}).items():
        scope = None if cannot_fail(bound) else credit_scope(metric_path(text))
        if scope == {}:
            found_global = True
        elif scope is not None and scope not in scopes:
            scopes.append(scope)
    return scopes, found_global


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
        scopes, global_claim = credit_claims(step)
        if any(scope_counts(rows, scope)["CORRECT"] > 0 for scope in [*bounded, *scopes]):
            return "product"
        if global_claim and metrics["denominators"]["correct"] > 0:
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
