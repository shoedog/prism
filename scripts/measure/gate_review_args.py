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
VALUES = {"--resolution": ("scoped", "nominal"), "--min-confidence": ("exact", "nameonly")}
OPTIONS = frozenset({"--algorithm", "--taint-source", *VALUES})
SOURCE = re.compile(r"([^:]+):([0-9]+)")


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
    value = value.lower()
    parts = value.split(",")
    if not all(part in ALGORITHMS or part in PRESETS and len(parts) == 1 for part in parts):
        raise ValueError(f"review option value outside the gate grammar: --algorithm {value!r}")
    return value


def effective(args):
    """Validate one review argv and return its normalised effective configuration.

    The result is (algorithm, resolution, min_confidence, taint_sources) with the sources a
    sorted tuple of (file, line). An option the product rejects when repeated refuses here.
    A taint source is part of the configuration only when the algorithm list can run taint.
    """
    single, sources = {}, set()
    for name, value in tokens(args):
        if name == "--taint-source":
            match = SOURCE.fullmatch(value)
            if match is None:
                raise ValueError(f"review option value outside the gate grammar: {name} {value!r}")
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
    chosen = single.get("--algorithm")
    parts = chosen.split(",") if chosen else []
    taint = any(part in ("taint", "review", "all") for part in parts)
    return (chosen, single.get("--resolution"), single.get("--min-confidence"),
            tuple(sorted(sources)) if taint else ())


def split(step):
    """The shared argument list and each arm's list, as the live command receives them."""
    shared = shlex.split(step.get("review_args", review_diff.DEFAULT_SHARED))
    return shared, [list(arm["args"]) for arm in step["arms"]]


def configurations(step):
    shared, arms = split(step)
    return [effective([*shared, *args]) for args in arms]
