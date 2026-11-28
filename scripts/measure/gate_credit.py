"""Effective arm identity and evidence required for gate claim credit."""

from __future__ import annotations

from .gate_expect import expectation_scopes, matching, metric_path, scope_counts

# Options the gate consumes itself: the live review command forces `--no-cache` and `--format json`.
NEUTRAL_REVIEW_ARGS = {"--review-min-severity": True, "--cache-dir": True, "--no-cache": False}
# The positive set of review options that can change measured output. Every one takes a value.
# Arms with the same executable are distinguished only by differences among these.
CREDIT_REVIEW_OPTIONS = frozenset({
    "--resolution", "--algorithm", "--min-confidence", "--taint-source", "--condition", "--barrier-depth",
    "--barrier-symbols", "--chop-source", "--chop-sink", "--spiral-max-ring", "--quantum-var",
    "--peer-pattern", "--layers", "--concern", "--temporal-days", "--old-repo", "--compile-commands",
})
# Metrics a step's coverage minimum already requires, per kind. Expecting only these is not a claim.
COVERAGE_FIELDS = {
    "diff-edges": {("base_edges",), ("head_edges",)},
    "diff-stats": {("base_leaves",), ("head_leaves",), *(("tables", table, f"{arm}_leaves")
                                                          for table in ("dfg", "call") for arm in ("base", "head"))},
    "review-diff": {("ok",)},
}


def without_review_options(args, options):
    result = []
    skip_value = False
    for arg in args:
        if skip_value:
            if arg.startswith("-"):
                raise ValueError("output-neutral review option requires a value")
            skip_value = False
            continue
        option, equals, _ = arg.partition("=")
        if option in options:
            if not options[option] and equals:
                raise ValueError(f"{option} takes no value")
            skip_value = options[option] and not equals
        else:
            result.append(arg)
    if skip_value:
        raise ValueError("output-neutral review option requires a value")
    return result


def credit_options(args):
    """Normalise `--opt=value` to `--opt value` and return the sorted credit-bearing (name, value) pairs."""
    tokens = []
    for arg in args:
        option, equals, value = arg.partition("=")
        if equals and option.startswith("--"):
            tokens.extend((option, value))
        else:
            tokens.append(arg)
    found, index = [], 0
    while index < len(tokens):
        if tokens[index] in CREDIT_REVIEW_OPTIONS:
            if index + 1 >= len(tokens):
                raise ValueError(f"review option {tokens[index]} requires a value")
            found.append((tokens[index], tokens[index + 1]))
            index += 2
        else:
            index += 1
    return tuple(sorted(found))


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
            configs = [(decision.binaries[arm["binary"]]["sha256"], credit_options(arm["args"]))
                       for arm in step["arms"]]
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


def claims(step):
    """Expectation paths that assert more than the step's own coverage minimum."""
    kind, found = step["do"], []
    for text in step.get("expect", {}):
        path = metric_path(text)
        if path in COVERAGE_FIELDS.get(kind, ()):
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
