# Plan: Go interface calls without a target

Issues: #1180 (rest), #1216, #1217, #1237. Base: main 2e6aee28a (CPG cache 254, nav call-edge cache 113).
The numbers come from a build close to that commit.

**Short answer.** In eleven Go repositories, 29,825 calls go through an interface that the repository declares and that a type outside the tests implements. 21,729 of them (73 %) have certain targets today, and 8,096 have none. Eleven small PRs remove the obstacles of about 3,600 of these. The first two are being built in parallel: `struct{}` in a signature, and written types in `var ( .. )`.

This is version 2. It folds the plan review: the collection count is corrected (772 was too high, 549 are in scope), embedded names go by identity, the standard-library table is listed, the third-party embeds are out of its yield, there is no name-based fallback for unread interfaces, and one gate holds for every PR.

## 1. The problem, one program per form

All programs were run on prism. In each, `T` is the implementer, so `(T).Run` is a right target. "Possible" is a `NameOnly` target. Prism gives it only because the method name is rare; with a second method of that name the answer is "nothing".

**A. The type of the receiver is written, and prism does not read it**

```go
type M interface{ Run() }
type T struct{}
func (T) Run() {}

// A1 collections                                             today
func a(ms []M)            { for _, m := range ms { m.Run() } } // possible
func b(ms []M)            { ms[0].Run() }                      // possible
func c(ms []M)            { m := ms[0]; m.Run() }              // possible
func d(ms map[string]M)   { for _, m := range ms { m.Run() } } // possible

// A2 a field through an embed
type Deps struct{ Log M }
type S struct{ *Deps }
func (s *S) e() { s.Log.Run() }  // possible
func f(s *S)    { s.Log.Run() }  // nothing

// A3 package variables
var ( grouped M )
var single M
func g() { grouped.Run() }       // possible
func h() { single.Run() }        // certain, right

// A4 a package variable of another package
func i() { q.V.Run() }           // possible   (package q: var V M)
```

A3 has a second half, not in any issue. `R` is an interface with `New() M`:

```go
import "testing"                 // any import from outside the repository, without a name of its own
var runner R
func j() { c := runner.New(); c.Run() }   // nothing; certain and right without the import
```

**B. The type is known, and prism cannot read the methods of the interface**

```go
type Page interface { api.Namer; Kind() string }   // B1: Kind and Name both get nothing
type Err  interface { error; Code() int }          // B1: the same for the built-in error
type RW   interface { http.Flusher; Size() int }   // B2: the same for the standard library
type KV   interface { Done() <-chan struct{}; Stop() }   // B3: Stop and Done both get nothing
//go:build x      type Binding interface{ Name() string }  // B4: two files, opposite build lines
//go:build !x     type Binding interface{ Name() string }  //     Name gets nothing
```

B3 is not in the issues. One `struct{}` in one signature makes the whole interface unreadable.

**C. The call is on a struct that embeds the interface**

```go
type Rec interface{ Wait() }
type Store struct{ Rec }
func k(s *Store)         { s.Wait() }      // certain, right
func (s *Store) l()      { s.Wait() }      // nothing
type H struct{ st *Store }
func (h *H) m()          { h.st.Wait() }   // possible
type Far struct{ u.Rec }                   // Rec in another package
func n(f *Far)           { f.Wait() }      // nothing
```

**`s.c.M()` (field chains) is mostly done.** One and two fields after the receiver or a parameter give certain targets today. `d.s.c.m.Run()` (three fields) gives a possible one, and `m := c.m; m.Run()` does too.

**`os.FileInfo` and `fs.FileInfo`** (#1237, item 1). An interface with `Stat() (os.FileInfo, error)` gets the type that writes `os.FileInfo` and silently misses the one that writes `fs.FileInfo`.

## 2. Numbers

### How it was measured
- Calls and right targets come from go/types on linux/amd64. The standard library is read from source. **Third-party modules are not available offline and are empty stubs.** Types that need them are unknown, and a type that implements an interface only through a third-party embed is not seen.
- For each call without a target, one small function per fact of the receiver was added to a copy of the repository, so prism answered for each fact alone. Controls: the calls of the copy give the same answers as the untouched repository (gin 9,063 calls, 0 differ; etcd 69,228, 0; prometheus 115,862, 2, both next to one broken probe).
- "What is won": the obstacles in the interface (B) were removed in the source of a second copy. Interfaces were written out with all their methods, gin's second declaration was blanked, and `struct{}` was replaced by a type prism reads. Prism ran again and every new target was compared with go/types.
- Repositories: gin d75fcd4c9, caddy 77e9ce740, apache-answer 6744295fa, etcd 61d518f55, delve de699e326, hugo a00b5c72a, zap 5b81b37b8, go-redis 1cfa927b8, prometheus 505095b64, vitess 16bcb9432, miniflux faecfa2fa.

### Where main stands

| repository | calls | certain | without | of these: possible target |
|---|---:|---:|---:|---:|
| gin | 232 | 26 | 206 | 25 |
| caddy | 175 | 85 | 90 | 28 |
| apache-answer | 935 | 927 | 8 | 8 |
| etcd | 5,799 | 4,137 | 1,662 | 193 |
| delve | 1,823 | 1,400 | 423 | 97 |
| hugo | 2,838 | 1,003 | 1,835 | 316 |
| zap | 493 | 418 | 75 | 14 |
| go-redis | 748 | 285 | 463 | 51 |
| prometheus | 6,341 | 4,783 | 1,558 | 203 |
| vitess | 10,435 | 8,659 | 1,776 | 244 |
| miniflux | 6 | 6 | 0 | 0 |
| **all** | **29,825** | **21,729** | **8,096** | **1,179** |

For 323 of the 8,096, prism records no call at all. They stand in functions inside a package-level `var x = ...` (go-redis tests, hugo). That is a separate gap and needs its own issue. The tables below cover the other 7,773.

### First obstacle, and what is won when it is removed
*Alone*: the calls for which this is the only obstacle. *In order*: the calls that become complete when the PRs land in this order. *Targets* belongs to *in order*; the calls with more than 40 targets are counted in the last column and are not in *targets*.

| PR | obstacle | alone | in order | targets | where | calls > 40 |
|---|---|---:|---:|---:|---|---:|
| 1 | `struct{}` in a signature | 340 | 340 | 442 | etcd 320, delve 18, caddy 2 | 0 |
| 2 | package variable, written type in `var ( .. )` | 187 | 188 | 532 | etcd 144, vitess 44 | 0 |
| 3 | result of a method on a package variable, file with an outside import | 10 | 236 | 474 | etcd 226, go-redis 6, hugo 4 | 0 |
| 4 | element of a collection whose type is written out | 549 | 551 | 2,750 | prometheus 278, etcd 114, vitess 100 | 6 |
| 5 | field through an embed | 427 | 431 | 2,810 | hugo 193, vitess 139, etcd 52 | 35 |
| 6 | embedded interface, reached from the own receiver or a field | 212 | 212 | 638 | delve 120, etcd 85 | 0 |
| 7 | interface embeds one of another package of the repository, or `error` | 420 | 456 | 1,108 | hugo 338, vitess 81, etcd 21 | 0 |
| 8 | struct embeds an interface of another package | 256 | 373 | 1,140 | hugo 189, etcd 86, vitess 68 | 0 |
| 9 | interface embeds one of the standard library | 336 | 503 | 767 | hugo 380, gin 62, zap 27, caddy 19 | 0 |
| 10 | package variable of another package | 194 | 194 | 550 | go-redis 149, hugo 22, gin 14 | 0 |
| 11 | interface declared once per build | 27 | 130 | 1,434 | gin 130 | 0 |
| | **sum** | | **3,614** | **12,645** | | **41** |

PRs 4 and 5 win the most targets. PRs 1 to 3 come first because they are small and their gain is measured or easy to check. PR 11 needs PRs 2 and 7.

**The corrected collection count.** Version 1 looked at the *first* collection in the receiver. What matters is the collection that *directly* supplies the value on which the method is called. In `for _, g := range groups { for _, r := range g.Rules() { r.Name() } }` that is `g.Rules()`, not `groups`. All 1,691 calls that lack only an element fact were classified again, and the form of each was read from the syntax tree:

| | calls |
|---|---:|
| **in scope: interface element, type written out, on a parameter, a local or a field path of at most two fields** | **549** |
| – range value | 269 |
| – direct index, `xs[i].M()` | 157 |
| – local from an index, also `x, ok := m[k]` | 123 |
| same, collection is a variadic parameter `ms ...M` | 22 |
| a further step after the element, `xs[i].f.M()` or `xs[i].f().M()`, written collection | 80 |
| collection of a named type (`type Modules []Module`) | 184 |
| collection from a call | 498 |
| all others (collections in collections, values, copies, package variables) | 358 |

### How firm this is
- **Measured in an altered copy:** interfaces written out in full, gin's second declaration blanked and `struct{}` replaced, all at once. 1,029 calls gain 2,290 certain targets. **None is wrong**, and 995 calls get their complete set. By obstacle: `struct{}` 355 calls and 498 targets, embeds of the repository and `error` 384 and 999, standard library 234 and 432, per build 27 and 310; 29 calls belong to no single one. Because everything changed at once, these are predictions for a single PR, not lower bounds.
- One hugo call loses two targets that go/types lists, because the operand of its assertion becomes readable and rules them out. Not checked by hand.
- **PR 2:** grouped declarations written as single ones in etcd, all 69,228 calls matched. 145 calls gain; 143 go through interfaces and are right, 2 are concrete and were not graded. The 44 in vitess come from the classification only.
- **PR 3:** the 226 in etcd are what is left after PR 2. The cause is shown in a small program with and without the import, not on etcd.
- **PR 4:** no probe can ask for the type `[]M` by itself, so no fact of these receivers was seen. The set of implementers is right for all of them.
- **PRs 5, 6, 10:** every fact was asked alone, and all but the named one are answered.

### Left over
| form | alone |
|---|---:|
| collection from a call | 498 |
| other collections (see above) | 358 |
| `x := a.b` (178 of 180 in etcd are one form, `x := pkg.F(c).KV`) | 320 |
| result of a function | 228 |
| result of a function value | 190 |
| package variable or local typed by its value | 187 |
| operand of an assertion is not readable (`any` in a field, an outside interface) | 184 |
| collection of a named type | 184 |
| result of a method | 174 |
| interface embeds a third-party one (all vitess) | 6 |

Also counted:
- **Certain but incomplete sets:** 248 calls. 195 are prometheus `index.Postings`, where the missing implementer is a generic type.
- **#1217, case 2** (method in a test file, called from the external test package): 2 calls in delve. By name alone, at most 38 in go-redis and 1 in hugo.
- **#1237, item 1:** none in the lists of incomplete sets that were read. The calls lost behind assertions were not counted again.
- **Interfaces per build that differ in their methods:** none among the calls counted here.

## 3. Design

### Typing the receiver (PRs 2, 3, 4, 5, 10)
- **Package variables (2).** `extract_go_package_vars` skips written types in `var ( .. )` on purpose since #1233. That condition goes.
- **Outside imports (3).** `import_may_bind` refuses a package variable when an import of the file might carry the same name. Go rejects such a program ("already declared through import of package"). So a plain import from outside the repository no longer refuses, if three things are proved: the package is read completely, the receiver is not a local, and the chosen declaration covers every build of the caller. Dot imports, `import "C"` and damaged import facts still refuse.
- **Collections (4).** `range_value_owner` (`src/call_graph/go/assertion_range.rs`) already reads the element type of slices, arrays and maps for assertions on the range variable, and proves the declaration. Ordinary calls use the same projection; `xs[i]`, `x := xs[i]` and `x, ok := m[k]` are added. The collection is resolved at its operand; the element type is read in the file and scope where it was written. New module: `src/call_graph/go/collection_receiver.rs`.
  *Undecided:* the first range variable, `for _, v = range xs` into an existing variable (it keeps its declared type), channels, iterator functions, type parameters, named and generic collections, pointers to arrays, variadic parameters, and concrete or pointer elements. Concrete elements need their own rule, because a map element is not addressable.
- **Field through an embed (5).** `go_walk_written_fields` (`src/resolution/go/receiver_base.rs`) stops when the struct does not write the field itself. The new module `src/resolution/go/promoted_field.rs` searches the embeds level by level, as Go does, and answers only if exactly one struct on the shallowest level has the name.
  *Undecided:* two candidates on one level; a method of that name, or an embed that cannot be read, on the same or a shallower level.
- **Variable of another package (10).** The selector of the same package refuses a declaration from another directory, and it keeps that rule. `q.V` gets its own: prove the import at the call, take the exported variable, prove that the declaration covers the caller's build across packages, and read its type in the file that declares it. New module: `src/call_graph/go/foreign_package_var.rs`.

### Reading an interface (PRs 1, 7, 9, 11)
`struct{}` (1) needs one arm in `src/type_providers/go/type_alias/canon.rs`, decided from the syntax tree (a struct type without fields, also with a comment inside the braces). A struct type with fields stays unread.

For the rest, `interface_signatures` (`src/resolution/go/owner_partition_s4.rs`) looks every embedded name up in the interface's own package. `read_operand_methods` (`src/resolution/go/asserted_operand.rs`) resolves `api.Namer` in the declaring file, but accepts one declaration only. New module `src/resolution/go/interface_methods.rs`:
- **Each requirement carries** its declaring package and type, its file, its canonical signature and the builds in which it holds. A private method is keyed by package and name.
- **Every embedded name is resolved by identity**, in this order: the declaring file and its imports, the package in that build, then the names built into Go. `error` is the built-in interface only when nothing nearer declares it. `type error interface{ Tag() }` is legal Go; the built-in method set would then admit a wrong type and drop the right one.
- **Several declarations (11):** the resolved methods must be the same, and the declarations along the whole embedding path must cover the caller's build. Then any of them answers.
- A binding, a signature or a build that is not proved leaves the interface unread.
- Its users: `interface_signatures`, `interface_has_method`, `interface_declares_method_any`, `go_concrete_receiver_route`, the selector supply, `method_results.rs`, and the test twin `satisfiers/reference.rs`.

**The standard-library table (9).** 19 entries, all that the repositories embed in an interface except `testing.TB`, which has a private method:

| package | interfaces |
|---|---|
| `io` | `Reader`, `Writer`, `Closer`, `Seeker`, `ReadCloser`, `WriteCloser`, `ReadSeeker`, `ReaderFrom`, `ByteReader`, `ByteWriter`, `StringWriter` |
| `net/http` | `ResponseWriter`, `Flusher`, `Hijacker`, `CloseNotifier` |
| `fmt`, `image`, `io/fs`, `log/slog` | `Stringer`, `Image`, `DirEntry`, `Handler` |

- Three aliases go with it: `os.FileInfo`, `os.FileMode` and `os.DirEntry` are the types of the same name in `io/fs`.
- **Source:** generated from Go 1.26.2. All 19 are declared in files without a build line, so one entry holds for every platform. Their first versions are Go 1.0 to 1.21 (`slog.Handler`). Go's own API lists up to 1.26 show no method added later.
- **Supported:** Go 1.21 to 1.26. The generator checks each of these versions. vitess declares 1.27.3; that version was not checked and has to be added before vitess counts (8 calls).
- **Key:** the import path, proved to be the standard library. `h "net/http"` matches. A package of the repository with the clause `http` does not. Everything else stays unread.
- A struct that embeds one of the 19 supplies its methods. gin's `responseWriter` and hugo's `dirEntryMeta` need this.

**An unread interface keeps today's answer.** A name-based target would be wrong for this program: `w` holds `os.Stdin`, and the only `Close` in the repository belongs to a type that is no `W`.

```go
type W interface { io.Reader; Close() error }
type Decoy struct{}
func (Decoy) Close() error { panic("wrong") }
func f(w W) { w.Close() }                    // nothing: right
type H struct{ w W }
func (h *H) g() { h.w.Close() }              // possible: (Decoy).Close, wrong, today
```

The last line is the rule of #1207 for a field of the own receiver, on main now. It is no work of this plan, but #1217 should record it. A later fallback would need positive evidence for a candidate and must drop those that the readable part rules out.

### Struct that embeds an interface (PRs 6 and 8)
- **6:** the route `EmbeddedInterfaceDispatch` exists and is right for parameters. The own receiver and a field of it do not ask for it: `prove_receiver_base` ends in `receiver_base_method`, and `s.Wait()` on the own receiver ends in `UnknownName`.
- **8:** the route carries a bare name in the struct's package. It gets the full identity (package, clause, name), through dispatch, the interface manifest and the typing of method results. Changing dispatch alone would leave `s.New().M()` untyped or wrong.

### Limits for all PRs
`src/call_graph.rs`, `src/resolution.rs` and `src/type_providers/go.rs` do not grow. Each PR raises both cache versions and updates `docs/architecture/call-resolution.md`. PRs built in parallel land one after the other, and the later one rebases these two things.

## 4. Alternatives, and why not
- **Start with gin's interface per build, as #1216 proposes.** Alone it completes 27 calls. The others also need PR 2 or 10.
- **Read the standard library from the installed Go.** The answer would depend on the machine.
- **Ignore the unread part of an interface and match the rest.** Tried on gin, caddy and hugo: 95 more calls and no wrong target there. But nothing proves it: a type with `Size()` alone would count as a `ResponseWriter`.
- **A possible target for every unread interface (#1217, case 1).** Rejected, see the program above.
- **One general type checker for Go expressions.** Too large to review in one piece, and each form here has a reader that exists already.
- **Aliases and embedded fields per build (rest of #1216), methods in test files (#1217, case 2).** No call or two calls. Recorded, not built.

## 5. The PRs, in order

Every test named "gains" must fail on main. Every "stays" test must hold on both builds. *Floor*: below it the PR stops and every missing call is explained. Sizes are estimates without tests. All can be built and tested in a cloud VM with small programs.

| PR | tests: gains | tests: stays | prediction | floor | lines, risk |
|---|---|---|---|---|---|
| **1** `struct{}` | `channel_of_empty_struct`, `map_to_empty_struct`, `empty_struct_with_comment`, `result_of_interface_with_empty_struct` | `struct_with_fields_unread`, `send_and_receive_channels_differ` | 355 calls (etcd 335, delve 18, caddy 2) | every missing call explained | 15, low |
| **2** grouped variables | `grouped_variable_dispatches` | `local_of_same_name_wins`, `two_types_in_two_builds`, `var_local_switched_off`, `package_not_fully_read` | etcd 143, vitess about 44 | every missing etcd call explained | 10, low |
| **3** outside imports | `result_of_method_on_package_variable_with_outside_import` | `dot_import_refuses`, `damaged_import_refuses`, `local_receiver_wins`, `declaration_misses_callers_build` | 236 | 180 | 30, low |
| **4** collections | `range_value`, `index`, `local_from_index`, `map_comma_ok`, `receiver_field_and_two_fields`, `map_with_interface_key_gives_the_value`, `later_local_type_of_that_name` | `range_assignment_into_existing_variable`, `redeclared_in_same_scope`, `inner_shadow`, `range_key`, `type_parameter`, `named_collection`, `variadic` | 549: range 269, index 157, local 123 | 440 in all, and 80 % of each form | 250, medium |
| **5** field through an embed | `pointer_embed_of_own_receiver`, `embed_of_parameter`, `embed_from_another_package` | `two_candidates`, `method_hides_field`, `unread_embed_on_same_level`, `shallower_field_wins` | 431 | 340 | 250, medium |
| **6** embedded interface, own receiver | `own_receiver_calls_it`, `field_of_own_receiver`, `struct_of_another_package_in_a_field` | `own_method_wins`, `two_embedded_interfaces_with_the_method` | 212 | 170 | 80, low to medium |
| **7** embeds by identity | `embed_of_another_package`, `embed_through_import_alias`, `signature_read_in_its_own_package`, `builtin_error` | `package_declares_its_own_error` (the program below), `error_declared_in_one_build_only`, `private_method_of_another_package`, `same_method_two_signatures`, `unresolved_embed` | 384 to 456 | 350 | 350, highest |
| **8** foreign embedded interface | `embedded_interface_of_another_package`, `call_on_its_method_result` (`s.New().M()`) | `same_interface_name_in_two_packages`, `unread_embed_on_same_level` | 373 | 300 | 150, medium |
| **9** standard library | `embeds_http_flusher`, `embeds_under_import_alias`, `struct_with_embedded_response_writer`, `two_spellings_of_file_info` | `type_without_the_standard_methods`, `repository_package_named_http`, `third_party_embed_unread`, `unread_interface_with_unrelated_namesake` | 234 to 503 | 230 | 300, half of it the table, medium |
| **10** variable of another package | `variable_of_another_package`, `behind_import_alias` | `local_named_like_the_import`, `two_types_in_two_builds`, `outside_package`, `type_read_in_the_declaring_file` | 194 | 150 | 120, low |
| **11** interface per build | `two_opposite_builds`, `embed_that_is_per_build` | `different_methods`, `build_not_covered`, `struct_in_one_build_interface_in_the_other` | gin 130 | 100 | 120, medium |

The test for a package's own `error` (PR 7):

```go
type error interface{ Tag() }
type I interface { error; Run() string }
type Good struct{}
func (Good) Tag() {}
func (Good) Run() string { return "good" }
type Decoy struct{}
func (Decoy) Error() string { return "decoy" }
func (Decoy) Run() string { return "decoy" }
func call(x I) string { return x.Run() }     // exactly (Good).Run; today: nothing
```

After PR 4 or 5, variadic parameters (22), further steps (80) and named collections (184) can follow as small PRs. Count again before planning more.

## 6. Gate for every PR

**Pins.** The merge base and the head, both binaries with their digests, Go 1.26.2, linux/amd64, and the repository commits of section 2.

**Seeds.** For each PR, a fixed list of calls: from the three repositories with the most predicted calls, the first 20 by the SHA-256 of `repository:file:start byte`. Up to two calls with more than five targets and two with more than 40 are added where there are any. The controller keeps the list, because a builder should not choose the seeds. Each list also gets, per repository, one call of a concrete method with the same name, which must not change.

**Runs, all before and after:**
1. *Edges:* every call of gin, caddy, zap, delve, go-redis, hugo, etcd and prometheus, and once vitess. Calls are matched by file and byte range. New certain targets are graded with go/types, concrete ones too. Calls with more than 40 targets are included.
2. *Walks:* a value trace from each seed. Compared are visited lines, call and return hops, sinks reached and their witnesses, boundary reasons, cuts, time and peak memory. One seed must cross the limit of five declaring types for returned values (`MAX_GO_INTERFACE_RETURN_TYPES`), if the PR changes such a call.
3. *Findings:* `review-diff` of the measurement kit on real Go diffs. The pinned population of 120 diffs has 40 Go diffs, all from apache-answer and miniflux. These two have 8 and 0 calls without a target, so they show only that nothing breaks. A second list is needed: per seed repository, the newest 20 commits before the pinned one that are no merge and touch a function with a changed call.

**Stop rules:**
- a wrong certain target;
- a lost right target or a lost valid witness without an explanation;
- a false finding;
- a cut by a budget that hides a sink reached before;
- fewer calls than the floor;
- a changed edge on a seed that nobody could grade. All other ungraded targets and unmatched calls are reported with their number.

**Caches and partial builds.** Tests: cold navigation; an incremental review with the caller cached, after an edit of the declaration in a sibling file (interface, embed, variable or collection field, whichever the PR reads); a package that is not fully read refuses. Both cache versions are raised. The existing fixtures for method results, assertions and `var_local` run, and Tier-A where the guide asks for it. Commands and exclusions go into the verification record of the PR.

**Who runs what:**

| cloud VM (4 cores, 15 GB, no repositories) | controller, locally |
|---|---|
| build, all tests of the table, the affected fixtures, cache and partial-build tests | edges, walks and findings (runs 1 to 3), one at a time |
| Tier-A matrix; the check of the standard-library table against each Go version | the grading with go/types, the seed lists and the second list of diffs |

A PR is not merged before the controller's part is done. The local copies of most repositories have no history, so the second list needs a fetch first. Whether vitess fits into 15 GB was not checked.

## 7. Question for the owner

**A constant table of 19 standard-library interfaces in prism?** Without it, about 500 calls stay without a target, most of them in hugo and gin. *Recommendation: yes, limited to these 19, with the version check above.*
