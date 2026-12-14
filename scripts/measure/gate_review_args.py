"""The closed argument grammar of a review step in a gate (FORMATS section 6).

A gate review step admits only four options, so the effective configuration of an arm is
complete by construction: the gate never has to decide whether some other product option
changes the measured output. Anything outside the grammar refuses at preflight.
"""

from __future__ import annotations

import re
import shlex

from . import review_diff

# Canonical lower-case spellings the CLI accepts for one algorithm, and the two presets.
ALGORITHMS = frozenset({
    "originaldiff", "parentfunction", "leftflow", "fullflow", "thin", "barrier", "chop", "taint",
    "relevant", "conditioned", "delta", "spiral", "circular", "quantum", "horizontal", "vertical",
    "angle", "3d", "absence", "resonance", "symmetry", "gradient", "provenance", "phantom",
    "membrane", "echo", "contract", "peer", "callback", "primitive",
})
PRESETS = frozenset({"review", "all"})
# The algorithms whose module builds `SliceFinding`s. Only a difference in this set changes the
# measured finding bags. The membership is not authoritative here: tests/test_gate_review.py
# `test_algorithm_classes_come_from_the_product_source` derives each algorithm's class from the product
# source (crates/prism-review/src/algorithms) and fails on any disagreement with this table.
FINDING = frozenset({"taint", "absence", "symmetry", "contract", "provenance", "primitive", "peer",
                     "callback", "membrane", "echo"})
# `run_algorithm` (api/run.rs) needs --chop-source/--chop-sink, --condition and --old-repo for these,
# and the grammar cannot supply them.
OPERANDS = ("chop", "conditioned", "delta")
# `SlicingAlgorithm::review_suite()` (src/slice.rs), the algorithms the `review` preset runs.
REVIEW_SUITE = frozenset({
    "leftflow", "fullflow", "thin", "relevant", "barrier", "taint", "absence", "symmetry", "membrane",
    "echo", "gradient", "provenance", "horizontal", "vertical", "angle", "circular", "spiral",
    "contract", "peer", "callback", "primitive",
})
TRAVERSAL = ALGORITHMS - FINDING - frozenset(OPERANDS)
VALUES = {"--resolution": ("scoped", "nominal"), "--min-confidence": ("exact", "nameonly")}
# The product's `--min-confidence` default (`DEFAULT_MIN_CONFIDENCE` in src/finding_confidence.rs, wired
# through `default_value_t` in crates/prism-review/src/cli.rs), what an omitted option means.
DEFAULT_FLOOR = "nameonly"
OPTIONS = frozenset({"--algorithm", "--taint-source", *VALUES})
SOURCE = re.compile(r"([^:]+):([0-9]+)")
# The product parses a taint-source line as usize (parse_file_line in api/run.rs) and silently drops
# a source it cannot parse, so a line above the unsigned 64-bit range is no configuration.
MAX_LINE = 2 ** 64 - 1


def outside(name):
    return ValueError(f"review option outside the gate grammar: {name}")


def tokens(args):
    """Yield (name, value) for each option, accepting `--opt value` and `--opt=value`."""
    index = 0
    while index < len(args):
        arg = args[index]
        index += 1
        name, equals, value = arg.partition("=")
        if not name.startswith("--") or name not in OPTIONS:
            raise outside(name)
        if not equals:
            if index >= len(args) or args[index].startswith("-"):
                raise ValueError(f"review option {name} requires a value")
            value = args[index]
            index += 1
        if not value or value.startswith("-"):
            raise ValueError(f"review option {name} requires a value")
        yield name, value


def algorithm(value):
    """The sorted tuple of algorithm names a value runs (the `review` preset is expanded)."""
    value = value.lower()
    parts = value.split(",")
    if not all(part in ALGORITHMS or part in PRESETS and len(parts) == 1 for part in parts):
        raise ValueError(f"review option value outside the gate grammar: --algorithm {value!r}")
    if len(set(parts)) != len(parts):
        raise ValueError("repeated algorithm in a list")
    for part in parts:
        if part == "all" or part in OPERANDS:
            raise ValueError(f"review algorithm needs operands the grammar cannot supply: {part}")
    return tuple(sorted(REVIEW_SUITE if parts == ["review"] else parts))


def effective(args):
    """Validate one review argv and return its normalised effective configuration.

    The result is (algorithms, resolution, min_confidence, taint_sources): the algorithms a sorted
    tuple (order and the `review` preset normalised), the sources a sorted tuple of (file, line).
    An option the product rejects when repeated refuses here. A taint source is part of the
    configuration only when the algorithm list can run taint.
    """
    single, sources = {}, set()
    for name, value in tokens(args):
        if name == "--taint-source":
            match = SOURCE.fullmatch(value)
            if match is None:
                raise ValueError(f"review option value outside the gate grammar: {name} {value!r}")
            if int(match[2]) > MAX_LINE:
                raise ValueError("taint source line outside the representable range")
            sources.add((match[1], int(match[2])))
            continue
        if name in single:
            raise ValueError(f"duplicate review option: {name}")
        if name == "--algorithm":
            single[name] = algorithm(value)
        elif value in VALUES[name]:
            single[name] = value
        else:
            raise ValueError(f"review option value outside the gate grammar: {name} {value!r}")
    chosen = single.get("--algorithm", ())
    if not chosen:
        raise ValueError("review step needs --algorithm (the gate requires an explicit algorithm list)")
    if "--min-confidence" in single and not FINDING.intersection(chosen):
        raise ValueError("confidence floor has no effect on traversal-only algorithms")
    return (chosen, single.get("--resolution"), single.get("--min-confidence"),
            tuple(sorted(sources)) if "taint" in chosen else ())


def credit_key(configuration):
    """What can change the measured findings: the finding-producing algorithms and, when any runs, the
    normalised confidence floor (an omitted floor is the product default), plus the taint sources when
    taint runs. The floor filters findings before the forced JSON is serialised, so it is a real
    same-binary differential. Resolution never reaches the forced JSON findings and traversal-only
    algorithms emit none, so neither distinguishes arms for credit."""
    chosen, _resolution, floor, sources = configuration
    producing = tuple(name for name in chosen if name in FINDING)
    return producing, (floor or DEFAULT_FLOOR) if producing else None, sources


def split(step):
    """The shared argument list and each arm's list, as the live command receives them."""
    shared = shlex.split(step.get("review_args", review_diff.DEFAULT_SHARED))
    return shared, [list(arm["args"]) for arm in step["arms"]]


def configurations(step):
    shared, arms = split(step)
    return [effective([*shared, *args]) for args in arms]


def credit_keys(step):
    return [credit_key(configuration) for configuration in configurations(step)]
