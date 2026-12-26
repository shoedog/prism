# Slice 2 of #1087: `super()` through decorated classes and several bases

Branch `feat/1087-super-several-bases`, base `06da2961`.

## What was built

Pushed head `cf5d15e7`. Four commits in the order the slice asks for: red tests; decorators, `ABCMeta`
and subscripted bases; `merge` moved to `class_order.rs`; method order for the way and the subclasses,
versions (CPG cache 271, call edges 123) and guides. A fifth reads each class body on a way once, to meet
the instruction limit.

## Red tests

`cargo test --lib python_super` on the exact base with the new tests: **15 passed, 8 failed**.

- `python_super_call_table`, 29 rows: abc-abcmeta, abc-before-the-holder, abcmeta, binder-after-the-method,
  binder-before-the-caller, classmethod-through-two-bases, dataclass-post-init, deconstructible,
  deconstructible-in-the-repository, diamond-on-the-way, final-on-the-caller, generic-before-the-holder,
  generic-first, init-through-two-bases, mixin-first, outside-above-the-holder, outside-base-in-a-subclass,
  outside-base-with-an-unread-order, same-name-stays, several-bases-higher-up, sibling-replaces-by-decorator,
  sibling-with-total-ordering, subscripted-base, total-ordering-before-the-holder,
  total-ordering-keeps-a-body-method, total-ordering-on-the-holder, trait-and-mypyc-attr, two-bases,
  unread-above-the-holder.
- The other seven: two-bases values (positional/keyword, result), the mixin-first walk, three build
  tests, the pinned limit through a metaclass `__getitem__`.

State on the base, written down before editing: wrong certain targets in `outside-base-in-a-subclass`,
`outside-base-with-an-unread-order`, `sibling-replaces-by-decorator` and the unknown decorator on a
sibling; `same-name-stays` had a possible target (`r6_single_owner`);
`subclass-puts-a-class-in-between` had two possible targets; every other new row had none.

Added during the work: `bases-written-after-the-holder`. It was red on my own first version (certain
`H.go`, Python runs `Y.go`).

## Checks

On the final head `cf5d15e7`, in a cloud container running as root:

- `cargo test --workspace --no-fail-fast`, `RAYON_NUM_THREADS=4` and `=1`: **16,451 passed, 14 failed**
  each, 51 targets. The 14 are permission tests (3 in `prism`, 11 in `prism-mcp`); they pass when the
  built binaries run as uid 65534. This covers every command the slice lists under `cargo test`.
  An earlier run also failed `required_mode_demands_a_slicing_identity_line_from_the_binary` once with
  `Text file busy`; it passed on its own and in the final runs.
- `cargo fmt --all --check`: ok. `scripts/ci/check-agent-guides.sh`: ok.
- `cargo clippy --workspace --all-targets --keep-going -- -W clippy::all` (CI's form): exit 0, no
  warning on a changed line.
- `cargo build --release`, Tier-A matrix: 176 rows ok, 2 regressions
  (`go/return_typed_multi_return_guard`, `javascript/dfg_reaching_js_var_hoisting`), both recorded as
  failing on earlier bases; not rerun on this base.
- Coverage (`cargo llvm-cov -p prism --lib -- python_`): **96.8%** of changed lines, 637 of 658.
- `file_size.py`: largest changed module `super_subclasses.rs`, 769 weighted lines. `src/cpg_cache.rs`
  and `call_edge_cache.rs` changed only in version lines and comments.
- Every program of `super_call_cases.json` (149) was run in Python. The 4 where the profiler disagrees
  are old rows and are artefacts of it (property, lambda, stdlib frames).

### Beyond the list

**Random class hierarchies** (28,000 programs, 49,758 `super()` calls, checked against the MRO of every
subclass; run before the slot cache, which leaves the output byte-identical on the three packages below):

| | certain targets | wrong |
|---|---|---|
| base | 7,267 | 27 |
| this branch | 22,345 | 1 (`__bases__` limit below) |

54 targets that base had right are now withheld; every one has a `Thread`, `UserDict` or `Protocol`
base in the program (point 4 of the rule).

**Public packages from PyPI, `.py` files only** (release builds, base against head). These are releases,
not your pinned corpora, so the numbers are indicative only:

| package | certain `super()` sites, base → head | gained | predicted | lost or changed | other call sites changed |
|---|---|---|---|---|---|
| django 5.2.8 | 490 → 779 | 289 | 310 | 0 | 0 |
| mypy 1.18.2 | 102 → 489 | 387 | 407 | 0 | 0 |
| apache-superset 5.0.0 | 87 → 105 | 18 | 43 | 0 | 0 |
| apache-superset 6.1.0 | 120 → 150 | 30 | 43 | 0 | 0 |

**Please check superset against the floor (37).** In both releases the refused calls are mostly methods
under `@deprecated` and classes whose method is in an outside library; I found no cause in the new code,
and cannot tell from here whether your pinned commit accounts for the difference.

**Instructions** (callgrind, `nav --no-cache call-stats`, one thread): django 173.73G → 173.36G (−0.2%),
superset 5.0.0 112.70G → 112.48G (−0.2%). Before the fifth commit django was at **+1.7%**, over the limit.

## Not done, not checked

- No measurement on the seven pinned corpora, no walk or value-flow comparison for lost lines, no
  grading of the new certain targets on real code.
- Mutation gate not run. Its plan against the base selects 95 mutants, all `anchor-missing`, none in a
  changed file. No lane added.
- `cargo test --lib resolution`, `cpg`, `navigation` and the named `--test` targets were not run as
  separate commands; the workspace run includes them.
- Tier-A `--quick` and the multi-corpus run not run.
- `main` moved while I worked (two Go commits, CPG 267, call edges 120). A trial merge conflicts only in
  version lines (`AGENTS.md`, `README.md`, `cpg-and-dfg.md`, `cpg_cache.rs`, `dfg_codec_tests.rs`,
  `call_edge_cache.rs`). I did not merge or rebase.

## Decisions

- **Versions.** The base said CPG 263 and call edges 118, while the comments in `cpg_cache.rs` already
  list higher numbers. I set 271 and 123 as ordered.
- **`__new__`** keeps the strict path of slice 1. The subclass order check applies to it too.
- **`__bases__` on the way's order.** Point 8 withholds for a write on any class of the order of a
  subclass. I apply the same to the order the way itself uses. Without it, `class K(B)`, `B(M, N)` with a
  later `Y.__bases__ = (H,)` gave a wrong certain target.
- **Unread order, "outside class".** `builtins.object` does not count, beside `Generic` and `ABC`.
- **"No other outside class"** for the `Generic`/`ABC` exception is read over the whole order.
- **Dropping `Generic[..]`.** It is kept when any outside class other than `ABC` stands before `Generic`
  in the later base's order, not only `list`. More careful; it can cost yield.
- **`__class_getitem__`** counts when a body or a write spells it, or a decorator is unknown. The
  `dataclass` and `Protocol` rules do not apply there, else generic dataclasses would be refused.
- **No order** for a class with a parse error or a rebound name.
- A parenthesized base on the way stays refused, as in slice 1.

## Known limits

- Those the slice lists; two are pinned in
  `python_super_certain_targets_that_python_does_not_run`, the rest are one line in the guide.
- `__bases__` assigned on a class that only then comes below K. Found by random hierarchies; the base
  build gives the same wrong target on the single-base form of the program.
- A custom `mro()` on a subclass can now give a wrong certain target where slice 1 refused, because
  slice 1 had no target over several bases at all. Covered by the slice's metaclass limit.
- Scoped builds: for edit (f) (a file without a class writes `base.Base.run`) and edit (h) (the
  disagreeing subclass leaves the hierarchy) the diff-scoped build does not bring the unchanged caller in.
  The base does the same with a call that slice 1 resolves. Reported and pinned, not repaired.

## What surprised me

- A mypy wheel ships a compiled `.so` beside each `.py`, and prism then refuses those imports. Measure
  on a source tree, or mypy shows less than half its yield.
- The rule itself withholds some targets slice 1 had: a subclass that mixes in `Thread` or `UserDict`
  now gets none, even where Python runs the slice-1 method, because the outside class cannot be read.
  None occurred in the four PyPI releases above.
- `__bases__` writes matter for a class after the holder, which the way never visits.

DONE
