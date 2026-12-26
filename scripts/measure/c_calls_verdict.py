"""Verdicts of the C oracle: pure functions on prism's call sites and libclang's parse records.

A function is the same by identity and place, never by its name alone. Each compile run judges
each (site, target) by the first line that applies; runs without errors decide alone if there is
one, and deciding runs that differ leave the site unjudged."""

from __future__ import annotations

from collections import Counter
from pathlib import PurePosixPath

RIGHT, WRONG, UNJUDGED, NOT_SEEN = "RIGHT", "WRONG", "UNJUDGED", "NOT_SEEN"
INDIRECT = "IndirectResolution"
C_SUFFIXES = (".c", ".h")


def load_sites(records):
    """The C call sites of a `--dump-sites` output. A synthetic record that resolves a field call
    ("indirect") stands apart from the source record of the same place."""
    sites, written = {}, {}
    for record in records:
        if record.get("record_kind") != "call_site":
            continue
        span = record["source_span"]
        if PurePosixPath(span["file"]).suffix not in C_SUFFIXES:
            continue
        place = span["file"], span["start_byte"], span["end_byte"]
        origin = "indirect" if record["origin"] == INDIRECT else "direct"
        if origin == "direct":
            written[place] = record["source_callee_text"]
        site = sites.setdefault((*place, origin), dict(
            file=span["file"], line=span["line"], start=span["start_byte"], end=span["end_byte"],
            origin=origin, callee=record["source_callee_text"], targets={}))
        for resolved in record["resolved_targets"]:
            target = resolved["function_id"]
            key = target["file"], target["name"], target["start_line"], target["end_line"]
            found = site["targets"].get(key)
            if found is None or resolved["confidence"] == "exact":
                site["targets"][key] = dict(target=target, confidence=resolved["confidence"],
                                            kind=resolved["kind"])
    for (file, start, end, origin), site in sites.items():
        # An indirect record names its target; the written callee is the source record's.
        site["callee"] = written.get((file, start, end), site["callee"])
    return [dict(site, targets=[site["targets"][key] for key in sorted(site["targets"])])
            for _, site in sorted(sites.items())]


def is_definition_of(definition, target):
    return (definition["file"] == target["file"]
            and target["name"] in (definition["name"], definition["source_name"])
            and target["start_line"] <= definition["line"] <= target["end_line"])


class Definitions:
    """What all runs read together: the definitions of external functions, and each target."""

    def __init__(self):
        self.external, self.named = {}, {}
        self.uncertain = set()

    def add(self, record):
        declared = {name: {tuple(place) for place in places}
                    for name, places in record["declarations"].items()}
        for definition in record["definitions"]:
            key = definition["file"], definition["line"], definition["name"]
            for name in {definition["name"], definition["source_name"]}:
                self.named.setdefault((definition["file"], name), {})[key] = definition
            if definition["linkage"] == "external":
                if definition.get("uncertain_linkage"):
                    self.uncertain.add(definition["name"])
                entry = self.external.setdefault(definition["name"], {}).setdefault(
                    key, (definition, set()))
                entry[1].update(declared.get(definition["name"], ()))

    def compiled_names(self, target):
        return {definition["name"] for definition in
                self.named.get((target["file"], target["name"]), {}).values()
                if is_definition_of(definition, target)}

    def of(self, function, declared):
        """Look up definitions, preferring the run's own or a shared declaration."""
        if function["definition"] is not None:
            return [function["definition"]]
        if function["linkage"] != "external":
            return []
        entries = list(self.external.get(function["name"], {}).values())
        if len(entries) > 1:
            here = {tuple(place) for place in declared.get(function["name"], ())}
            entries = [entry for entry in entries if entry[1] & here] or entries
        return [definition for definition, _ in entries]

    def uncertain_linkage(self, function, run):
        return function["linkage"] == "external" and (
            function.get("uncertain_linkage")
            or (function["definition"] or {}).get("uncertain_linkage")
            or function["name"] in run.uncertain_declarations
            or function["name"] in self.uncertain)


class Run:
    """One record, indexed by place."""

    def __init__(self, record):
        self.errors = record["errors"]
        self.read = record["read"]
        self.skipped = record["skipped"]
        self.declarations = record["declarations"]
        self.uncertain_declarations = set(record.get("uncertain_declarations", ()))
        self.repeated = set(record.get("repeated", ()))
        self.calls, self.macros = {}, {}
        for call in record["calls"]:
            self.calls.setdefault((call["file"], call["start"]), []).append(call)
        for macro in record["macros"]:
            self.macros.setdefault((macro["file"], macro["offset"]), set()).add(macro["name"])

    def starting_at(self, site):
        return self.calls.get((site["file"], site["start"]), ())

    def at(self, site):
        """The calls at a site: its byte range, or an empty range at its start."""
        return [call for call in self.starting_at(site)
                if call["end"] in (site["end"], call["start"])]

    def macro_at(self, site):
        return site["callee"] in self.macros.get((site["file"], site["start"]), ())

    def saw(self, site):
        if site["file"] not in self.read:
            return False
        if self.at(site) or self.macro_at(site):
            return True
        return not any(start <= site["start"] < end
                       for start, end in self.skipped.get(site["file"], ()))


def callees_differ(calls):
    identities = set()
    for call in calls:
        callee = call["callee"]
        if callee["kind"] == "function":
            definition = callee["definition"]
            identities.add((definition["file"], definition["line"]) if definition
                           else (callee["name"], callee["linkage"]))
    return len(identities) > 1


def judge_run(site, target, run, definitions):
    """(verdict, reason) of one run that saw the site."""
    calls = run.at(site)
    macro = run.macro_at(site)
    if site["file"] in run.repeated and callees_differ(calls):
        return UNJUDGED, "inclusions_differ"
    pointer = several = uncertain = False
    undefined = set()
    for call in calls:
        callee = call["callee"]
        if callee["kind"] != "function":
            pointer = True
            continue
        if definitions.uncertain_linkage(callee, run):
            uncertain = True
            continue
        found = definitions.of(callee, run.declarations)
        matches = any(is_definition_of(definition, target) for definition in found)
        if matches and len(found) == 1:
            return RIGHT, None
        several |= matches
        if not found:
            undefined.add(callee["name"])
    if uncertain:
        return UNJUDGED, "uncertain_external_linkage"
    for call in run.starting_at(site):
        if call["end"] <= site["end"]:
            continue
        callee = call["callee"]
        if calls and callee.get("field"):
            continue  # `Py_TYPE(x)->tp_free(x)` is no call of what `Py_TYPE(x)` names
        if callee["kind"] != "function":
            return UNJUDGED, "longer_call_unresolved"
        if definitions.uncertain_linkage(callee, run):
            return UNJUDGED, "uncertain_external_linkage"
        found = definitions.of(callee, run.declarations)
        if not found:
            return UNJUDGED, "longer_call_unresolved"
        if any(is_definition_of(definition, target) for definition in found):
            return UNJUDGED, "longer_call_reaches_target"
    if not calls and (run.errors or not macro):
        return UNJUDGED, "no_call_read"
    compiled = definitions.compiled_names(target)
    for name in undefined:
        could_be_target = any(name in (symbol, f"__builtin_{symbol}",
                                      f"__builtin___{symbol}_chk", f"__{symbol}_chk")
                              for symbol in compiled | {target["name"]})
        incidental = (macro and compiled) or (len(calls) > 1 and name.startswith("__builtin_"))
        if could_be_target or not incidental:
            return UNJUDGED, "callee_without_definition"
    if pointer:
        return UNJUDGED, "callee_without_definition"
    if several:
        return UNJUDGED, "several_definitions"
    if not compiled:
        return UNJUDGED, "target_not_read"
    return WRONG, None


def combine(results):
    """One verdict from the runs that saw the site: [(verdict, reason, errors, macro_at)]."""
    if not results:
        return dict(verdict=NOT_SEEN, reason=None, cause=None, state=None)
    clean = [result for result in results if not result[2]]
    deciding = clean or [result for result in results
                         if result[:2] != (UNJUDGED, "no_call_read")] or results
    answers = {result[:2] for result in deciding}
    verdict, reason = answers.pop() if len(answers) == 1 else (UNJUDGED, "runs_differ")
    cause = None
    if verdict == WRONG:
        cause = "macro" if any(result[3] for result in deciding) else "other"
    return dict(verdict=verdict, reason=reason, cause=cause, state="clean" if clean else "dirty")


class Stores:
    """The functions that all runs saw stored in each function pointer field."""

    def __init__(self):
        self.fields = {}

    def add(self, record):
        declarations = record["declarations"]
        for store in record["stores"]:
            self.fields.setdefault(self.key(store["record"], store["field"]), []).append(
                (store["value"], declarations))

    @staticmethod
    def key(record, field):
        return record["file"], record["line"], record["name"], field

    def status(self, key, target, definitions):
        stored = others = unknown = False
        for value, declarations in self.fields.get(key, ()):
            if value is None:
                unknown = True
                continue
            found = definitions.of(value, declarations)
            if len(found) == 1 and is_definition_of(found[0], target):
                stored = True
            else:
                others = True
        if not stored:
            return "not_seen"
        if others:
            return "among_others"
        return "only_function_other_values" if unknown else "only"


class Judge:
    """Feed every record to `define`, then every record to `read`, then take the rows."""

    def __init__(self, sites):
        self.sites = sites
        self.by_file = {}
        for number, site in enumerate(sites):
            self.by_file.setdefault(site["file"], []).append(number)
        self.definitions, self.stores = Definitions(), Stores()
        self.results, self.fields = {}, {}

    def define(self, record):
        self.definitions.add(record)
        self.stores.add(record)

    def read(self, record):
        run = Run(record)
        for file in run.read:
            for number in self.by_file.get(file, ()):
                self.site(number, run)

    def site(self, number, run):
        site = self.sites[number]
        if not run.saw(site):
            return
        if site["origin"] == "indirect":
            for call in run.at(site):
                callee = call["callee"]
                if callee.get("field"):
                    self.fields.setdefault(number, set()).add(
                        Stores.key(callee["record"], callee["field"]))
        for index, entry in enumerate(site["targets"]):
            verdict, reason = judge_run(site, entry["target"], run, self.definitions)
            self.results.setdefault((number, index), []).append(
                (verdict, reason, run.errors, run.macro_at(site)))

    def rows(self):
        """One row per site and target."""
        rows = []
        for number, site in enumerate(self.sites):
            for index, entry in enumerate(site["targets"]):
                row = dict(file=site["file"], line=site["line"], start=site["start"],
                           end=site["end"], callee=site["callee"], origin=site["origin"],
                           target=entry["target"], confidence=entry["confidence"],
                           kind=entry["kind"], **combine(self.results.get((number, index), [])))
                if site["origin"] == "indirect":
                    row["store"] = self.store(number, entry["target"])
                rows.append(row)
        return rows

    def store(self, number, target):
        fields = self.fields.get(number)
        if not fields:
            return dict(record=None, field=None, status="no_field_call")
        if len(fields) > 1:
            return dict(record=None, field=None, status="fields_differ")
        key, = fields
        return dict(record=key[2], field=key[3],
                    status=self.stores.status(key, target, self.definitions))


def judge_sites(sites, records):
    judge = Judge(sites)
    for record in records:
        judge.define(record)
    for record in records:
        judge.read(record)
    return judge.rows()


def label(row):
    if row["verdict"] == WRONG:
        return f"{WRONG}:{row['cause']}"
    if row["verdict"] == UNJUDGED:
        return f"{UNJUDGED}:{row['reason']}"
    return row["verdict"]


def totals(rows):
    """{origin: {confidence: {clean | dirty | not_seen: {label: count}}}}, field stores apart."""
    counts = Counter((row["origin"], row["confidence"], row["state"] or "not_seen", label(row))
                     for row in rows)
    result = {}
    for (origin, confidence, state, name), count in sorted(counts.items()):
        result.setdefault(origin, {}).setdefault(confidence, {}).setdefault(state, {})[name] = count
    stores = Counter((row["confidence"], row["store"]["status"]) for row in rows if "store" in row)
    for (confidence, status), count in sorted(stores.items()):
        result.setdefault("field_stores", {}).setdefault(confidence, {})[status] = count
    return result


def side(row):
    if row is None:
        return None
    return {key: row[key] for key in ("target", "confidence", "verdict", "reason", "cause",
                                      "state")}


def transitions(base, head):
    """Sites whose targets or grades differ between two runs: the old and the new answer."""
    arms = []
    for rows in (base, head):
        arm = {}
        for row in rows:
            site = row["file"], row["start"], row["end"], row["origin"]
            target = row["target"]
            key = target["file"], target["name"], target["start_line"], target["end_line"]
            arm.setdefault(site, {})[key] = row
        arms.append(arm)
    old, new = arms
    result = []
    for site in sorted(old.keys() | new.keys()):
        before, after = old.get(site, {}), new.get(site, {})
        pairs = [(before[key], after[key]) for key in sorted(before.keys() & after.keys())
                 if before[key]["confidence"] != after[key]["confidence"]]
        removed = [before[key] for key in sorted(before.keys() - after.keys())]
        added = [after[key] for key in sorted(after.keys() - before.keys())]
        if len(removed) == 1 and len(added) == 1:
            pairs.append((removed[0], added[0]))
        else:
            pairs += [(row, None) for row in removed] + [(None, row) for row in added]
        for was, becomes in pairs:
            row = was or becomes
            result.append(dict({key: row[key] for key in ("file", "line", "start", "end",
                                                          "callee", "origin")},
                               old=side(was), new=side(becomes)))
    return result


def transition_totals(rows):
    def answer(entry):
        return "none" if entry is None else f"{entry['confidence']} {label(entry)}"

    counts = Counter(f"{answer(row['old'])} -> {answer(row['new'])}" for row in rows)
    return dict(sorted(counts.items()))
