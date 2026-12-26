"""C oracle verdicts on saved parse records: no libclang needed."""

from __future__ import annotations

import unittest

from .c_calls_fixtures import Case, only, outcome, target, verdicts

RIGHT = ("RIGHT", None)
WRONG = ("WRONG", None)


def unjudged(reason):
    return ("UNJUDGED", reason)


class VerdictTests(unittest.TestCase):
    def test_same_name_other_file_is_wrong(self):
        case = Case("same_name")
        records = case.records()
        other = case.site("a.c", "f()", target("b.c", "f", 1))
        self.assertEqual(outcome(other, records), WRONG)
        self.assertEqual(only([other], records)["cause"], "other")
        own = case.site("a.c", "f()", target("a.c", "f", 1))
        self.assertEqual(outcome(own, records), RIGHT)

    def test_target_not_read_before_wrong(self):
        case = Case("target_not_read")
        records = case.records()
        site = case.site("use.c", "f()", target("os.c", "f", 3))
        self.assertEqual(outcome(site, records), unjudged("target_not_read"))
        read = case.site("use.c", "f()", target("os.c", "linux_only", 1))
        self.assertEqual(outcome(read, records), WRONG)
        declared = case.site("declared.c", "f(3)", target("os.c", "f", 3))
        self.assertEqual(outcome(declared, records), unjudged("callee_without_definition"))

    def test_include_order_changes_the_answer(self):
        case = Case("include_order")
        first = case.site("use.c", "f()", target("d1/s.h", "f", 1))
        self.assertEqual(outcome(first, case.records()), RIGHT)
        swapped = case.records("units_swapped")
        self.assertEqual(outcome(first, swapped), WRONG)
        # Without the run that reads d1, the swapped order leaves the target unread.
        self.assertEqual(outcome(first, swapped[:1]), unjudged("target_not_read"))

    def test_macro_forward_place(self):
        case = Case("macro_forward")
        records = case.records()
        answers = {
            "f": outcome(case.site("use.c", "f(3)", target("lib.c", "f", 3)), records),
            "g": outcome(case.site("use.c", "f(3)", target("lib.c", "g", 4)), records),
            "other g": outcome(case.site("use.c", "f(3)", target("other.c", "g", 1)), records),
        }
        self.assertEqual(answers, {"f": WRONG, "g": RIGHT, "other g": WRONG})
        row = only([case.site("use.c", "f(3)", target("lib.c", "f", 3))], records)
        self.assertEqual((row["cause"], row["state"]), ("macro", "clean"))

    def test_call_inside_macro_argument(self):
        case = Case("macro_argument")
        records = case.records()
        self.assertEqual(outcome(case.site("use.c", "f(1)", target("use.c", "f", 2)), records), RIGHT)
        self.assertEqual(outcome(case.site("use.c", "f(1)", target("use.c", "g", 3)), records), WRONG)

    def test_an_empty_call_range_joins_by_its_start(self):
        case = Case("macro_argument")
        records = case.records()
        site = case.site("use.c", "f(1)", target("use.c", "f", 2))
        for call in records[0]["calls"]:
            call["end"] = call["start"]
        self.assertEqual(outcome(site, records), RIGHT)
        for call in records[0]["calls"]:
            call["start"] = call["end"] = call["start"] + 1
        self.assertEqual(outcome(site, records), unjudged("no_call_read"))

    def test_error_file_without_call_is_unjudged(self):
        case = Case("error_file")
        site = case.site("use.c", "WRAP(f(1))", target("use.c", "f", 3))
        row = only([site], case.records())
        self.assertEqual((row["verdict"], row["reason"], row["state"]),
                         ("UNJUDGED", "no_call_read", "dirty"))
        cast = only([site], case.records("units_with_header"))
        self.assertEqual((cast["verdict"], cast["cause"]), ("WRONG", "macro"))
        whole = only([case.site("use.c", "f(1)", target("use.c", "f", 3))],
                     case.records("units_with_header"))
        self.assertEqual((whole["verdict"], whole["state"]), ("RIGHT", "clean"))

    def test_clean_run_wins(self):
        case = Case("clean_run")
        site = case.site("h.h", "f()", target("defs.c", "f", 1))
        records = case.records()
        row = only([site], records)
        self.assertEqual((row["verdict"], row["reason"], row["state"]), ("RIGHT", None, "clean"))
        both = only([site], case.records("units_both_clean"))
        self.assertEqual((both["verdict"], both["reason"]), unjudged("runs_differ"))
        dirty = only([site], [records[0], records[2]])
        self.assertEqual((dirty["verdict"], dirty["state"]), ("WRONG", "dirty"))

    def test_a_macro_without_a_call_is_wrong(self):
        case = Case("macro_without_call")
        records = case.records()
        site = case.site("use.c", "size(v)", target("size.c", "size", 2))
        row = only([site], records)
        self.assertEqual((row["verdict"], row["cause"]), ("WRONG", "macro"))

    def test_without_a_call_or_a_macro_nothing_is_judged(self):
        case = Case("macro_without_call")
        records = case.records()
        declaration = case.site("use.c", "(size)(struct v *v)", target("size.c", "size", 2),
                                callee="size")
        self.assertEqual(outcome(declaration, records), unjudged("no_call_read"))

    def test_a_call_through_a_pointer_is_unjudged(self):
        case = Case("macro_without_call")
        records = case.records()
        site = case.site("use.c", "fp(3)", target("use.c", "f", 8))
        self.assertEqual(outcome(site, records), unjudged("callee_without_definition"))

    def test_the_callees_of_a_macro_body(self):
        case = Case("macro_without_call")
        records = case.records()
        both = case.site("use.c", "both(1)", target("use.c", "g", 7))
        self.assertEqual(outcome(both, records), RIGHT)
        missing = case.site("use.c", "both(1)", target("use.c", "f", 8))
        self.assertEqual(outcome(missing, records), unjudged("callee_without_definition"))
        builtin = case.site("use.c", "checked(2)", target("use.c", "f", 8))
        self.assertEqual(outcome(builtin, records), WRONG)

    def test_a_site_no_run_read_is_not_seen(self):
        case = Case("macro_without_call")
        records = case.records()
        unlisted = case.site("unlisted.c", "f(1)", target("unlisted.c", "f", 1))
        skipped = case.site("use.c", "f(1)", target("use.c", "f", 8))
        for site in (unlisted, skipped):
            row = only([site], records)
            self.assertEqual((row["verdict"], row["reason"], row["state"]), ("NOT_SEEN", None, None))

    def test_identity_and_place_never_a_name(self):
        case = Case("identity")
        records = case.records()
        a, b = target("a/s.c", "release", 2), target("b/s.c", "release", 2)
        third = target("third.c", "release", 1)
        declared_a = verdicts([case.site("use_a.c", "release(p)", a, b, third)], records)
        self.assertEqual({key[3]: value for key, value in declared_a.items()},
                         {"a/s.c": RIGHT, "b/s.c": WRONG, "third.c": WRONG})
        loose = verdicts([case.site("loose.c", "release(p)", a, b, third)], records)
        self.assertEqual({key[3]: value for key, value in loose.items()},
                         {"a/s.c": unjudged("several_definitions"),
                          "b/s.c": unjudged("several_definitions"), "third.c": WRONG})

    def test_a_renamed_definition_is_right(self):
        case = Case("identity")
        site = case.site("renamed.c", "size(1)", target("renamed.c", "size", 2))
        self.assertEqual(outcome(site, case.records()), RIGHT)

    def test_argument_origins(self):
        case = Case("arguments")
        calls = {call["start"]: call["args"] for call in case.records()[0]["calls"]}
        source = (case.repo / "use.c").read_bytes()

        def args(text):
            return calls[source.index(text)]

        self.assertEqual(args(b"r(err)"), [None, 0])
        self.assertEqual(args(b"s(err, other)"), [1, 0])
        self.assertEqual(args(b"c(err)"), [0, None])
        self.assertEqual(args(b"t(err, other)"), [0, 1])
        self.assertEqual(args(b"s(t(1, 2), r(other))"), [1, 0])
        self.assertEqual(args(b"t(1, 2)"), [0, 1])
        self.assertEqual(args(b"r(other)"), [None, 0])

    def test_initializer_lists_put_each_value_in_the_field_c_puts_it_in(self):
        """The expected fields are what the program holds when clang builds and runs it."""
        stored = sorted((store["line"], store["record"]["name"], store["field"],
                         store["value"]["name"]) for store in
                        Case("initializers").records()[0]["stores"])
        source = (Case("initializers").repo / "init.c").read_text(encoding="utf-8").splitlines()
        by_variable = {}
        for line, record, field, value in stored:
            variable = source[line - 1].split(" = ")[0].split()[-1]
            by_variable.setdefault(variable, []).append(f"{value}>{record}.{field}")
        self.assertEqual({key: sorted(values) for key, values in by_variable.items()}, {
            "unions": ["a>either.left", "b>wrap.after"],
            "excess": ["c>one.only"],  # d is an excess element
            "popped": ["e>in2.y", "f>outer.z"],
            "literal": ["g>in2.x", "h>outer.z"],
            "pointed": ["a>one.only", "b>holder.beside"],
            "empty": ["c>outer.z"],
            "braced": ["d>in2.x", "e>in2.y", "f>outer.z"],
            "copied": ["g>outer.z"],  # the struct value before it is no store
            "ranged": ["a>table.slot", "b>table.tail", "h>table.slot"],
            "spread": ["c>in2.y", "d>in2.x"],
            "gapped": ["e>gap.cb"],  # an unnamed bit-field takes no value
            "past": ["f>table.tail"],  # clang reads no more after the excess element (gcc does)
        })

    def test_stores(self):
        stored = {}
        for store in Case("stores").records()[0]["stores"]:
            value = store["value"]
            stored.setdefault((store["record"]["name"], store["field"]), []).append(
                value["name"] if value else "?")
        self.assertEqual({key: sorted(values) for key, values in stored.items()}, {
            ("ops", "cb"): ["?", "f", "g"],
            ("ops", "quit"): ["g", "h"],
            ("ops", "off"): ["g"],
            ("pair", "table"): ["f", "g", "g", "h"],
            ("one", "go"): ["f"],
            ("one", "mixed"): ["?", "f"],
            ("one", "pick"): ["g", "h"],
            ("", "inner"): ["h"],
        })

    def test_store_status_of_a_field_call(self):
        case = Case("stores")
        records = case.records()

        def status(snippet, name, line, nth=0):
            site = case.site("use.c", snippet, target("use.c", name, line), nth=nth,
                             callee=name, origin="IndirectResolution")
            row = only([site], records)
            self.assertEqual(row["origin"], "indirect")
            self.assertEqual((row["verdict"], row["reason"]), unjudged("callee_without_definition"))
            return row["store"]["record"], row["store"]["field"], row["store"]["status"]

        self.assertEqual(status("(*p->quit)()", "g", 5), ("ops", "quit", "among_others"))
        self.assertEqual(status("(*p->quit)()", "f", 4), ("ops", "quit", "not_seen"))
        self.assertEqual(status("p->cb()", "f", 4), ("ops", "cb", "among_others"))
        self.assertEqual(status("p->off()", "later", 7), ("ops", "off", "not_seen"))
        self.assertEqual(status("q->table[0]()", "f", 4), ("pair", "table", "among_others"))
        self.assertEqual(status("r->go()", "f", 4), ("one", "go", "only"))
        self.assertEqual(status("r->mixed()", "f", 4),
                         ("one", "mixed", "only_function_other_values"))

    def test_an_indirect_record_where_the_compiler_reads_no_field_call(self):
        case = Case("macro_forward")
        site = case.site("use.c", "f(3)", target("lib.c", "f", 3), origin="IndirectResolution")
        row = only([site], case.records())
        self.assertEqual(row["store"], dict(record=None, field=None, status="no_field_call"))

    def test_transitions_list(self):
        from ..c_calls_verdict import judge_sites, load_sites, transitions

        case = Case("macro_forward")
        records = case.records()
        kept = case.site("other.c", "g(0)", target("other.c", "g", 1))
        base = [case.site("use.c", "f(3)", target("lib.c", "f", 3)), kept]
        head = [case.site("use.c", "f(3)", target("lib.c", "g", 4)), kept]
        rows = transitions(judge_sites(load_sites(base), records),
                           judge_sites(load_sites(head), records))
        self.assertEqual(len(rows), 1, rows)
        row = rows[0]
        self.assertEqual((row["file"], row["line"], row["callee"]), ("use.c", 2, "f"))
        self.assertEqual((row["old"]["target"]["name"], row["old"]["confidence"],
                          row["old"]["verdict"]), ("f", "exact", "WRONG"))
        self.assertEqual((row["new"]["target"]["name"], row["new"]["confidence"],
                          row["new"]["verdict"]), ("g", "exact", "RIGHT"))
        demoted = [case.site("use.c", "f(3)", target("lib.c", "f", 3, confidence="name_only"),
                             target("lib.c", "g", 4, confidence="name_only")), kept]
        rows = transitions(judge_sites(load_sites(base), records),
                           judge_sites(load_sites(demoted), records))
        self.assertEqual({row["new"]["target"]["name"]: (row["old"] and row["old"]["confidence"],
                                                         row["new"]["confidence"]) for row in rows},
                         {"f": ("exact", "name_only"), "g": (None, "name_only")})

    def test_totals_print_clean_and_dirty_apart(self):
        from ..c_calls_verdict import judge_sites, load_sites, totals

        case = Case("clean_run")
        site = case.site("h.h", "f()", target("defs.c", "f", 1),
                         target("defs.c", "g", 2, confidence="name_only"))
        records = case.records()
        clean = totals(judge_sites(load_sites([site]), records))
        dirty = totals(judge_sites(load_sites([site]), [records[0], records[2]]))
        self.assertEqual(clean["direct"], {"exact": {"clean": {"RIGHT": 1}},
                                           "name_only": {"clean": {"WRONG:other": 1}}})
        self.assertEqual(dirty["direct"], {"exact": {"dirty": {"WRONG:macro": 1}},
                                           "name_only": {"dirty": {"RIGHT": 1}}})

    def test_sites_of_other_languages_and_records_are_left_out(self):
        from ..c_calls_verdict import load_sites

        case = Case("same_name")
        site = case.site("a.c", "f()", target("a.c", "f", 1))
        python = dict(site, source_span=dict(site["source_span"], file="tool.py"))
        candidate = {"record_kind": "go_level3_b1_candidate"}
        loaded = load_sites([site, python, candidate, {"count": 1}])
        self.assertEqual([(s["file"], s["origin"]) for s in loaded], [("a.c", "direct")])


if __name__ == "__main__":
    unittest.main()
