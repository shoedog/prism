# Plan, version 2: Python calls through `super()`, `self` and `cls`

Refs #1087 (last part), #1185 (part 1), #1210. Integration base: main fc1d30a1 plus both parts of #1087 (class and static methods through the class; inherited `__init__`). They use cache versions 257/114 and 260/117. The first PR takes the next free ones: **263** for the CPG cache and **118** for the navigation call edges.

Version 2 folds a design review ("build after changes") and the decisions made on it. Section 8 answers the review point by point.

**In short.** `super().m()` is mostly wrong today: of 1,176 product calls that have a target, 1,174 have a wrong one, and 1,120 name the calling method itself. `self.m()` and `cls.m()` with an inherited `m` mostly have no target. Three PRs:
1. zero-argument `super()` in a method, over a chain of single bases: the own class goes, the right target comes;
2. several bases, `super(C, x)`, and decorated classes;
3. inherited `self.m()` and `cls.m()`.

## 1. The problem, one program per form

`base.py`, used by all:

```python
import os
class Base:
    def run(self, cmd):
        os.system(cmd)
```

**A. `super().m()` goes to its own caller.**

```python
from base import Base
class Job(Base):
    def run(self, cmd):
        super().run(cmd)      # today: Job.run, uncertain. Right: Base.run
```

Run on main: the only target is `Job.run`, the value flows back into the parameter of `Job.run`, and `taint-reaches` from `cmd` to `os.system(cmd)` answers `NotReached`.

**B. An inherited method in another file, or more than one class up.**

```python
class Task(Base):
    def begin(self, text):
        self.run(text)        # today: no target. Right: Base.run
```

Run on main: no target, `NotReached`. With one base in the same file it is found today, and certain.

**C. Several bases.** In `class View(LogMixin, Base)`, `super().run()` asks `LogMixin` first, then `Base`: Python's method order (C3).

**D. A subclass changes what `super()` means.**

```python
class A(Root):
    def go(self): super().go()     # an A: Root.go. An AB: B.go
class B(Root):
    def go(self): ...
class AB(A, B): pass
```

**E. A mixin** whose own bases have no `go`: only the classes that use it say where the call goes.

**F. The method is outside the repository**: `super().save()` in a Django model. The right answer is no target; today the caller itself is listed.

## 2. Numbers

**How measured.** A syntax-only script resolves base classes through imports, re-exports and star imports, builds the method order of each class, and compares what a call reaches with a `call-stats --dump-sites` of main. Seven repositories have such a dump: click, flask, httpx, mypy, django, saleor, superset. For five more (pandas, botocore, pydantic, starlette, rich) only the script ran. Its method order was compared with Python's own for empty classes with the same bases: no difference in the 29,048 classes that could be rebuilt. "Product" is code outside test folders. All gains are predictions of this script; no prototype was built. Version 2 corrects a fault of the script (`save.alters_data = True` in a class body was read as a new value of `save`), so some counts are slightly higher than in version 1.

### Today, seven repositories

| `super()` | product | tests |
|---|---:|---:|
| calls | 2,590 | 684 |
| with a target | 1,176 | 350 |
| at least one target is wrong | 1,174 | 350 |
| the calling method itself is listed | 1,120 | 347 |
| a repository method is on the chain | 2,048 | 477 |
| the written class and all known subclasses agree on it | 2,044 | 477 |
| certain today | 0 | 0 |

| `self.m()`, `cls.m()` | product | tests |
|---|---:|---:|
| `m` is inherited from a class of the repository | 2,266 | 13,737 |
| all known subclasses agree | 2,135 | 13,737 |
| without the right target today | 1,952 | 11,933 |

### The first PR

Counted step by step with the exact rule of section 3.2:

| | product, 7 | tests, 7 | product, 5 more | tests, 5 more |
|---|---:|---:|---:|---:|
| `super()` calls of the shape: zero arguments, directly in a method, one base each up to the method, no decorated class and no class keyword there, one plain, class or static `def` | 1,067 | 282 | 127 | 152 |
| a class of the way is not at module level | 0 | 61 | 0 | 4 |
| withheld: a subclass with several bases may disagree | 17 | 3 | 8 | 0 |
| of these, a known subclass really disagrees | 2 | 0 | 2 | 0 |
| **certain target** | **1,050** | **218** | **119** | **148** |
| **of these without the right target today** | **982** | **209** | 119 | 148 |

- No call where a known subclass disagrees is admitted.
- New product targets by repository: django 516, superset 157, saleor 154, mypy 118, click 27, httpx 8, flask 2. 409 are `__init__`.
- 776 of the 982 pass positional values, 322 keyword values; 412 use the result. 278 methods get their first product caller. In 396 the method is in the same file as the call.
- **Upper limit, not a promise.** The proof is stricter than the script. The class-method part of #1087 reached 183 of 279 predicted product calls and 630 of 1,623 predicted test calls. The same shares give about 640 product and 80 test calls here.

State of the 1,176 product and 350 test calls after the first PR, if the script is right:

| | product | tests |
|---|---:|---:|
| the pool is replaced by the certain target | 520 | 117 |
| no target is left, because all were in the own class | 614 | 186 |
| a target is still listed | 42 | 47 |
| of these, a wrong one | 36 | 42 |

### The later PRs (candidates, script)
- **PR 2:** 898 more product and 241 more test calls of `super()` with a method the script can prove. Decorators the present list accepts cover all but 178 of the 1,880 product candidates of PR 1 and 2 together.
- **PR 3:** 1,612 product and 8,034 test calls, all without any target today.

### How often the reviewed special cases occur
Counted on all twelve repositories, product and tests together:

| case | occurrences | treatment |
|---|---:|---|
| a class-body alias (`f = A.f`) on the order of a `super()` call that leads back to the calling class | 0 | known limit, pinned in a test |
| an outer class and its nested class both above one class | 0 | right by identity anyway |
| **a class that inherits from a class of the same name** | **515 classes**, 39 `super()` calls reach such a class (`Blueprint` of flask, 36 in django, 2 in pandas) | **handled**: classes are compared by file and byte span, never by name |
| `@dataclass` below the method that would make the `__init__` | 0 | decorated classes are refused in PR 1; `dataclass` stays refused for `__init__` in PR 2 |
| a class decorator that sets the called name itself | 1 inherited `self` call (`visit_Attribute`, pandas) | PR 3 refuses unknown decorators |
| other class decorators on the way | `deconstructible`, `html_safe`, `add_ops`, `disallow` set names on the class; they, `set_module` and `register_lookup` return the same class | refused in PR 1; PR 2 may take one only with the names it sets |
| `__getattribute__` in a class above or below, inherited `self` / `cls` | 2 calls (`django/utils/text.py`) | PR 3 refuses it |
| `__getattr__` there | 317 calls | harmless, see 3.4 |
| `self.m = ..` where `m` is an inherited method that is called | 0 | PR 3 refuses it |
| `super()` in a comprehension or nested function | 3 zero-argument calls | refused |
| a subclass with several bases that disagrees, in the shape of PR 1 | 4 of 1,194 product calls | withheld |

## 3. Design

### 3.1 What the answers mean

"Certain" follows the written contract of static binding: the name is bound by the language's rules to one callable. Decided: `super()` and inherited `self` / `cls` may be certain when the order is read and all known subclasses agree. A disagreeing subclass in a test folder withholds it too.

| the call | answer after PR 1 |
|---|---|
| shape of PR 1, chain read, no loaded subclass may disagree | the method, certain, alone |
| direct zero-argument `super()`, anything else | today's targets without the methods of the own class |
| `super(C, x)`, nested functions, comprehensions, a scope that binds `super` | unchanged |

An uncertain set of several targets is not part of PR 1.

### 3.2 The rule of the first PR

**Which call.** The source text of the called object is a call of the name `super` without arguments. The innermost function around the call is a `def` that stands directly in the body of a class at module level. No lambda or comprehension stands between. The `def` has a first positional parameter, is no `@staticmethod` (except `__new__`), and never binds that parameter or `super` again. Neither the class body on that path nor the module binds `super`. Neither has a parse error on that path.

**What is dropped.** Let K be the class node (file and byte span) around the call. Dropped are the calling method and every target whose class node is K. A target in a class nested in K, or in another class of the same name, stays. A method whose class span is ambiguous stays. The list is not filled up with other guesses. This holds whether or not a replacement is proved.

**What is put in.** Start at the base of K and go up:
1. Each class from K to the method found has exactly one base, no class keyword, no type parameters and no decorator. The base is found by the class routes of #1087.
2. A class body that does not bind the name at all: go on. A body that may bind it, or binds it otherwise than by one unconditional `def`: stop, no proof.
3. The `def` is plain, or has exactly one built-in `@classmethod` or `@staticmethod`.
4. No visible write to that name on a class of the way (`Writes::method_slot`), and none of these classes is itself replaced.
5. What stands above the found method is not read. It cannot change the answer.

**Who may disagree.** A subclass with one base never changes what `super()` finds in K: its order is itself, then the order of its base. Only classes with several bases matter. For each loaded class M with several bases that is below K:
- if a class above M binds the name, and it is neither on the way from K up, nor below K, nor above the found method on K's own chain: no certain target;
- if a repository base above M cannot be read: no certain target;
- a base from outside the repository does not withhold.

If a base of M is unread, M counts as below K when the last name of the unread base is the name of K or of a known subclass of K. This check needs no method order. It withholds 25 of 1,194 product calls, among them all 4 real cases.

**Formal slots (`skip`).** Decided from the found `def`: explicit decorator first, then the special names.

| found method | calling method | skip |
|---|---|---:|
| plain | receives an instance | 1 |
| plain | `@classmethod`, `__new__`, `__init_subclass__`, `__class_getitem__` | 0 |
| `@classmethod`, `__init_subclass__`, `__class_getitem__` | any | 1 |
| `@staticmethod`, `__new__` | any | 0 |

### 3.3 Where the code goes (first PR)

New files:
- `src/resolution/python/constructors/super_calls.rs`, about 350 lines:
  - `SuperCalls { sites, scoped_routes }`, a field of `ConstructorCalls` beside `class_methods`; a `SuperSite` holds the caller, the span of K and, if proved, target and skip;
  - `at_call(universe, module, call) -> Option<Anchor>`: "which call";
  - `CallGraph::admit_python_super_call(site, outcome)`: drop and put in;
  - `CallGraph::python_super_offset(..)` and `python_super_offset_at(..)`.
- `src/resolution/python/constructors/super_targets.rs`, about 250 lines:
  - `found(universe, K, name, changes) -> Option<Found { target, skip, way, dependencies }>`, kept once per (K, name);
  - `Subclasses::new(universe)`, the loaded classes with several bases and all links from base to subclass, built once;
  - `Subclasses::may_disagree(K, way, name) -> bool`.

Changed files:
- `constructors.rs`, `index_python_constructor_calls`: call the new index before `self.python_constructors = index`. It needs its own loop, because the present one skips a call whose first name the module does not bind. Take the text from `source_call`: the skeleton of a scoped build has no qualifiers.
- `src/resolution/free.rs`, `admit_and_filter_family`: one line after `admit_python_class_method`. Navigation, the CPG and the Go memo all pass here.
- `class_methods.rs`: `python_class_method_offset` and `python_class_method_offset_at` ask the new index too. Their users then need no change: positional values (`cpg/build.rs`, `callee_legacy.rs`, `step5b_reference.rs`), keywords (`python_keyword_arguments.rs`), results (`direct_results.rs`), the walk (`walk_proofs/slot.rs`, `trace_cuts.rs`).
- `src/resolution/kinds.rs`: `PythonSuperCall`, `python_super_call`, and its test.
- `src/cpg_cache.rs` (263), `src/cpg_cache/dfg_codec_tests.rs`, `src/navigation/call_edge_cache.rs` (118), `AGENTS.md`, `README.md`, `docs/architecture/cpg-and-dfg.md`; one paragraph in `docs/architecture/call-resolution.md`.

Reused as they are: `Universe::imported_class`, `Module::unique` and `class`, `Exports::constructors`, `Suite`, `SlotReader`, `Writes::method_slot`, `accessors::function_id`. **Not** reused: `method_lineage` (it reads the whole chain and refuses more than a method lookup needs) and `ClassMethods::at_call` (it refuses names that begin with two underscores, so every `__init__`). `src/resolution.rs` and `src/call_graph.rs` do not grow.

### 3.4 `super()` and `self` need different care
Checked by running Python 3.13: with a `__getattribute__` in the class, or `self.m` set on the instance, `super().m()` still reaches the method of the base, while `self.m()` does not. `__getattr__` runs only when nothing is found, so it changes neither. The two refusals therefore belong to PR 3, not to PR 1.

### 3.5 Cached, scoped and partial builds

This text replaces section 3.4 of version 1, whose comparison of two indexes is dropped.

> **Derived index.** The super index is part of the index that `index_python_constructor_calls` makes anew from all loaded files. It is never merged from an older graph.
>
> **Cached partial rebuild and active refresh.** Both call `apply_python_constructor_calls` on the merged graph with the current files, before indirect resolution and before the CPG is assembled. The assembly makes all argument and result edges anew, so an unchanged caller gets the new answer. No further step is added. If a test shows a kept call record or local data-flow fact that depends on the answer, this case takes a cold rebuild.
>
> **Added and removed files.** The stored CPG cache is not used when the set of files changes. The active refresh of navigation is, so it has its own test for an added and a removed subclass file.
>
> **Diff-scoped build.** `prepare_python_constructor_scope` reads all admitted files. For every super call in the shape of the rule, proved or refused, it records these files as dependencies: the way read so far, the found method, every loaded subclass, and every class above a subclass with several bases. Each dependency leads to the file of the caller and, if proved, of the target. A changed file then brings the caller into the scope, also when the change makes or breaks a refusal. The second pass proves over the same admitted files (`apply_python_constructor_calls(all_files, ..)`), never over the subset. A target whose file is not in the subset is not put in; the own class is dropped all the same.
>
> **A review that has not loaded every file.** All files of the proof must be loaded: the caller, the way, the found method, and the package files on the import routes. If the listing of the repository failed, import routes stay unproved. A loaded subclass with several bases whose base is a listed file that is not loaded withholds the certain target. A Python file that is listed and not loaded does not withhold it by its mere existence. That an unseen file can hold a disagreeing subclass is a known limit, written down and pinned by a test.

**Why the last sentence differs from the review.** The existing rules are no stricter: the same-file rule for `self` never looks at subclasses (1,034 of 13,519 product calls of a method of the own class have a known override), and the two parts of #1087 treat an unread file elsewhere as unknown code. A review loads the files of the diff and then only what it follows from there. Withholding on every unread Python file would withhold nearly every certain target in nearly every review. What it would protect: 4 of 1,194 product calls in the shape. In 3 of the 4 the files of the call already show the subclass (`CacheMiddleware` in django and `RestXMLParser` in botocore stand in the same file; `ModelFormMixin` in django stands there with a base that is not loaded, which withholds). The fourth, `BaseWindowGroupBy` in pandas, has its disagreeing subclasses only in other files.

## 4. Alternatives, and why not

- **Drop the own class in one PR, add the target in the next.** The first alone leaves 1,066 product calls empty although about half can be answered in the same place.
- **Use `method_lineage`.** Every class down to `object` must pass it. The same strictness admits 544 of 2,048 calls.
- **C3 in the first PR.** 1,431 of 1,647 candidates of PR 1 and 2 have one base each. The order over several bases is needed only for the rest.
- **Any unread base withholds, whatever its name.** Five of the seven repositories have such a base somewhere; 1,022 of 1,065 agreeing product calls would be lost.
- **Look bases up by their last name** (`class_lineage.rs`). Made to keep guesses, not to prove.

## 5. PR 1, for the engineer

One PR, two commits: (1) drop the own class, (2) put the target in.

### 5.1 Tests to write first
A table `super_call_cases.json` with a runner `super_call_tests.rs`, like `class_method_cases.json`. Every program is run with Python 3.13; the expected target is what ran. Each has a positional and a keyword call. All class names below are module-level unless stated.

**Gets the target (red on main):**
1. `one-base-other-file`: program A.
2. `three-levels`: the middle class does not bind the name.
3. `init-keyword`: `super().__init__(cmd, mode=cmd)`.
4. `routes`: base by relative import, re-export in `__init__.py`, `mod.Base`.
5. `same-name-base`: `from .sansio import Blueprint as B` / `class Blueprint(B)`; the target is the other `Blueprint`.
6. `classmethod-to-classmethod`, `method-to-static`, `new`: `super().__new__(cls, v)`.
7. `outside-above-the-method`: `class Base(threading.Thread)` has the method itself.
8. `function-attribute`: `save.alters_data = True` in the class body after `def save`.
9. `single-base-subclass`: a subclass that overrides the name changes nothing.
10. `getattribute-and-field`: section 3.4; `super()` still reaches the base.

**Drops the own class, puts nothing in:**
11. `outside-only`: program F. 12. `sibling-copy`: two `def` of the name in the class. 13. `middle-assigns`, `middle-conditional`, `middle-deletes`, `accessor`, `other-decorator`. 14. `decorated-class-on-the-way`, `metaclass-keyword`, `two-bases`. 15. `patched`: `Base.run = other` in product code and in a test. 16. `diamond-in-product`: program D. 17. `disagreeing-subclass-in-tests`. 18. `subclass-with-unread-base`.

**Nothing changes (green on main):**
19. `shadowed-super`: in the function, the class and the module. 20. `nested-function`, `lambda`, `comprehension`. 21. `two-arguments`. 22. `nested-class-as-later-base`: `class C(Outer, Outer.Inner)`; the method of `Outer.Inner` stays in the list.

**Known limits, pinned as they are:** 23. `class-body-alias`: `class A: def f: super().f(..)`, `class B: f = A.f`, `class C(A, B)`: Python runs `A.f` again, prism drops it. 24. `unseen-subclass`: the files without the disagreeing subclass give a certain target, with it none.

**Values** (`src/cpg/`): `super_positional_reaches_the_base_parameter`, `super_keyword_reaches_the_base_parameter`, `super_result_returns_to_the_caller` (assigned and returned directly), `super_no_edge_into_the_calling_method`, `super_walk_reaches_the_sink_of_the_base` (A answers `Reached` at `os.system(cmd)`), and the skip table of 3.2.

**Builds**, after the pattern of `inherited_constructor_cached_partial_and_scoped_edits_match_cold`: cold, stored hit, partial, scoped agree after (a) the base changes, (b) the middle class gets the method, (c) an unchanged caller loses its target because `AB(A, X)` becomes `AB(A, B)` in another file, (d) the reverse. In the active refresh: (e) the file with `AB` is added, (f) it is removed. All with `RAYON_NUM_THREADS` 1 and 4.

Existing tests stay green, among them `inherited_self_grandparent_drops` and `inherited_self_mi_drops` (they change in PR 3).

### 5.2 Measurement
Seven repositories, base against head, `call-stats --dump-sites`, joined by caller and byte span. Every changed pool goes into a ledger with its reason.
- **Correctness, must be zero:** right targets lost; new certain targets that are wrong; changed calls that are not direct zero-argument `super()`; certain targets of main lost or changed; undecided rows of the ledger.
- Read in the source: 60 new certain targets (40 product, over all repositories), all calls withheld because of a subclass, and 40 calls that end without a target.
- **Yield, reported apart:** prediction 982 product and 209 tests as the upper limit, about 640 and 80 with the shares of the previous part. Calls that list the own class: 1,136 to about 13 product, the rest being shapes that are not touched.
- `dfg-stats --edges` won and lost; whole walks from 100 fixed starting lines, every lost line read; findings of 40 real reviews; instructions and memory for django and superset (guide: at most +1 %).

### 5.3 What stops it
- One wrong new certain target, or one right target lost, that is not one of the two pinned limits.
- Fewer than 450 new product targets, unless the ledger explains it by one repairable reason.
- A build that differs from the cold one.
- Lost lines in the walks that turn out to be right flows.

### 5.4 Size, risk, place
About 600 lines and 900 lines of tests and programs. Risk: middle, mostly the scope of partial builds. Build and all tests run in a cloud VM with 4 cores and 15 GB without the repositories. The measurement needs the repositories.

## 6. The next PRs

**PR 2: several bases, `super(C, x)`, decorated classes.** Take `method_order` out of `classes.rs` as a function over (class, bases) and use it for the way and for the subclasses, which replaces the coarse check of 3.2. For `super(Other, x)` find `Other` at the place of the call and ask the subclasses of the class **around the call**, not those of `Other`. Accept `trait`, `mypyc_attr`, `total_ordering` and `final`; `dataclass` never for a name it may make. Decide here whether an uncertain set of several targets is shown: navigation only, no values, until it has its own flow tests. Candidates: 898 product, 241 tests. Stop: a wrong certain target. Size about 400 lines. Cloud: yes, except the measurement.

**PR 3: inherited `self.m()` and `cls.m()`.** Only calls without any target today. The way starts at the class itself. All known subclasses must agree, single-base subclasses that override included. Refused: `__getattribute__` in a loaded class of the way or below, `self.m = ..` there, a rebound receiver, an unknown decorator, `self.__m()`. Program B, program C with `self`, and the change of `inherited_self_grandparent_drops` come first; `inherited_self_mi_drops` changes only where the order is proved. Candidates: 1,612 product, 8,034 tests. Stop: a wrong certain target among 60 read, or won lines in the walks that are mostly wrong (read 40). Measure graph size and memory: the test links are many. Size about 250 lines. Cloud: yes, except the measurement.

**Not planned, needs its own count:** targets for mixins (E, about 65 product calls), and overrides beside a certain target.

## 7. Questions for the owner
None open. Both questions of version 1 are decided (3.1).

## 8. The review, point by point

1. **A skipped class can still supply the body.** Accepted: identity by file and byte span. Same-named classes are real (515). The alias case is right Python, but occurs 0 times in twelve repositories: pinned as a known limit, not proved. So the text "preserve the baseline when an alias leaves it open" is not taken over.
2. **Anchor, receiver and lookup must be proved.** Accepted for the call shape, the builtin binding, the skip order and the subclasses in tests. Two differences. Lookup hooks and instance fields do not touch `super()` (program in 3.4), so they wait for PR 3. An unread base with another name does not withhold: that would cost 1,022 of 1,065 calls.
3. **Three kinds of builds.** Accepted, with the exact text in 3.5. Difference: an unread Python file alone does not withhold; the count is there.
4. **#1087 gives parts, not the whole proof.** Accepted: 3.3 names what is reused and what is not, and the versions.
5. **Removal and target in one PR, narrow first.** Accepted. The review counts 990 product and 272 test candidates; the exact rule gives 982 and 209. The difference in tests is 61 calls in classes that are not at module level. The 475 calls without a repository target are not taken as a proof of absence: only the own class is dropped there.
6. **Read source cases.** Its 14 cases should be among the 60 that are read in 5.2.

## 9. Not checked
- No prototype was built; the gain in walks is not measured.
- That the assembly of a partial build needs no further step was read in the code, not tried.
- The script does not read writes from outside a class (`C.m = ..`, `patch`); the proof does.
- The cost of the subclass index in time and memory. The twelve repositories have 3 to 528 classes with several bases each.
