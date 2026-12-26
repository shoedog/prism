# Plan: Go calls on a value of a concrete type that get no target

Base: main fc1d30a1d. The numbers come from that commit plus "grouped package variables" (#1252, merged since as 0ff16e241).
Version 2. It folds the plan review; section 7 answers it point by point.

**Short answer.** In eight Go repositories, go/types names exactly one method of the repository for 55,436 recorded calls on a concrete type. Prism has a certain target for 44,283 of them (80 %). For 11,153 it has none: 5,480 in product code, 5,673 in tests. Five PRs remove the obstacle of about 2,260 product calls and 2,190 test calls. Most of the needed facts are already in prism: it reads the promoted methods for interfaces, and the collection elements for assertions, but not for ordinary calls.

Two findings are errors, not gaps. A call on the method's own receiver can get a **wrong certain** target (program A2; PR 1 fixes it). So can a promoted method when a nearer one comes from another package (program B7; PR 2a). Neither occurs among the graded calls of the eight repositories.

## 1. The problem, one program per form

All programs were run on the binary of main. `Other` is an unrelated type with a method of the same name.

**A. The method's own receiver, when a second package has a type of that name**

```go
// package a                                   // package b
type P struct{ base }                          type P struct{}
func (p *P) Get()  {}                          func (*P) Get()  {}
func (p *P) Own1() { p.Get() }                 func (*P) Solo() {}
func (p *P) Own2() { p.Solo() }                // base (package a) has Solo too
// A1  p.Get()  in Own1: two possible targets, a.P.Get and b.P.Get
// A2  p.Solo() in Own2: CERTAIN target b.P.Solo, wrong; right is a.base.Solo
```

**B. A method through an embed**

```go
type cmdable func(c Cmd) error                 // a defined function type
func (c cmdable) Ping() *Status { .. }
type Client struct{ *base; cmdable }
func b1(c *Client) { c.Ping() }                // nothing   (go-redis)
func b2(c *Client) { c.Ping().Err() }          // both calls nothing

type Helper struct{ *q.Dispenser }             // struct of another package
func b3(h Helper)       { h.Next() }           // nothing   (caddy)
func (h Helper) b4()    { h.Next() }           // nothing

type K struct{ *base }                         // struct of the same package
func b5(k *K)           { k.Same() }           // certain, right
func (s *S) b6()        { s.k.Same() }         // nothing: the same through a field

type Mid struct{ Leaf }                        // Leaf has M
type N struct{ Mid; q.Shallow }                // q.Shallow has M too, one level nearer
func b7(n N)            { n.M() }              // CERTAIN target Leaf.M, wrong; right is q.Shallow.M
```

**C. An element of a collection**

```go
func (s *S) c1() { for _, t := range s.ts { t.Run() } }          // nothing
func (s *S) c2() { s.ts[0].Run() }                               // nothing
func (s *S) c3() { t := s.ts[0]; t.Run() }                       // nothing
func (s *S) c4() { if t, ok := s.m["a"]; ok { t.Run() } }        // nothing
func c5(ss []*S) { for _, s := range ss { s.t.Run() } }          // nothing
```

**D. A local copied from a field**

```go
func (s *S) d0() { s.t.Run() }                 // certain, right
func (s *S) d1() { t := s.t; t.Run() }         // nothing
func d2(t *T)    { u := t; u.Run() }           // nothing
```

**E. Forms that are not in these PRs**

```go
//go:build !x   type Labels struct{ .. }   func (Labels) Hash() ..   // E1: one type per build,
//go:build x    type Labels []Label        func (Labels) Hash() ..   //     l.Hash(): nothing
func e2(g *G[int]) { g.Get() }                 // generic type: nothing
func e3()          { newT().Run(); T{}.Run() } // direct on a result or a literal: nothing
func (s *S) e4()   { s.in.e.Pos() }            // e is a field promoted from an embed: no certain target
```

"Nothing" becomes one possible target when only one type in the repository has a method of that name.

## 2. Numbers

### How it was measured
- Right targets come from go/types on linux/amd64, prism's answers from a dump of every call. Calls are matched by file and byte range.
- Repositories: gin d75fcd4c9, zap 5b81b37b8, caddy 77e9ce740, go-redis 1cfa927b8, delve de699e326, etcd 61d518f55, hugo a00b5c72a, prometheus 505095b64. vitess was not measured.
- The causes come from a simulation, not from guessing by syntax. A small go/ast program writes down how each receiver is supplied, unfolded through locals to its base, and every declared type, field, embed, method and result type. A script then types the receiver from these texts alone, as the planned rules would, notes every step that was needed, and looks the method up.
- **Check of the simulation:** it answers 53,953 of the 55,436 calls. 53,086 answers are exactly the target of go/types. 867 are the right one together with the variants of other builds. **None is wrong.** 1,261 calls without a certain target could not be read (565 product, 696 test) and count for no cause.

### Where main stands

| | certain | possible only | nothing |
|---|---:|---:|---:|
| product (27,538) | 22,058 | 2,141 | 3,339 |
| tests (27,898) | 22,225 | 1,075 | 4,598 |

No certain target on these calls is wrong. A2 and B7 are shown by programs. The possible answers carry 932 wrong targets.

A further 9,866 calls have no record at all. 9,765 of them are go-redis tests, in functions inside a package-level `var _ = Describe(..)`. This is a gap of the call collection, not of typing (question 1).

### Causes
*Alone*: only this step is missing. *In order*: what becomes answerable when the causes are removed from top to bottom. Product / test.

| | cause | alone | in order | where (product, in order) |
|---|---|---:|---:|---|
| 1 | own receiver, second type of that name | 215 / 9 | 215 / 9 | prometheus 186, hugo 23, etcd 5, caddy 1 |
| 2a | method through an embed | | 709 / 1,164 | caddy 408, go-redis 156, prometheus 70, hugo 59, etcd 16 |
| 2b | result of such a call | | 231 / 837 | go-redis 158, caddy 62, hugo 11 |
| 3 | element of a collection whose type is written where it is declared | | 854 / 134 | prometheus 361, etcd 150, delve 138, hugo 93, caddy 85, go-redis 19, gin 4, zap 4 |
| 3+ | the same, type from an initializer, a variadic parameter or a result | | 207 / 667 | delve 46, etcd 60, prometheus 55 |
| 4 | local from a field, or a copy | 255 / 49 | 291 / 74 | delve 120, hugo 90, prometheus 45, etcd 25, go-redis 8, caddy 3 |
| | **sum of 1, 2a, 2b, 3 and 4 (alone)** | | **2,264 / 2,193** | |
| 5 | direct on a result or a literal | 76 / 563 | 76 / 585 | hugo 29, prometheus 21, etcd 11 |
| 6 | generic type | 388 / 203 | 401 / 204 | hugo 274, prometheus 81, delve 20, zap 14 |
| 7 | field through an embed | 327 / 8 | 428 / 29 | hugo 254, prometheus 86, etcd 64 |
| 8 | type or function declared once per build | 454 / 475 | 520 / 617 | prometheus 509 (package `labels`) |
| 9 | collection of a named type | 0 / 0 | 160 / 143 | prometheus 68, hugo 40, caddy 24 |
| 10 | conversion, `new(T)`, `&x` | 160 / 30 | 215 / 74 | etcd 139 |
| 11 | variable with a value, or of another package | 68 / 26 | 82 / 63 | go-redis 33, hugo 31 |
| 12 | collection from a call, range key, more than two fields | 87 / 54 | 268 / 108 | hugo 118, etcd 58, prometheus 52 |

The 291 / 74 of cause 4 need 3+ as well; without it 255 / 49 are sure, and the sum uses these.

Also not a gap for PR 1: 17 product calls (delve 16, prometheus 1) have several possible targets because the method is declared once per build on the same type. That answer is right and stays.

Not in the table: 223 / 254 calls whose form prism knows in general but does not answer here. Samples: types and methods in test files, a chain of a method result and a field (`x := a.clone(); x.buf.Write()`). They need a closer look before anyone plans for them.

### By prism's reason
- **ConcreteReceiverNoSelector** is cause 2a almost alone: 1,782 calls, of which about 1,700 are promoted methods.
- **ExternalReceiver** (1,522): the largest group is the per-build types of prometheus `labels`; then results of promoted methods (caddy, 79) and generic types.
- **MultiOwnerCollision** and "possible": the receiver has no type (causes 3, 4, 5, 7, 10).
- **UnknownName** (64): promoted methods on the own receiver.

### Typing a receiver has cost targets
1,753 calls get nothing although only one type in the repository has a method of that name; an untyped receiver would have given the right possible target. 1,250 of them are ConcreteReceiverNoSelector. PR 2a gives most of these a certain target. #1252 did it to 23 go-redis test calls: `*redis.Client` in a grouped variable is now typed, and `cmdable` hides the method (#1255, point 4). All 23 are in the prediction of PR 2a. The same could happen again with PRs 3 and 4: 471 calls (210 / 261) have the right possible target today and would get a type whose method cannot be proved. The rule in section 3 prevents that.

## 3. Design

**One rule for new receiver knowledge (PRs 3 and 4): it is tried on the whole resolution and published only with a proved target.** The receiver pass (`src/call_graph/go/receiver_update.rs`) first computes the call as it would write it without the new reader, with all receiver flags. It then resolves the call with the new type through the normal ladder. The new type is written only if the method is proved on it. Otherwise the baseline call is written, with its own outcome, also when that outcome is a refusal. The reader of method results does the first half already (`resolve_call_site_reported` on a baseline).
- Why the whole resolution: a type that is written but leads nowhere ends the ladder before the lookup by name, and a right possible target goes. Taking the type back afterwards can open that lookup for a call that refuses today, such as `mu.Lock()` on a parameter `*sync.Mutex`.
- Two tests go with every such PR: a right possible target that stays, and the refusal on `*sync.Mutex` that stays.

### PR 1, own receiver
`p.Get()` on the own receiver ends in `owner_lookup(owner, name)`, which knows types by bare name only. The Go arm gets its own lookup, in the new module `src/resolution/go/own_receiver.rs`. The shared tables and `owner_lookup` stay as they are, because other rungs read them.
- The binding must be proved to be the receiver (`GoSiteBinding::Local("receiver", _)`). The identity (directory, package clause, name) comes from the enclosing method's own entry in `go_method_declarations`.
- One declaration of the method on this identity: certain. Several, one per build: all of them, possible, as today.
- No declaration: today's promoted target stays if no second Go type has this bare name (303 of the 305 certain ones), or if the promotion snapshot gives the same function for this identity (the other 2). Else `UnknownName`, never the method of the namesake.
- *Unchanged:* a local that hides the receiver's name, receivers with type arguments, files whose bindings are not read.

Why nothing right is lost: a call on the method's receiver can only reach a method of that type or of what it embeds. In all 224 measured calls exactly one of today's possible targets lies in the receiver's package, and it is the right one. None of these calls or targets stands under a build line.

### PR 2a, promoted methods
The promotion snapshot (`src/resolution/go/promoted_snapshot.rs`) has two indexes. `owners` serves calls. `interface_owners` serves interface satisfaction and already holds methods of defined function types and of structs of other packages. Shown by programs: `i.Ping()` through an interface finds `(cmdable).Ping` through `Client`, and `Next` through `Helper` in the other package.

The ordinary call never asks it. `go_embedded_selector_supply` (`src/resolution/go/selector_supply.rs`) skips an embedded type that is no struct and every embed written with a package name. It then either finds nothing, or finds a deeper local method and reports it as certain (B7). A lookup only for the "nothing" case would leave B7 wrong.

So there is **one decision, by identity, before any older promoted edge is accepted**, after the checks for an own method and an own field. New module `src/resolution/go/promoted_route.rs`:

| what the snapshot proves | answer |
|---|---|
| one supplier on the shallowest level | that function, certain; it replaces a deeper older target |
| the same function as the older edge | the edge stays |
| a field, two suppliers, or an embed that cannot be read, on that level or above | no certain target |
| conflict, method per build, broken entry | no certain target; counted apart from "no such method" |
| no such method, everything read | no target |

- **Two embeds that lead to the same function by two paths on one level** are two suppliers: Go rejects the call.
- **Exported names only across packages.** A private `m` of another package is invisible, but the snapshot compares names as text and would choose it over the right, deeper local `m`. None of the 709 / 1,164 predicted calls needs a private name of another package; 35 product calls use a private name inside one package, and these stay in scope.
- **Builds and completeness:** `paths_cover_caller` for every path, every package on it read completely and without a parse error, and the access check that `read_method` makes.
- **Pointer methods:** the snapshot's `value_method_set` tells whether the method needs an addressable value. Three separate tests: a value with an embedded pointer, an addressable value with an embedded value, a value that is not addressable.
- The decision carries the chosen function and its evidence. Its users are the resolver, the own receiver, a field of the own receiver (`prove_receiver_base` refuses every promoted method today) and the interface manifest of `nav` (`src/navigation/queries.rs`), which has its own copy of this match and must agree.
- This is the repair that #1255 (point 4) asks for: `*redis.Client` with `cmdable`, and variables of an anonymous struct that embeds something (4 calls in vitess). The second has no type name, so the snapshot has no entry; it needs an entry per variable. If that costs more than 40 lines, it stays in #1255.

For a wrong deeper target there is a test and no further design: none of the graded calls has one.

### PR 2b, results of promoted methods
`c.Ping().Err()` and `d := h.NewFromNextSegment(); d.Next()`. The reader of method results (`src/call_graph/go/method_results.rs`) takes the function that the decision of 2a selected and reads its result type in its own file. 143 / 703 of the 231 / 837 calls then end at an ordinary method, 88 / 134 at a promoted one (`(*IntCmd).Err` comes from the embedded `baseCmd`).

*Undecided in both:* embedded generic types (6 product calls), a method per build, embedded interfaces (PRs 6 and 8 of the interface plan).

### PR 3, elements
`range_value_owner` (`src/call_graph/go/assertion_range.rs`) reads the element type of a written slice, array or map, on a local, a parameter or a field path of at most two fields. It serves assertions only and accepts plain and qualified names, so `[]*T` has to be added. There must be **one projector**, `src/call_graph/go/collection_receiver.rs`. It returns the element type with the file it is written in, the place of the binding and whether it is a pointer.

**First cut:** the collection's type is written as slice, array or map, on a parameter, a `var x T` or a field path of at most two fields.

| base of the collection | product / test |
|---|---:|
| **first cut: written type** | **854 / 134** |
| local with an initializer (`xs := []T{..}`, `make`) | 73 / 86 |
| result of a function or method, also with fields after it | 106 / 579 |
| variadic parameter | 28 / 2 |

Inside the first cut: range 367 / 36, index 151 / 26, local from an index 116 / 6; with a further field or call after the element 220 / 66 (`for _, s := range ss { s.t.Run() }`). 8 / 8 calls need PR 2a too. Results are the next cut: 310 of the 579 test calls are one etcd form, `clus := NewCluster(..); clus.Members[0].Stop()`. A package variable with an initializer (zap's `_levelToColor`) is not in the table; it counts under cause 11.

- **Values that are not addressable:** `m[k].Run()` with a pointer method on a map of values does not compile, so an accepted program needs no rule for a method declared on `T` itself. For a promoted method the pointer shape goes into the decision of 2a. Tests: a slice of values with a pointer method, a map of pointers, a map of values with a value method.
- *Undecided:* named collections (cause 9), collections from a call, range keys, channels, type parameters, elements of a generic type or of a type declared per build.

**One PR with PR 4 of the interface plan, or two? One.** Whether the element is an interface or a concrete type is known only after the projection. Two PRs would build the same reader, binding rules and cache tests, and the first would need code and tests to refuse concrete elements that the second removes again. Together: 549 calls to interfaces and 854 / 134 to concrete methods, about 330 lines instead of 250 and 120, with two prediction lists and two floors. If the interface PR is already being built when this is decided, it goes first and this one extends it.

### PR 4, a local from a field
`t := s.t` and `u := t`. The declaration of the local is known (`receiver_binding`, `go_declared_local`), and the field reader exists (`go_walk_written_fields`, `field_owner`). What is missing is the step from the declaration to its right side. New module `src/call_graph/go/field_local.rs`: read the right side **at the place of the declaration**, not at the call, because a name in it can mean something else there.
- A local declared with `:=` or `var x = ..` keeps its type for life, so later assignments do not matter.
- At most two fields and four copies. Published by the rule above, only with a proved target.
- *Undecided:* the second value of `x, ok := ..` other than a map element, a name declared again with `:=` in the same scope without proof that it is the same variable.
- Interface-typed fields profit too. The 320 calls of the form `x := a.b` in the "left over" list of the interface plan are not counted here.

### What comes after, and why not now
- **Generic types (401 / 204).** The own receiver of a generic type works today. A parameter, field or local `G[int]` fails because the type arguments are part of the name. Methods of generic types cannot be specialised, so dropping the arguments is right for the method lookup. It is wrong for result types that mention a type parameter. Next candidate after PR 4.
- **Types per build (520 / 617).** Prism already answers a *function* declared once per build with all variants as possible targets (`build_alternative`). The same answer is right for methods. It yields possible, never certain targets, and only in prometheus.
- **Direct on a result or a literal (76 / 585).** Small, but nearly only tests.
- **Field through an embed (428 / 29)** is PR 5 of the interface plan. That PR should count its concrete calls as well.

Limits: `src/resolution.rs`, `src/call_graph.rs` and `src/type_providers/go.rs` do not grow. Each PR raises both cache versions and updates `docs/architecture/call-resolution.md`.

## 4. Alternatives, and why not
- **Give back the possible target by name when a typed receiver finds no method.** One line, and 1,753 calls would get the right one. But the type is known and does not have the method as far as prism can read, so the only namesake may belong to a type that has nothing to do with it (`*bytes.Buffer` embedded, `String` called, one `String` in the repository). The certain answers of PR 2a cover most of it.
- **Extend the walk in `selector_supply.rs` to other packages and function types.** A second implementation of what the snapshot already does, with its own mistakes in depth and visibility.
- **Ask the snapshot only when the walk finds nothing** (version 1). Leaves B7 wrong.
- **Order by yield: elements first.** PR 3 has the largest product gain, but it shares its reader with the interface plan. PR 1 is free now and removes a wrong certain target.
- **One general reader for all receiver expressions.** The simulation is one of about 200 lines, and tempting. In prism it would replace five readers with different proofs at once, and no reviewer could check that nothing is lost.
- **Read vendored or standard-library types.** They are not in the repository, and no target would be gained.

## 5. The PRs, in order

"Gains" tests must fail on main, "stays" tests must hold on both builds. *Floor*: below it the PR stops until every missing call is explained. Sizes are estimates without tests. All can be built and tested in a cloud VM with 4 cores and 15 GB with small programs; only the runs on repositories need the controller's machine.

PR 1 can start now. 2a builds on its lookup. 2b waits for 2a and for PR 3 of the interface plan, which changes the same result reader, and is predicted again on that base. #1251 (signatures with `struct{}`) and #1252 (grouped variables) must be in the base of 2a, because the snapshot needs readable signatures.

### PR 1: own receiver by identity
- **Files:** `src/resolution/go/own_receiver.rs` (new), one call in `src/resolution.rs`.
- **Gains:** `one_of_two_packages` (A1), `promoted_namesake_is_never_bound` (A2: `a.base.Solo` or nothing), `function_field_with_a_namesake`, `external_test_package`, `rust_type_of_the_same_name`.
- **Stays:** `method_per_build`, `promoted_without_a_namesake`, `local_hides_the_receiver`, `generic_receiver`.
- **Prediction:** 215 product and 9 test calls go from possible to certain (prometheus 186 / 9, hugo 23, etcd 5, caddy 1); 383 wrong possible targets disappear (prometheus 354, hugo 23, etcd 5, caddy 1). gin, zap, go-redis and delve do not change.
- **Floor / stop:** all 224, a missing one explained; any lost right target, the 305 certain promotions included.
- **Size, risk:** 80 lines, low.

### PR 2a: promoted methods, one decision
- **Files:** `src/resolution/go/promoted_route.rs` (new), `concrete_receiver.rs`, `receiver_base.rs`, `own_receiver.rs`, `src/navigation/queries.rs`.
- **Gains:** `embedded_function_type`, `embedded_struct_of_another_package`, `own_receiver_promoted_from_another_package`, `field_of_own_receiver_promoted`, `two_levels_across_packages`, `grouped_variable_of_a_client` (#1255), `shallower_foreign_method_wins` (B7), `shallower_foreign_function_field`, `unread_embed_above_a_local_method` (`bytes.Buffer` and `String`), `namesakes_that_both_promote`.
- **Stays:** `two_paths_to_one_function_on_one_level`, `two_embeds_on_one_level`, `private_method_of_another_package`, `own_method_wins`, `embedded_interface_unchanged`, `promoted_method_per_build`, `package_not_fully_read`, the three pointer cases, `manifest_agrees_with_resolver`.
- **First step:** the snapshot entries of `Helper` and `Client` are dumped on caddy and go-redis. Until then the prediction rests on small programs and the simulation.
- **Prediction:** 709 product (caddy 408, go-redis 156, prometheus 70, hugo 59, etcd 16) and 1,164 test calls (go-redis 1,106, prometheus 48, hugo 10). The 23 go-redis calls of #1255 are among them.
- **Floor / stop:** set per repository after the first step, not below 600 product; a wrong certain target; a lost right target.
- **Size, risk:** 220 lines, medium.

### PR 2b: results of promoted methods
- **Files:** `src/call_graph/go/method_results.rs`.
- **Gains:** `result_of_a_promoted_call`, `local_from_a_promoted_call`, `promoted_method_on_the_result`.
- **Stays:** `result_type_read_in_its_own_file`, `ambiguous_promotion_has_no_result`, `result_per_build`.
- **Prediction:** 231 product (go-redis 158, caddy 62, hugo 11) and 837 test calls (go-redis 833), counted again on its base.
- **Floor / stop:** 80 % of the new count; a wrong certain target.
- **Watch:** with 2a, go-redis gets about 2,250 new edges, 1,300 of them into `cmdable`. Time, memory and cut walks are compared, and walk changes are reported apart from edges.
- **Size, risk:** 80 lines, medium.

### PR 3: elements of written collections (one PR with PR 4 of the interface plan)
- **Files:** `src/call_graph/go/collection_receiver.rs`, `assertion_range.rs`, `receiver_update.rs`.
- **Gains, on top of the interface tests:** `range_over_field`, `range_over_parameter`, `index`, `local_from_index`, `map_comma_ok`, `pointer_elements`, `value_elements_with_pointer_method`, `map_of_values_with_value_method`, `field_of_an_element`, `element_type_of_another_package`.
- **Stays:** `named_collection`, `range_key`, `type_parameter`, `inner_shadow`, `range_into_existing_variable`, `right_possible_target_of_a_generic_element`, `mutex_parameter_still_refuses`, `initializer_not_read`, `variadic_not_read`.
- **Prediction:** concrete 854 / 134; interfaces 549 as in that plan.
- **Floor / stop:** 680 product and 80 % of each form; 440 interface calls; a right possible target lost.
- **Size, risk:** 330 lines, medium.

### PR 4: local from a field or a copy
- **Files:** `src/call_graph/go/field_local.rs` (new), `receiver_index.rs` (one call).
- **Gains:** `local_from_field`, `local_from_two_fields`, `copy_of_parameter`, `local_from_field_of_an_element`, `closure_uses_the_local`.
- **Stays:** `right_side_name_shadowed_later`, `redeclared_in_same_scope`, `field_of_outside_type`, `local_of_interface_field_without_implementer`, `generic_field_keeps_possible_target`.
- **Prediction:** 255 product (delve 112, hugo 80, prometheus 30, etcd 24, go-redis 6, caddy 3) and 49 test calls; up to 291 / 74 once the other forms of PR 3 exist.
- **Floor / stop:** 200 product; a right possible target lost.
- **Size, risk:** 150 lines, medium.

### Measurement for each PR
Before and after, on the eight repositories, with the pinned commits above:
1. *Edges:* every changed call, new and lost certain and possible targets graded with go/types. Report separately: right possible targets that went away without a certain one. That number must be **0**.
2. *Walks:* a value trace from 20 changed calls in each of the three repositories with the most of them, chosen by the hash of file and position. Lost sinks, lost witnesses and cuts are explained one by one.
3. *Findings:* `review-diff` on real Go diffs, as in the interface plan.
4. The list of predicted calls (caller, right target, proof or reason of refusal) is compared with the calls that changed. Calls outside the list are read by hand.

**Caches and partial builds, for each PR:** the same answers without a cache, with a new one, from the CPG cache and from the navigation edge cache; after an edit of the supplying file while the caller stays cached; in a review where a competing file is missing. Both cache versions are raised from the actual parent.

After PR 4, count again before planning generic types.

## 6. Questions for the owner

1. **The 9,866 calls without a record** (functions inside a package-level `var _ = Describe(..)`, almost all go-redis tests) are more than all calls this plan covers. Should they get their own issue? *Recommendation: yes, but after these PRs. They are tests, and each call needs a caller that does not exist today.*
2. **Types declared once per build:** is a list of possible targets, one per build, the wanted answer for methods, as it is for functions? *Recommendation: yes, the same answer for both, after the generic types, because only prometheus gains.*

## 7. Answers to the review

1. **Build variants in PR 1's floor (wrong, must).** Accepted, and checked again: 215 / 9 calls have one candidate in the receiver's package, 17 have several (delve 16, prometheus 1) and stay possible. The number of removed wrong targets is corrected too: 383, not 452; the difference are build variants of the same type. *Difference in one point:* a promotion also stays without a snapshot proof when no second Go type has the bare name. That is 303 of the 305; there is no namesake that could be meant, and a snapshot refusal would lose a right target.
2. **A lookup only on a miss leaves wrong promotions (wrong, must).** Accepted: one decision before any older promoted edge (2a), program B7, tests for the method, the function field, the unread embed and the two paths. No extra design, as none of the graded calls has such a target.
3. **Private methods (wrong, must).** Accepted: exported names only across packages. Cost: 0 of the 709 / 1,164 and 0 of the 231 / 837 calls. Access, completeness, pointer shape and the separate reasons of refusal are in the design.
4. **Trial of the whole resolution (must).** Accepted as the rule for PRs 3 and 4, with both tests. PRs 1, 2a and 2b do not type new receivers, except that 2b writes a result type; the baseline check of the result reader covers that.
5. **Split at the dispatch boundary (must).** Accepted; 709 / 1,164, 231 / 837 and the 23 go-redis calls were recounted and match. Floors per repository are set after the snapshot entries are dumped.
6. **Shared entry points and order (must).** Accepted: order in section 5, the manifest among the users of the decision, cache and partial tests for each PR. *Difference:* instead of the interface PR first and the concrete one after it, this plan recommends one PR for the projector, because the first would need code to refuse what the second admits.
7. **Defer the low-yield collection forms (can).** Accepted: the first cut is written types, 854 / 134; the others are counted in section 3.
8. **The simulation cannot certify "two paths on one level".** Right: it visits each type once. That case rests on the test, not on the numbers.
