# Slice 2: `super()` through decorated classes and several bases

Refs #1087, #1185. "PR 2" of "Plan, version 2: Python calls through `super()`, `self` and `cls`". `super(C, x)` is not in it any more (53 calls in seven repositories, 32 with one answer).

**Base:** main with slice 1 (#1275, CPG cache 263, call edges 118); the commit is named at the end. **Versions:** CPG cache 271, navigation call edges 123.

**Slice 1 as merged has more than the plan says.** Parentheses around a base and around a base in the reader of subclasses are looked through. `__bases__` written on a class above a loaded subclass already withholds (`bases_written`). `super().__class__` never has a target. `super().__new__` is certain only if the holder and every class above it have a plain header and one base, up to `object` or a plain builtin (`plain_new_ancestry`): **that rule for `__new__` stays exactly as it is in this PR.** So `plain_header` and `only_base` stay for it, where the text below says that they go. Read `super_call_cases.json` (99 programs) first; no existing row changes except the two named below.

**In this PR.** Slice 1 gives `super().m(..)` a certain target only over plain classes with one base each. After this PR the way may also hold (1) decorators of a short list, (2) `metaclass=ABCMeta`, (3) subscripted bases (`Base[int]`), (4) several bases, in Python's method order (C3). The same order replaces the coarse question "may a subclass disagree?" wherever it can be read. Which calls count, the kind `python_super_call`, `skip` and the removal of the own class stay as they are.

```python
@total_ordering
class Field(Lookups): 
    def clean(self, v): ...
class DateField(CheckMixin, Field):          # CheckMixin has no clean
    def clean(self, v): super().clean(v)     # today: no target. Right: Field.clean
```

## The rule
K is the class around the call, `m` the name, the *holder* the class whose `def m` is found.

1. **The way.** From K go up class by class while a class has exactly one base, as today. At the first class with several bases (K included) read its method order; the rest of the way is that order. Do not read an order earlier: for `class ChartDAO(BaseDAO[Chart])` nothing above `BaseDAO` matters once it has the method.
2. **Every class before the holder** must be proved not to bind `m` (`read_slot` gives `Absent`), and each of its bases must be proved by the route of slice 1 (`base_class`) or come from outside. The holder has one unconditional `def`, as today. No type parameters, no visible write (`method_slot`, `mutated`, `__bases__`), all as today, for every class of the way.
3. **Method order.** C3 over all bases. A base counts as read when the reader of `super_subclasses.rs` (`Bases`) finds exactly one class, or exactly one name from outside, and nothing unread. One class *or* something from outside (`try: from x import B` / `except ImportError: B = object`) is unread. A class whose name is rebound by a visible write is unread. An unread base, a splat or an order that C3 cannot build: no order.
   - `object` as the last base is left out. Written before another base there is no order (Python raises an error).
   - `Generic[..]` is left out when a later base of the same class is a subscripted repository class that itself reaches `typing.Generic` or `Protocol` through read bases (a repository class below `list` gives another kind of alias, and then `Generic` stays). Python does this too (`class N(Generic[T], Left[T], Right[T])`); without it 43 calls are lost.
   - Another outside class is a leaf, compared by module and name.
4. **An outside class before the holder** withholds the target: it may have the method. Exceptions are `typing.Generic` and `abc.ABC`, and only if the order holds no other outside class and `m` is neither `__init_subclass__` nor `__class_getitem__`. `Protocol` is no exception: it writes an `__init__` into its subclasses. For the same reason a class that names `Protocol` as a base may bind every name with two leading underscores.
5. **Decorators**, identified by import exactly as in `class_decorators::safe`:

| decorator | on K | before the holder | on the holder |
|---|---|---|---|
| `typing.final`, `enum.unique`, `mypy_extensions.trait`, `mypy_extensions.mypyc_attr(..)` | ok | ok | ok |
| `functools.total_ordering` | ok | not for `__lt__ __le__ __gt__ __ge__` | ok, it keeps what the body defines |
| `dataclasses.dataclass`, options as in `safe` | ok | not for `__x__` names except `__post_init__` | ok, same reason |
| `django.utils.deconstruct.deconstructible`, bare or with literal arguments | ok | not for `__new__`, `deconstruct` | not for these two, it replaces them |

   Any other decorator: no target. `deconstructible` counts when its import leads outside the repository or to the file `django/utils/deconstruct.py`. It must **not** enter the list for constructors, because it replaces `__new__`.
6. **Class keywords:** only `metaclass=` with `abc.ABCMeta`, identified the same way.
7. **Subscripted base** `B[..]` stands for `B`, unless `B` or a class above it that is read binds `__class_getitem__`.
8. **Subclasses.** For each loaded class M with several bases at or below K (found as today):
   - order read: go on from K in it. The first class that may bind `m` must be the holder. An outside class before the holder withholds (point 4).
   - order not read: today's coarse check for this M. In addition M withholds if an outside class other than `Generic` and `ABC` stands among its classes and more than one of its bases reaches the holder: then the outside class can come before the holder (`M(A, Thread, Z)`, `Z(Base)`, `Base(factory())`).
   - `may_bind` uses the table of point 5: a listed decorator counts for exactly the names it can set (`deconstruct` too), an unknown one for every `__x__` name, as today.
   - `__bases__` assigned on a class below K withholds, as today; so does one on any other class whose bases went into the order of M.

Point 8 also closes a known wrong certain target of slice 1: `class M(Job, threading.Thread, Z)` with `class Z(Base)` runs `Thread.run`, prism says `Base.run`.

## Files (about 350 lines without tests; `src/resolution.rs` and `src/call_graph.rs` do not grow)
All in `src/resolution/python/constructors/`:
- **`class_order.rs`, new.** `merge(class, sequences, direct) -> Option<Vec<T>>`: the loop of `method_order` in `classes.rs`, which then calls it with the same results. `method_lineage` (inherited `__init__`, class methods) is not touched. The base type (class, outside name, unread) and the order of a class, kept once per class.
- **`super_subclasses.rs`.** `Bases` also notes names from outside; `Class` keeps its bases one by one and in order beside the merged set. `may_disagree` asks the order first (point 8).
- **`super_targets.rs`.** `found` gets the `Subclasses` index and walks as in points 1 to 7. `plain_header` and `only_base` go; `base_class` takes one base expression.
- **`class_decorators.rs`.** Split `safe` into the test of one decorator plus the loop; its answers stay. New `effect(universe, path, class, name) -> Option<Effect>`: `None` for an unknown decorator, else nothing, adds if missing, or replaces.
- **`super_calls.rs`.** Build `Subclasses` before `found`.
- **Dependencies** (scoped builds): the files of all classes whose header or body was read, for proved **and** refused calls; for an order, of every class in it and above it, also when it could not be built.

Also: version constants with comments and pins (`src/cpg_cache.rs`, `src/cpg_cache/dfg_codec_tests.rs`, `src/navigation/call_edge_cache.rs`), the version lines in `AGENTS.md`, `README.md`, `docs/architecture/cpg-and-dfg.md`, and the `super()` paragraph in `docs/architecture/call-resolution.md` (it still says that an outside base does not withhold).

## What stays refused
`super(C, x)`; classes in functions; other decorators and metaclasses; type parameters; `@property` and other decorated methods; bases re-exported through a star import or a plain module, or below a folder without `__init__.py` (next PR, about 230 calls); a method patched in a test; several answers; `self.m()`.

## Tests first
Add to `super_call_cases.json`. Run every program under Python 3.13; `ran` is what ran. `mypy_extensions` and django need not be installed: put a small stand-in on the path outside the program's files. Record the red run on the exact base.
- **Red, certain afterwards:** `mixin-first` (`Job(Log, Base)`), `diamond-on-the-way` (`K(A, B)`, both below `Root`, only `B` and `Root` have it: `B`), `several-bases-higher-up`, `outside-above-the-holder`, `unread-above-the-holder` (`Job(Base[int])`, a base of `Base` is unread), `trait-and-mypyc-attr`, `final-on-the-caller`, `total-ordering` on the holder and before it, `total-ordering-keeps-a-body-method`, `dataclass-post-init`, `deconstructible` (from outside, and with the file in the program), `abcmeta` (`ABCMeta` and `abc.ABCMeta`), `subscripted-base`, `generic-first`, `abc-before-the-holder`, `generic-before-the-holder`, `init-through-two-bases` (positional and keyword), `classmethod-through-two-bases`; for subclasses `binder-before-the-caller` (`M(Mix, A)`), `binder-after-the-method` (`M(A, X)`), `sibling-with-total-ordering` (name `__init__`).
- **Existing rows that change:** `two-bases` and `same-name-stays` get a certain target. No other row may change; say so if one does.
- **Red, no target afterwards** (wrong and certain today): `outside-base-in-a-subclass`, the program under point 8; `outside-base-with-an-unread-order` (the program in point 8 with `Base(factory())`); `bases-written-on-a-sibling` (`M(A, S, Z)`, `S.__bases__ = (X,)`); `sibling-replaces-by-decorator`: `M(A, S)`, `S(Root)` is `deconstructible`, the name is `deconstruct`.
- **No target, before and after:** `outside-base-first` (`Job(Thread, Base)`), `outside-base-of-a-mixin`, `abc-beside-an-unknown-outside-class`, `protocol-writes-init` (`class P(Protocol)`, `K(P, Base)`: `Base.__init__` does not run), `total-ordering-adds` (`K(O, Low)`, only `Low` spells `__le__`: the one that `O` was given runs), `dataclass-adds` (`__init__`), `deconstructible-replaces` (`deconstruct`), `decorator-of-the-same-name-in-the-repository`, `decorator-name-rebound`, `metaclass-of-the-repository`, `class-getitem-of-the-repository`, `base-class-or-outside` (the `try` form), `splat-on-the-caller`, `subclass-puts-a-class-in-between` (`K(A, B)`, `M(K, C)`, `C(B)`: `C` runs).
- **Known limits, pinned as they are:** those of slice 1; an unknown decorator on a sibling that sets an ordinary name; a metaclass with its own `mro()` or `__getitem__`; an outside class that itself inherits the holder; an `__init_subclass__` that assigns the method; the names that Python's machinery writes (`__final__`, `__abstractmethods__`, `__dataclass_fields__`). One test each for the first two, one line in the guide for the rest. Do not build a proof against them.
- **How to state an answer.** Before editing, write down for each row the list of targets, kind, confidence and offset on the exact base. "No target" means: no `python_super_call` and no certain edge; a possible target that the base has may stay. `outside-above-the-method` is certain on the base already: a control. `same-name-stays` has the right target as possible already: red is its confidence, kind and `skip`. The table expects two calls per program: give both forms or declare the number.
- **Unit tests:** `Generic` before a class below `list` and before a class below `Generic`, compared with Python; `merge` against Python's `__mro__` for ten hierarchies, one of them without an order; the constructor list refuses `deconstructible`.
- **Values** (`src/cpg/python_super_call_tests.rs`): positional, keyword and result through two bases; the walk of `mixin-first` reaches a sink in `Base`; no edge for `outside-base-first`.

**Builds** (`python_super_call_build_tests.rs`, same pattern: cold, stored, partial and scoped agree; caller unchanged): (a) the mixin before the base gets the method; (b) in another file `Mid(A, B)` becomes `Mid(B, A)`; (c) a class of the way gets an unknown decorator, and back; (d) `AB(A, X)` becomes `AB(X, A)`, with `X(Root)` binding the name: refused, then certain; and back; (e) a class above the holder gets `__class_getitem__`; (f) a file without a class gets `base.Base.run = other`; (g) the package file that re-exports a base points to another class; (h) an edit takes the disagreeing subclass out of the hierarchy. For (f) to (h) first run the same edit on the base with a call that slice 1 resolves: if the scoped build differs from the cold one there too, report it and pin it, do not repair it here. In the active refresh: a file with a base that was missing is added and removed. `RAYON_NUM_THREADS` 1 and 4 in separate processes.

## Commits and commands
Four commits: red tests; decorators, `ABCMeta`, subscripts; `merge` moved out; order for the way and the subclasses, versions, guides.
`cargo test --lib resolution`, `--lib cpg`, `--lib navigation`; `cargo test --test lang_python`, `--test navigation`, `--test integration`; `cargo test -p prism-mcp`; `cargo build --release` and the Tier-A matrix; `cargo fmt --all --check`; clippy; `scripts/ci/check-agent-guides.sh`; `python3 scripts/file_size.py` on the changed files. Name what you did not run.

## Prediction (the controller measures, seven repositories)
**821 new certain targets, 784 product and 37 tests:** mypy 404 + 3, django 276 + 34, saleor 52, superset 43, click 9, flask and httpx 0. 331 of these calls had a wrong list before slice 1, 490 had nothing. Without `deconstructible` 708. **Floor:** 740 in total and 85 % in each repository, or one repairable reason.

**Stops:** one wrong new certain target; one of the 1,043 certain targets of slice 1 lost or changed, unless Python disagrees with it; a changed call that is no direct `super().m()`; a changed constructor or class-method link; a build that differs from the cold one; a lost line in the walks that is a right flow; more than 1 % more instructions on django or superset.


**Base commit:** 06da29617685a8dfa22174f319bde555a519c1d9 (main with #1275). Where the plan says more or other than this order, this order wins. Your branch: feat/1087-super-several-bases. Refs #1087, Refs #1185.
