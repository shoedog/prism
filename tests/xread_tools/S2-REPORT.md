# S2 — C++ declaration and value adapter

**Status.** Fold 4b implements decision 20 for reference init-captures on `fix/818-x-read-s2` at `6cbea1844edd5e5e6e6203ed4186f66429d58988`. Fold 4 native reproduced the signed alias golden and failed owner-trace equality. The corrected owner projection and native RED/GREEN gate are ready. S2 admission and the full workspace suite remain pending. [Fold 4b](#fold-4b) · [Controller commands](#fold-4b-controller-commands)

## Fold 3 evidence repair, round 1 of 2

The original controller counts are googletest 49/640, leveldb 22/640 and leveldb_hpp_only 31/640 refused, with zero observed errors. The worker cross-checked both refusal extracts. All 102 distinct certificate IDs across 19 lane/file pairs have active original-byte mapping, empty labels and an invalid observation. Each extract's `sample_id` is the original campaign lock SHA-256, `befe599cde15c18522f358daca7eca7a4103b2e8a9643f791d930a49f82a7455`. The file-level constant diagnostic and the selected token's evidence are separate fields.

**Compiler evidence.** Apple clang 21.0.0's synthetic JSON dump puts the range of `a::b::x` on a `DeclRefExpr` referencing the terminal variable. For `::std::x` the range begins at the leading punctuation. The matching libclang AST annotates each namespace component with a token-local `NamespaceRef` referencing `Namespace`. A using-directive's terminal namespace has the same cursor pair. The supplement therefore also requires the next non-comment clang token to be original `::` punctuation. The label is `NONVAR|other-name`, which policy v3 already judges `must-not-define`. Each label records the namespace cursor evidence and the operator's byte interval.

The qualifier proof covers nested, globally qualified and template-argument spellings. The locked frame still intersects that evidence with its original geometry. In the probed `a::b::x` expression only the first component is mapped. In the probed `::std::x`, `std` is interior and unmapped. A type alias with a non-type template argument, `using U = Wrap<a::b::x>;`, exposes a mapped `a` and passes the actual certificate lookup. The tests exercise interior bytes independently at the token-oracle boundary. Class, enum, alias-type and dependent type references keep their prior clang type evidence. A macro argument can carry the namespace cursor pair and still be excluded by its macro extent.

**Local verification.** With the pre-change truth in this checkout's environment, seven exact-token assertions and the same-ID diagnostic failed, and 20 controls passed. With the repair, the following selection passed **122 tests, zero skips**. A separate byte comparison of canonical JSON matched all mapped spans and every pre-existing label on the synthetic C (11 labels), C++ (69) and Java (6) inputs. The mapped C++ frame gained two namespace labels in that comparison. The worker ran no corpus or native product gates. The full workspace suite remains pending before merge to main.

```bash
XREAD_S0E_JAVA=/private/tmp/xread-s0e/truth_java python3 -B -m pytest -q \
  tests/xread_tools/{test_s2_namespace,test_s1a_fold3,test_s0e,test_s2}.py
```

**Controller handoff.** Run from this checkout. Both commands use the existing native population. They write fresh outputs under `/private/tmp/xread-s2/native/repair-round1/`.

```bash
S2_ATTEMPT=native bash tests/xread_tools/s2/controller.sh repair-relabel &&
  S2_ATTEMPT=native bash tests/xread_tools/s2/controller.sh repair-certify
```

The first command checks the original canonical lock digest, frame, coverage, exact refused ID set, selected stratum, eligibility and occurrence metadata. It uses ordinary geometry and policy observation on just those removals. Inspect `refusals.json` for 102 individually repaired IDs with exact token evidence. A remaining refusal, error or unexpected label leaves the command unsuccessful. The diagnostic shares file inspections through the new oracle cache.

The second command reconstructs the lock with the repaired authority and oracle identity, using seed 818 and the same population. `custody` pins the new envelope and `check-samples` compares it to the original **S2** draw. Population, eligibility, strata, bounds and selected IDs must match. `refresh` must reproduce the existing labellability file byte for byte. Ordinary `certify` verifies the baseline binding, rules, authority, frame, coverage, draw and oracle identity, and evaluates every required gain and selected removal. Prior-identity cache entries cannot supply these observations. New-identity entries from the diagnostic can be reused where cacheable. Only an accepted full certificate proceeds to `distribute`, which binds the per-lane files to the full certificate and population hashes.

Stop on equality drift or an unmet gate. Keep the original and round-1 artifacts. A valid policy error invokes the S1a full-family escalation rule. A remaining refusal earns zero successes and leaves at most one evidence-repair round.

## Product changes

| File | Responsibility | Weighted change |
|---|---|---:|
| `src/ast/def_sites/cpp.rs` | Identifies the declaration containing each original contribution and walks its binding or value context. Preserves original owner, route and multiplicity on retained spans. | +441 |
| `src/ast/def_sites/mod.rs` | Dispatches on the actual parser language. A forced-C++ header enters S2. Native C headers continue through S1a. | +3 |
| `src/ast/def_sites/legacy.rs` | Exposes each emitting capture and its original span batch to the C++ adapter before sorting. | +14 |
| `src/ast/def_sites/values.rs` | Shares the S1a opaque/evaluation predicates and enclosing-call lookup. | +4 |
| `src/cpg_cache.rs` | Bumps CPG format to 192 and records the semantic change. | +0.5 |
| `alias_occurrence/{mod,c_family}.rs` | Documents the remaining initializer-read refusals. | 0 |

Before Fold 4, net production growth was **462.5 weighted lines of the 500 budget**, including the cache history, test-module declaration and documentation in those files. The cache file already exceeded 1,000 weighted lines and now measures 1,545. Its change belongs beside the existing version history and pinned assertion. The new adapter and its test module each fit the 600-line target. Pre-fold Rust sizes are in `/private/tmp/xread-s2/sizes.txt`. The three codec assertions and the cache pin expect 192. S1m reserves 191. The controller reconciles the histories at integration.

The adapter uses the original contribution’s byte interval to find its nearest declaration. It follows grammar fields through references, pointers, arrays, function declarators and attributes. Initializer lists, casts, qualified/template names, placement new, constructor/call arguments and fold operands use the ordinary value rule. Reference-binding initializers follow decision 20. A nested declaration starts another carrier. Assignment targets, updates and deferred evaluation retain their represented contributions. Fold 2b removes initializer-walk contributions for capture reads, lambda formals and the nested non-definitions enumerated below. Recognized macros, including poisoned entries, remain opaque. A future C++ purity policy would enter at `cpp::deferred` and its macro predicate. The adapter reads presence only. It consumes no C-only purity certificate.

For the grammar’s function-declarator shape, an explicit parameter type keyword is positive prototype evidence. A bare parameter-sized name requires a positive value declaration immediately in scope to identify the direct-init operand. General ambiguity stays with #833. A missing type lookup cannot justify a builtin. The pointer-to-member case `int C::*pm` uses the grammar’s explicit pointer declarator. No type evaluator, compile database, Use recovery or exact-call destination logic was added.

Structured-binding overlaps retain the full pinned carrier, including `[a, b] = h.get()`. The original ten C++ adapter tests cover the imported F6 targets, array binding and later element Use, direct/default initialization, macro/evaluation opacity, capture/local writes, damaged syntax, attributed names, prototypes and owner bounds. The F6 comparison checks all represented contributions inside each target on both routes, plus structural protection of its named parts. The original six source hashes and the extra array PIN are in `s2/additions.json`. C-style casts need a special case because the pinned grammar parses `(int &)c = o` with the assignment inside the cast. The retained operand ends at `c`.

## Evidence and remaining gates

The test-only 71-row control and the initial witnesses were saved before the product edit in `/private/tmp/xread-s2/tests-first.tar`. All 71 assigned root positions fail the post-fix predicate on the immutable pre-S2 span observations. The exact ID set matches Appendix A. Before fold 2, a separate Python projection used the pinned tree-sitter-cpp 0.23.4 grammar, frozen root/owner spans, and the S0 policy verifier. It matched all 71 assigned obligations, 12 future C++ RED controls, 94 PIN identities and 29 GREEN policy outcomes. The projection does not execute the Rust collector. The controller subsequently ran the native base and candidate position checks on both routes.

Four GREEN read positions lose an overlapping wide initializer carrier while remaining reads under their frozen policy. These are `cpp/m077_file_scope_init@44`, `cpp/p18_attributed_declarator@92`, `cpp/s02_scope@933` and `cpp/w27_fold_expression@60`. The first retains the separate `arr[]` on `arr[2]`. The attributed gain removes the obsolete wide `n[]`. G1 checks GREEN policy and exact PIN multiplicity as specified. The pinned callees are `cpp/p33_call_shaped_targets@206` and `cpp/w35_reference_returning_call_target@79`. Both dereference arithmetic PINs at `cpp/t04_writes@1050` and `@1194`, the capture store at `cpp/t08_scope@512` and the split read/binding expectations at `cpp/w31_reference_to_array@51/@43` retain their assigned statuses.

Before decision 20 the Rust staged verifier required 71 prospective outcomes. The durable completion list still records only S1a. Before S1m integration the expected historical RED allocation is 76 closed by S1a, 71 required by S2 and 102 future. S1m owns two of those 102. Original policy, allocation, frozen positions and historical edge goldens retain their provenance. C/Java and other-language byte parity remains a native gate. Local affected Python selection finished with **209 passed, 1 skipped**. The skip requires the G27 native span probe. Rustfmt checked the changed Rust files. Shell syntax and whitespace checks passed. The controller built both releases and the drivers. The full Python selection, Tier-A matrix and full workspace suite remain pending.

**Alias and prune inventory.** The C++ alias regression requires the actual Use in `bar(u)`, no extracted `u` def there, and true binding/store dispositions for the reference. Existing marked C++ alias cases stay asserted. The 112-row `pre-s2.jsonl` copies the exact S1a golden (SHA-256 `1cba8560c2391c635345c336e6c0c010eba7b20ef40285caec33400da421af47`), and the S1a attribution test reads that artifact. The native base reproduced these bytes. The pre-fold golden was the controller's candidate, SHA-256 `fc7511c5122a558cb21578478dab34bed8abfa6a776467691a938811f95ee53a`. The S1a test reads its historical pair. The current regression checks the pre-S2 and Fold 4 hashes, every signed entry with its multiplicity, and the removed source bytes. The native comparison and per-entry decisions appear in the [fold 1 attribution](#fold-1-alias-attribution).

The checked-out prune matrix has **376 keyed obligations**. Source inspection against fixture and inline marker text found 353 marked origins with declaration/parameter evidence, 16 with an assignment target and seven in native C headers. The per-key list is `/private/tmp/xread-s2/prune-source.json`. All 376 obligations remain enforced, including failure on a missing baseline pair. The diagnostic records owner sets and actual before/after-prune def and Use bytes on each revision. The controller's two native captures agree on the geometry and verdict of all 376 rows.

**S1a carry.** Decision 19 controls W015, W015B and S066 against original main history and the closed S1a C outputs. W015’s known wrong Exact remains #839. The completed C base check includes all 55 Fold 6 edge-multiset digests plus fresh base/candidate byte comparison. Diagnostic workflows preserve the Fold 7 Java helper setting and its existing refusals. Java receives no S2 oracle credit. The S1a closeout also carries uninitialized attributed declarations, read retention under updates, changed-row-only owner certification and comparator-skip test coverage. These receive no new closure here.

## Controller run

**The fold 1 alias-diff and ordinary alias rerun completed. Current reruns are in the fold 2b section.** The sequence below also documents the earlier campaign stages. Run from `~/code/prism-818-s2`. The executable commands, including the exact Cargo flags and guard sizes, are in `s2/controller.sh`. Each stage runs its children serially. Supply a separate clean Git worktree at `/private/tmp/xread-s2/base` on the exact SHA above. The script performs no Git writes. It adds only the two integration-test files and, after building the clean base observers, the cfg(test) prune diagnostic to that disposable worktree. The base and candidate builds have separate target directories. Each population stage and every CPython process gets memguard 14, all other native stages get 8. Preserve a failed attempt’s files. Use a fresh `S2_ATTEMPT` name for another campaign.

```bash
cd "$HOME/code/prism-818-s2"
R=/private/tmp/xread-s2/native
mkdir -p "$R/logs"
s2() { bash tests/xread_tools/s2/controller.sh "$@" >"$R/logs/$1${2:+-$2}.stdout" 2>"$R/logs/$1${2:+-$2}.stderr"; }
s2 custody
s2 fmt
s2 red
s2 build-base
s2 build
s2 drivers
s2 adapter
s2 positions
s2 alias-base
s2 alias-candidate
s2 alias-diff
s2 prune-base
s2 prune-candidate
s2 prune-diff
```

Inspect each result before advancing. The base RED test must compile and check all 67 current S2 IDs on both routes and report the complete set of 67 distinct historical query failures. Record the manual failure set separately. The pre-fold candidate recorded 10 adapter passes and 22 passed/3 explicitly ignored in the positions module, including the all-71 test, both-route controls for 135 other C++ rows, 608 staged rows, 134 roots and 408 owners. The base alias capture must reproduce all 112 files byte for byte. A candidate golden mismatch can still produce a capture. An incomplete capture or an earlier assertion failure yields no migration evidence. Inspect every changed row in `alias-attribution.json` and `prune-attribution.json`. Reconcile the checked-in receipt and keyed obligations from actual findings, then rerun the ordinary affected tests. Candidate changed-row counts are established by that comparison.

```bash
s2 alias
s2 prune
s2 lib
s2 ast
s2 lang_cpp
s2 navigation
s2 integration
s2 prism-review
s2 prism-mcp
s2 consumers
s2 parity
s2 supplemental
s2 capture-fixtures
lanes=(redis cpython leveldb leveldb_hpp_only googletest guava vitess_java cockroach_java excalidraw-ts excalidraw-js ripgrep caddy black)
for lane in "${lanes[@]}"; do s2 capture "$lane" || break; done
s2 trace
s2 population
s2 lock
s2 check-samples
s2 transition
```

Require every nonignored selected Rust test to pass, with positive execution counts. Use the fold 2b release-selector count below for `s2 lib`. The inherited workspace closeout used a different test population. The consumer matrix requires eight admitted rows and each named witness. Product-slice parity requires 14 fixture edge/call byte comparisons and five locked corpus comparisons using distinct observers. Supplemental gates exercise cache cold/full/partial hit, T073, and PIN/deletion/gain interventions in C, C++ and Java. In C, where S1a already removed the original synthetic RHS, the intervention deletes a real store and injects a def at a represented read.

Require exactly 134 fixture captures, 13 corpus captures and 147 candidate trace/observer matches. The S2 population starts at the actual S1a C output and accepts changes only on the C++ parser. The clean S2 base arm carries only the historical survey intervention and current explicit-census wiring in a scratch observer. Product-only builds contain no survey intervention. Lock all strata, seed 818, five inspection jobs, refusal counts and every contribution including unsampled records. Preserve the separately recorded custody digest.

The generic `check-samples` compares to `/private/tmp/xread-s1a/fold7/sample-lock.json` and its controller custody pin. It checks equality for repairs of a single population. S1a sampled C removals and S2 samples C++ removals, so a nonempty semantic transition necessarily changes those draws. Keep its actual outcome. The separate `transition` check recomputes both draws and compares every Fold 7 after-contribution with its S2 before-contribution, including geometry, owner, duplicate ordinal and independent eligibility. It checks C-only old changes and C++-only new changes. Inspect moved IDs and their provenance. An unexplained difference stops the campaign. The cross-slice diagnostic cannot grant a pass for strict equality. Later S2 repair rounds must use their own original S2 lock and strict equality.

```bash
s2 certify
s2 replay
s2 l2
for lane in "${lanes[@]}"; do s2 l3 "$lane" || break; done
s2 wrong-designs
s2 python
s2 tier
```

Require zero sampled errors, independently approved gains and complete certified/disclosed residual accounting. A selected refusal earns no success credit. Preserve all 147 lane certificates and paired replay ledgers. Before decision 20, L2 expected 134 fixtures, 335 edge rows (124 fixed), 52 span rows (25 fixed), nine issue effects (six fixed), 41 anchors (21 fixed), 32 frozen rows and zero hard errors. Verify the three C++ issue effects, all completed C results and the historical Java issue state. Check provisional diagnostics separately.

All 13 L3 lanes rerun their observers. `--reference-ledgers` points to the S2 replays. Require byte-identical exact-call destinations, owner placement including captures, cross-owner edges, and causal ledgers for every signed edge. Inspect C++ builtin-prune evidence, refusal and actual proxy identity. The Fold 4f v3 ledger tables use integer certificate indices. Both replay/disabled ledger and owner-sidecar digests, code, authority, semantic inputs, scope and new observations must bind before skipping duplicate comparisons. Whole-family scope files can include run paths and force both comparisons. Preserve fallback outputs and refusals. Forced-C++ `.h` and native C header selections have different census/parser identities.

Require all 14 wrong designs to fail on their intended behavior, the complete Python selection with production helper bindings, then an immediate release rebuild and a green Tier-A matrix. Use the native totals and named missing inputs in the closeout. Full workspace tests remain pending before merge to main. The controller integrates S1m first, reconciles v191/v192 and completion manifests, fetches main on the integration branch and reruns affected checks after integration. The original historical controls stay pinned. No commit, push or merge was performed for this handoff.

### Fold 4 controller commands

Historical run. The Fold 4 controller stopped at the owner comparison. Use the [Fold 4b commands](#fold-4b-controller-commands) for the current checkout.

Run from the candidate checkout in Bash. Use a fresh output directory for each attempt. The five new Rust tests have an isolated RED control under the Fold 4 scratch directory. Its production sources match the candidate except for the saved pre-fold adapter (SHA-256 `81b7173625b0f345f5033f426fe0b77e2ab9b06f8c9f762fbbeed7c3976f02e4`). Its older test module uses the pre-fold private function signature. Run the two RED commands individually and inspect the assertion failures. Expect four failing adapter tests and one failing W020 graph test.

```bash
cd "$HOME/code/prism-818-s2"
G="$HOME/prism-evidence/tools/memguard.sh"
D=/private/tmp/xread-s2/fold4
R="$D/controller"
mkdir "$R" && mkdir "$R/tmp"
export TMPDIR="$R/tmp" PYTHONDONTWRITEBYTECODE=1 CARGO_NET_OFFLINE=true
export XREAD_S0E_JAVA=/private/tmp/xread-s0e/truth_java
export CARGO_TARGET_DIR="$R/candidate-target" CARGO_PROFILE_RELEASE_BUILD_OVERRIDE_OPT_LEVEL=3
unset PRISM_BLESS_ALIAS_TWIN_DIFF XREAD_STAGING_COMPLETION
args=(-p prism --release --locked --offline --config 'profile.release.build-override.opt-level=3')
red=(--manifest-path "$D/red-source/Cargo.toml" --target-dir "$R/red-target")
"$G" 8 cargo test "${red[@]}" "${args[@]}" --lib xread_s2_reference_ -- --test-threads=1
"$G" 8 cargo test "${red[@]}" "${args[@]}" --lib cpp_reference_binding_preserves_w020_kill -- --test-threads=1
```

Run these gates serially. The expected native totals use the controller’s pre-fold release selectors plus four adapter tests and one graph regression.

```bash
"$G" 8 cargo fmt --all --check
"$G" 8 cargo test "${args[@]}" --lib xread_s2 -- --test-threads=1                  # 23 passed
"$G" 8 cargo test "${args[@]}" --test ast xread_positions_test -- --test-threads=1 # 22 passed, 3 ignored
"$G" 8 cargo test "${args[@]}" --lib alias_occurrence -- --test-threads=1           # 166 passed
"$G" 8 cargo test "${args[@]}" --lib cpp_prune -- --test-threads=1                  # 7 passed
"$G" 8 cargo test "${args[@]}" --lib                                               # 3956 passed, 17 ignored
"$G" 8 cargo test "${args[@]}" --test ast                                          # 614 passed, 6 ignored
"$G" 8 python3 -B -m pytest -q -p no:cacheprovider --basetemp="$R/pytest-s2" \
  tests/xread_tools/test_s2{,_namespace}.py                                        # 42 passed
"$G" 8 python3 -B -m pytest -q -p no:cacheprovider --basetemp="$R/pytest-locks" \
  tests/xread_tools/{test_s0b,test_s0b_fold,test_inventory_expectations,test_s0g,test_s1a_fold1}.py  # 94 passed
```

Compare fresh native output to the projected golden and the pre-S2 native control. The alias diagnostic must reproduce all 112 files and the projected owner trace. Expect 40 files different from pre-S2, with 124 signed members. The prune comparator must return 376 unchanged keys. The consumer matrix must admit all eight rows with its W020 graph witness executed.

```bash
T=tests/xread_tools
cp /private/tmp/xread-s2/native/{alias-base,prune-base}.jsonl "$R/"
PRISM_ALIAS_TWIN_DIFF_CAPTURE="$R/alias-candidate.jsonl" PRISM_XREAD_ALIAS_OWNERS="$R/alias-owners.jsonl" \
  "$G" 8 cargo test "${args[@]}" --lib the_alias_twin_receipt_diff_over_the_fixture_tree_matches_the_golden -- --test-threads=1
cmp "$R/alias-candidate.jsonl" tests/fixtures/alias_twin_receipt_diff/diff.jsonl
cmp "$R/alias-owners.jsonl" "$D/alias-owners.projected.jsonl"
"$G" 8 python3 "$T/s2/receipt_diff.py" "$R"
PRISM_XREAD_PRUNE_ROWS="$R/prune-candidate.jsonl" "$G" 8 cargo test "${args[@]}" --lib cpp_prune_matrix -- --test-threads=1
"$G" 8 python3 "$T/s2/prune_diff.py" "$R"
cmp "$R/prune-candidate.jsonl" "$R/prune-base.jsonl"
"$G" 8 python3 "$T/run_consumers.py" --checkout "$PWD" --out "$R/consumers"
```

Check W020 and W020B immediately through the release CLI and the ordinary L2 row verifier. This also checks for the fabricated def-originating edges on the designated main route. The full L2 command follows the fresh campaign capture, attribution and replay stages in the controller run above. Use Fold 4 captures and certificates throughout. The final L2 ledger must report 134 fixtures, 335 rows, 121 fixed edge rows, 52 span rows, nine issues and zero errors.

```bash
"$G" 8 cargo build "${args[@]}" --bin prism
mkdir "$R/w020"
cp tests/fixtures/dfg_xread/cpp/w20_reference_binding.cpp "$R/w020/"
PRISM_EDGES_BYTES=1 "$G" 8 "$CARGO_TARGET_DIR/release/prism" nav --no-cache dfg-stats --repo "$R/w020" --edges > "$R/w020.edges.jsonl"
PYTHONPATH="$T" "$G" 8 python3 - "$R" <<'PY'
import json, sys
from pathlib import Path
from fixture_root import fixture_root
from s2_controls import staging
from verify_rows import verify
root = Path(sys.argv[1])
edges = list(map(json.loads, (root/'w020.edges.jsonl').read_bytes().splitlines()))
source = (root/'w020/w20_reference_binding.cpp').read_text()
routes = staging()['rows']
wanted = {'W020': 'main', 'W020B': 'fixed'}
results = {}
for row in map(json.loads, (fixture_root()/'rows.jsonl').read_bytes().splitlines()):
    if row['id'] in wanted:
        assert routes[row['id']] == wanted[row['id']]
        results[row['id']] = verify(row, edges, source, routes[row['id']] == 'main')
assert results == {'W020': [], 'W020B': []}, results
print(results)
PY
# Once the new native campaign has produced its replay and evidence directories:
S2_ATTEMPT=fold4-native bash "$T/s2/controller.sh" l2
```

### Fold 4b controller commands

Run the following Bash block from the pinned checkout, or run its saved copy with `bash /private/tmp/xread-s2/fold4b/controller.sh`. It uses separate release targets for the saved fold 4 adapter with the new test and the edited checkout. Each invocation allocates a fresh receipt directory. Expect the RED assertion to show both exact capture spans missing and the candidate selection to pass. The previous controller logs supply the selector baselines. One new lib test accounts for both incremented totals.

```bash
set -euo pipefail
cd "$HOME/code/prism-818-s2"
test "$(git rev-parse HEAD)" = 6cbea1844edd5e5e6e6203ed4186f66429d58988
G="$HOME/prism-evidence/tools/memguard.sh"
D=/private/tmp/xread-s2/fold4b
R=$(mktemp -d "$D/controller.XXXXXX")
echo "Fold 4b receipts in $R"
mkdir "$R/tmp"
export TMPDIR="$R/tmp" PYTHONDONTWRITEBYTECODE=1 CARGO_NET_OFFLINE=true
export XREAD_S0E_JAVA=/private/tmp/xread-s0e/truth_java
export CARGO_TARGET_DIR="$R/candidate-target" CARGO_PROFILE_RELEASE_BUILD_OVERRIDE_OPT_LEVEL=3
unset PRISM_BLESS_ALIAS_TWIN_DIFF PRISM_ALIAS_TWIN_DIFF_CAPTURE PRISM_XREAD_ALIAS_OWNERS PRISM_XREAD_PRUNE_ROWS XREAD_STAGING_COMPLETION
T=tests/xread_tools
args=(-p prism --release --locked --offline --config 'profile.release.build-override.opt-level=3')
reg=ast::def_sites::cpp::tests::reference::xread_s2_reference_init_capture_keeps_name_and_initializer
red=(--manifest-path "$D/red-source/Cargo.toml" --target-dir "$R/red-target")
cmp src/ast/def_sites/cpp_reference_tests.rs "$D/red-source/src/ast/def_sites/cpp_reference_tests.rs"
printf '%s  %s\n' 2c18b3c54400db362777875d6e3f5f58c15d6d643f433be91fa1879188be37d7 "$D/red-source/src/ast/def_sites/cpp.rs" | shasum -a 256 -c -
if "$G" 8 cargo test "${red[@]}" "${args[@]}" --lib "$reg" -- --exact --test-threads=1 >"$R/red.out" 2>&1; then
    echo "Unexpected RED control pass" >&2
    exit 1
fi
grep -F "test $reg ... FAILED" "$R/red.out"
grep -F 'left: []' "$R/red.out"
grep -F 'right: [(2318, 2319, "r"), (2322, 2323, "x")]' "$R/red.out"
grep -F '0 passed; 1 failed; 0 ignored' "$R/red.out"

"$G" 8 cargo fmt --all --check
"$G" 8 cargo test "${args[@]}" --lib "$reg" -- --exact --test-threads=1             # 1 passed
"$G" 8 cargo test "${args[@]}" --lib xread_s2 -- --test-threads=1                  # 24 passed
"$G" 8 cargo test "${args[@]}" --test ast xread_positions_test -- --test-threads=1 # 22 passed, 3 ignored
"$G" 8 cargo test "${args[@]}" --lib alias_occurrence -- --test-threads=1           # 166 passed
"$G" 8 cargo test "${args[@]}" --lib cpp_prune -- --test-threads=1                  # 7 passed
"$G" 8 cargo test "${args[@]}" --lib                                               # 3957 passed, 17 ignored
"$G" 8 cargo test "${args[@]}" --test ast                                          # 614 passed, 6 ignored
"$G" 8 python3 -B -m pytest -q -p no:cacheprovider --basetemp="$R/pytest-s2" \
    "$T"/test_s2{,_namespace}.py                                                  # 42 passed
"$G" 8 python3 -B -m pytest -q -p no:cacheprovider --basetemp="$R/pytest-locks" \
    "$T"/{test_s0b,test_s0b_fold,test_inventory_expectations,test_s0g,test_s1a_fold1}.py # 94 passed

cp /private/tmp/xread-s2/native/{alias-base,prune-base}.jsonl "$R/"
PRISM_ALIAS_TWIN_DIFF_CAPTURE="$R/alias-candidate.jsonl" PRISM_XREAD_ALIAS_OWNERS="$R/alias-owners.jsonl" \
    "$G" 8 cargo test "${args[@]}" --lib the_alias_twin_receipt_diff_over_the_fixture_tree_matches_the_golden -- --test-threads=1 # 1 passed
cmp "$R/alias-candidate.jsonl" tests/fixtures/alias_twin_receipt_diff/diff.jsonl
cmp "$R/alias-owners.jsonl" "$D/alias-owners.projected.jsonl"                       # 209 files, 266 owners, 501 deltas
"$G" 8 python3 "$T/s2/receipt_diff.py" "$R"                                       # 112 base, 112 candidate, 40 changed
"$G" 8 python3 - "$R" <<'PY'
import hashlib, json, sys
from pathlib import Path
r = Path(sys.argv[1])
ledger = json.loads(Path('tests/xread_tools/s2_alias_attribution.json').read_bytes())
owners = (r/'alias-owners.jsonl').read_bytes()
assert hashlib.sha256(owners).hexdigest() == ledger['owners_sha256']
changes = json.loads((r/'alias-attribution.json').read_bytes())['changed']
signed = sum(e['multiplicity'] for f in changes for entries in f['fields'].values() for e in entries)
assert (len(changes), signed) == (40, 124), (len(changes), signed)
print(len(changes), 'changed files,', signed, 'signed members')
PY
PRISM_XREAD_PRUNE_ROWS="$R/prune-candidate.jsonl" "$G" 8 cargo test "${args[@]}" --lib cpp_prune_matrix -- --test-threads=1 # 1 passed
"$G" 8 python3 "$T/s2/prune_diff.py" "$R"                                         # 376 obligations, 0 changed
cmp "$R/prune-candidate.jsonl" "$R/prune-base.jsonl"
"$G" 8 python3 "$T/run_consumers.py" --checkout "$PWD" --out "$R/consumers"       # 8 PASS
```

The W020/W020B CLI check above uses the candidate target and the fresh `R`. After a fresh fold 4b campaign has produced its replay and evidence directories, run `S2_ATTEMPT=fold4b-native bash tests/xread_tools/s2/controller.sh l2` from this checkout. Expect 134 fixtures, 335 edge rows (121 fixed), 52 span rows (24 fixed), 41 anchors (20 fixed), nine issues (six fixed) and zero errors.

## Assigned positions

“Base RED” below means the locked root observation failed the expected predicate. “Matched” means the fold 2b source/grammar projection passed the S0 predicate for the containing owners. The controller saw each ID fail on the base under both routes. Its pre-fold candidate all-assigned-rows test checked the same 71 IDs under both routes and passed. The outcome column gives the current Fold 4 assignment. Four rows retain their historical RED and move to DEFERRED-818-REF.

| Exact ID | Expected S2 outcome | Archived base | Fold 2b projection | Pre-fold native |
|---|---|---|---|---|
| `cpp/m077_file_scope_init@21` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/p10_literal_raw_string@100` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/p15_self_reference_initializer@64` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/p18_attributed_declarator@71` | Gain exact declared name | RED | Matched | Passed both routes |
| `cpp/p20_template_argument@132` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/p25_by_reference_callee@115` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/p28_function_try_block@88` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/p29_direct_init@133` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/p29_direct_init@283` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/p29_direct_init@494` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/p30_lambda_forms@351` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/p30_lambda_forms@367` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/s01_expressions@1145` | DEFERRED-818-REF · keep main | RED | Matched | Passed both routes |
| `cpp/s01_expressions@1659` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/s01_expressions@1888` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/s01_expressions@2074-2085` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/s01_expressions@2091` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/s01_expressions@2139` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/s01_expressions@2363-2366` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/s01_expressions@2372` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/s01_expressions@2547-2556` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/s01_expressions@2557` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/s01_expressions@2747-2748` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/s01_expressions@2751` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/s01_expressions@334` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/s01_expressions@537` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/s01_expressions@541` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/s01_expressions@876` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/s01_expressions@881` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/s02_scope@534` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/s02_scope@715` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/t01_baseline@56` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/t02_scalar@1403` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/t02_scalar@1625` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/t02_scalar@288` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/t02_scalar@502` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/t02_scalar@68` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/t02_scalar@731` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/t02_scalar@953` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/t03_nonuse@197` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/t03_nonuse@333` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/t03_nonuse@65` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/t05_interactions@488` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/t05_interactions@56` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/t06_span@125-129` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/t06_span@58-65` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/t07_forms@268` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/t07_forms@482` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/t07_forms@57` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/t07_forms@789` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/t08_scope@103-104` | DEFERRED-818-REF · keep main | RED | Matched | Passed both routes |
| `cpp/t08_scope@184` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/t08_scope@691` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/t09_calls@125` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/t09_calls@381` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/t09_calls@664` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/t10_prune@56` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/w19_move_construct@167` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/w20_reference_binding@109` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/w20_reference_binding@62` | DEFERRED-818-REF · keep main | RED | Matched | Passed both routes |
| `cpp/w21_pointer_reference@61` | DEFERRED-818-REF · keep main | RED | Matched | Passed both routes |
| `cpp/w22_decltype_auto_reference@62` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/w23_later_declarator_twin@72` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/w24_for_init_twin@55` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/w25_placement_new@122` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/w25_placement_new@131` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/w26_member_designator@80` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/w27_fold_expression@45-62` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/w33_ctor_member_initializer@83` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/w37_operator_overload_operands@136` | Remove fabricated def | RED | Matched | Passed both routes |
| `cpp/w37_operator_overload_operands@140` | Remove fabricated def | RED | Matched | Passed both routes |

## Fold 2b ruling and controller rerun

The controller ruled that finding 1 was a SMELL. Freeze policy v3 and its independently labelled positions. The fold 2 projection had retained three required removals. Fold 2b removes all shields added for finding 1. The original nine fold 2 test functions remain. The probes compare the base and candidate span multisets, including byte ranges, paths and duplicates, on Manual and Query. The Query probes also compare observation with the ordinary extraction path.

| Member reached from the enclosing initializer | Legacy emission in the probe window | Fold 2b disposition and evidence |
|---|---|---|
| Lambda formal and body read | `[](int p) { return p; }` contributes `int,p` in the header and `return,p` in the body. | Remove all four. Frozen `cpp/p30_lambda_forms@351` is `NONVAR\|decl-internal`. The formal belongs to the call operator. The returned operand is a read. |
| Copy and reference capture | `[o]` and `[&o]` each contribute `o`. `[this]` and `[*this]` each contribute `this`. | Remove each enclosing contribution. `cpp/t08_scope@184` is `READ\|init-capture-operand`. Binding a reference writes nothing to the referent. Capturing the current object or its pointer writes no enclosing variable. |
| Initialized, default and pack capture | `[k=rhs]` and `[&k=rhs]` emit both names. Defaults `[=]`, `[&]` and pack `[args...]` have no internal spans. The pack also produces a wide outer initializer path. | Remove both names. The closure introduces `k`; the operand is a read or reference escape. `cpp/t08_scope@691` labels the RHS `READ\|init-capture-operand`. Remove the pack’s wide path and keep the declared lambda variable. The real nested store in `[k = (o = 1)]` keeps both original LHS contributions. |
| Later declarator | No internal span for `[o](int p)` in the second initializer. | Both routes stay empty. |
| Templates and constraints | Template header emits `class,T,int,N`. Constrained formals and clause emit `auto,x,requires,Good,T`. A requires-expression parameter emits `int,local`. | Remove the enclosing header contributions. These tokens name types, template or constraint parameters, keywords and unevaluated operands. Policy v3 covers type names, internal names and `UNEVAL\|uneval-operand\|requires:*`. A separate enclosing `sizeof` probe pins the existing S4 deferral. |
| Local class, struct, union, forward declaration, field and method | Tag keyword and name. Both routes get one inherited scalar field and Manual independently emits it again. The outer declaration walks the method’s type, name and formals. The method’s local initializer yields two RHS occurrences. | Remove inherited type, field and method header tokens and both local RHS reads. Types, member names, functions and nested formals supply no enclosing definition. Manual keeps exactly its independent `int field;` contribution, checked by original capture bytes. |
| Local enum and enumerator | `enum,E,item,rhs` | Remove all four. The type and enumerator introduce no enclosing variable, and the operand is a read. |
| Typedefs, type and namespace aliases, using-declarations | Both typedef declarators, alias names and operands, and all components of the qualified using forms. | Remove all inherited spans, including the imported terminal name. Types, namespace names and name lookup introduce no enclosing variable write. |
| Label and preprocessor definitions | `done,return,read`, function-like macro name and formal, object-like macro name. | Remove all inherited spans. These are labels, directives, keywords or reads. Macro invocations still follow the existing opaque rule. |
| Structured binding, range and catch controls | The actual structured binding has two copies per declared leaf and one RHS. The nested range emits `int,item,seq`; the catch emits `int,err` and `return,err`. | Keep the four structured leaves and remove their RHS under `WRITE\|decl-name-binding`. Remove the range and catch spills from the outer lambda initializer. Their local binders have no enclosing write. The independently frozen range and catch PINs at `cpp/t08_scope@849` and `@1016` retain their baseline absence. |

The structured binding and assignment targets have independent contract evidence. The range, catch and field checks distinguish a contribution recursively copied from a declaration from one obtained through a local emitter. The pre-existing qualified-pointer, qualified-name refusal and attributed-name probes remain. The accepted Exact-edge costs for out-parameters, constructors and placement new remain in CLAUDE.md.

### Evidence for the lexical lambda owner

Apple Clang 21’s JSON AST for the frozen P30 fixture places `x[351,352)` directly under the closure’s `operator()` as a `ParmVarDecl`. Its return operand at byte 363 references that same declaration ID. The frozen enclosing-position row itself records basis `lexical:unmatched-token`. The compiler dump supplies the independent evidence for the parameter’s own declaration.

The adapter test uses `int f(int o) { auto l = [&o](int p) { o = 1; return p; }; return l(o); }`. It selects the exact `lambda_expression[24,56)`. It requires `function_parameter_occurrences` to return only `p[33,34)` for that node and only `o[10,11)` for `f`. On each extraction route the test requires the explicit assignment capture `[38,43)` to contribute the exact `o[38,39)` LHS under the requested lambda owner. It also checks the enclosing function and rejects assignment-extractor definitions at the capture and formal bytes. A second witness pins a real nested assignment during capture initialization. Clang resolved the body read at 52 to the lambda formal and the write at 38 to the captured outer parameter. The pinned grammar independently reproduced these fields and ranges. Reproduce the compiler and grammar checks from the checkout with `python3 -B /private/tmp/xread-s2/fold2b-owner.py`.

**DFG coverage limit.** The C++ Functions query and fallback enumerate function definitions and template declarations. A lambda is a lexical callable boundary. The graph producer iterates `all_functions()` before calling the parameter API and registering `VarAccessKind::Def`. Consequently this checkout has no separately indexed C++ lambda DFG owner for this witness. The Rust assertions exercise the production extraction APIs with the lexical node supplied explicitly. Adding a graph owner would be separate work under the design’s F7 ownership boundary.

### Verification and controller counts

The fold 2b projection applied the frozen allocation and policy to archived root/owner geometry. It matched **71/71 assigned** and **135/135 controls** (94 PIN, 29 GREEN and 12 future RED). The grammar/collector model matched 126 route/window checks plus the pointer and attribute controls. The affected Python selection passed 35 tests. These results and the Clang check were obtained locally. Native Rust, Tier-A and the full workspace suite remain pending. The earlier 22-pass positions receipt predates this fold.

Run individually from the candidate checkout.

```bash
cd "$HOME/code/prism-818-s2"
s2() { bash tests/xread_tools/s2/controller.sh "$@"; }
s2 adapter
s2 positions
s2 alias
s2 prune
s2 lib
```

| Controller command | Expected release result |
|---|---|
| `s2 adapter` | 19 passed |
| `s2 positions` | 22 passed, 3 ignored |
| `s2 alias` | 165 passed against the installed golden |
| `s2 prune` | 7 passed, including 376 keyed obligations |
| `s2 lib` | 3,951 passed, 17 ignored (3,968 selected) |

## Fold 1 alias attribution

This section records the historical Fold 1 comparison. The current ledger lists 15 restored members separately under `fold4_restorations`. Both Fold 1 controller captures contain the same 112 files in the same order. Of those, 69 records match byte for byte and 43 C++ records change. Every signed member below traces to a `cpp-value` removal. The three input digests, full endpoint objects, counts before and after, original source lines, owner ranges and traced contributions are recorded below. The [amended ledger](s2_alias_attribution.json) retains the 124 current deltas and names each restoration.

| Receipt field | Entries gone | Entries new |
|---|---:|---:|
| `relabeled` | 114 | 6 |
| `removed_edges` | 8 | 0 |
| `added_edges` | 8 | 0 |
| `removed_minted_uses` | 0 | 3 |
| `removed_twin_defs` | 0 | 0 |
| **Total** | **130** | **9** |

Each row compares the policy-off versus policy-on receipt across extractor revisions. A minus or plus counts one copy of that receipt member. The two labels in parentheses are its policy-off and policy-on values. Locations use one-based source lines and half-open file byte ranges. A zero-width Use is a synthetic line-start anchor. For `dependent_keep`, both the template wrapper `[457,639)` and the function `[479,639)` contain both endpoints and record the same removed RHS `t` at `[515,516)`. The ledger retains both candidate owners.

The causal checks use the fixture source and the controller's per-owner Query observation. In `src/cpg/reaching.rs`, `collapsed_groups` and `classify_edge` give a multi-def endpoint the SameLine label before testing aliases or intervening kills. Removing a false RHS write can clear this collision, retire a line's only policy-on origin, or remove a kill between real endpoints. The receipts capture label differences only. The six positive label rows explicitly record Exact on the candidate. Five use lines 32→34 across line 33. The sixth, `op_plus_eq_class.cc`, uses lines 23→25 across line 24.

For fold 6, the per-owner alias map resolves `r` to `c` in the declaration cases and `p` to `q` in the pointer cases. In `src/data_flow/build/file.rs`, the resolved-def map uses the first span for a path and line in a named C++ function. With the policy off, the binding and RHS scans use the binding's representative bytes. With it on, suppression of the binding twin leaves the false RHS as the origin. Removing that RHS accounts for both sets of eight signed edge changes. The policy-on target-path twin at the RHS was present in the base off graph as a def as well, which is why these entries can move without a change in the `removed_twin_defs` set.

The three new `removed_minted_uses` are the formal-name anchors visible only with policy off after S2. The producer's parameter job disables anchor creation on the signature line. Its body def and resolved-twin jobs can create an anchor there when searching for references. Each entry below identifies the withdrawn source of that scan and the off-only twin that still produces it. These decisions concern the receipt delta. This fold used source attribution against the native captures and ran no per-span native counterfactual.

**`alias_twin_cpp/cpp.cc`**

| Owner | Signed receipt entry | Removed fabricated defs | Why the candidate is correct |
|---|---|---|---|
| `t_cpp` | `−relabeled m@6[284,285) → m@17[924,924) (SameLine → Exact)` | `m@17[936,937)` | At the Use line the false RHS m and the n binding twin gave policy off two m defs. Removal clears the SameLine collision. |
| `t_cpp` | `−relabeled op@6[258,260) → op@10[480,480) (SameLine → Exact)` | `op@10[491,493)` | At the Use line the false RHS op and the *p binding twin gave policy off two op defs. Removal clears the SameLine collision. |
| `t_cpp` | `−relabeled m@17[932,933) → m@20[1121,1122) (SameLine → Exact)` | `m@17[936,937)` | The policy-off origin uses the n twin bytes. Removing the RHS m takes away the policy-on def at that line/path. |
| `t_cpp2` | `−relabeled buf0@22[1222,1226) → buf0@30[1670,1670) (SameLine → Exact)` | `buf0@30[1685,1689)` | At the Use line the false RHS buf0 and the *bp binding twin gave policy off two buf0 defs. Removal clears the SameLine collision. |
| `t_cpp2` | `−relabeled o@22[1193,1194) → o@23[1237,1237) (SameLine → Exact)` | `o@23[1249,1250)` | At the Use line the false RHS o and the a binding twin gave policy off two o defs. Removal clears the SameLine collision. |
| `t_cpp2` | `−relabeled px@22[1202,1204) → px@26[1422,1422) (SameLine → Exact)` | `px@26[1436,1438)` | At the Use line the false RHS px and the q binding twin gave policy off two px defs. Removal clears the SameLine collision. |
| `t_cpp2` | `−relabeled py@22[1212,1214) → py@28[1546,1546) (SameLine → Exact)` | `py@28[1559,1561)` | At the Use line the false RHS py and the z binding twin gave policy off two py defs. Removal clears the SameLine collision. |
| `t_cpp3` | `−relabeled o@34[1879,1880) → o@35[1884,1884) (SameLine → Exact)` | `o@35[1900,1901)` | At the Use line the false RHS o and the sa binding twin gave policy off two o defs. Removal clears the SameLine collision. |
| `t_cpp3` | `−relabeled o@34[1879,1880) → o@38[2072,2072) (SameLine → Killed(35))` | `o@38[2095,2096), o@35[1900,1901)` | At the Use line the false RHS o and the ul binding twin gave policy off two o defs. Removal clears the SameLine collision. The false o def on line 35 also supplied the old policy-on kill. |
| `t_cpp3` | `−relabeled o@35[1895,1897) → o@38[2072,2072) (SameLine → Exact)` | `o@35[1900,1901), o@38[2095,2096)` | The policy-off origin uses the sa twin bytes. Removing the RHS o takes away the policy-on def at that line/path. At the Use line the false RHS o and the ul binding twin gave policy off two o defs. Removal clears the SameLine collision. |
| `t_cpp3` | `−relabeled o@36[1952,1954) → o@38[2072,2072) (SameLine → AliasUnstable)` | `o@38[2095,2096)` | At the Use line the false RHS o and the ul binding twin gave policy off two o defs. Removal clears the SameLine collision. |
| `t_cpp3` | `−relabeled o@37[2014,2016) → o@38[2072,2072) (SameLine → AliasUnstable)` | `o@38[2095,2096)` | At the Use line the false RHS o and the ul binding twin gave policy off two o defs. Removal clears the SameLine collision. |
| `t_cpp` | `+removed_minted_uses op@6[238,238)` | `op@10[491,493)` | The false RHS op def supplied a reference scan of the formal. Only the policy-off twin scan (*p@10) still mints the signature anchor. The parameter job cannot mint its own signature Use. |

**`dfg_prune/cpp/00_scalar_gate.cc`**

| Owner | Signed receipt entry | Removed fabricated defs | Why the candidate is correct |
|---|---|---|---|
| `auto_ident_keep` | `−relabeled b@50[1483,1484) → b@51[1488,1488) (SameLine → Exact)` | `b@51[1501,1502)` | At the Use line the false RHS b and the a binding twin gave policy off two b defs. Removal clears the SameLine collision. |
| `converting_ctor_keep` | `−relabeled x@97[2578,2579) → x@99[2622,2622) (SameLine → Killed(98))` | `x@99[2634,2635)` | At the Use line the false RHS x and the o binding twin gave policy off two x defs. Removal clears the SameLine collision. |
| `converting_ctor_keep` | `−relabeled x@98[2615,2616) → x@99[2622,2622) (SameLine → Exact)` | `x@99[2634,2635)` | At the Use line the false RHS x and the o binding twin gave policy off two x defs. Removal clears the SameLine collision. |

**`dfg_prune/cpp/01_escapes.cc`**

| Owner | Signed receipt entry | Removed fabricated defs | Why the candidate is correct |
|---|---|---|---|
| `ref_init_keep_D` | `−relabeled x@80[1884,1885) → x@82[1928,1928) (SameLine → Killed(81))` | `x@82[1947,1948)` | At the Use line the false RHS x and the r binding twin gave policy off two x defs. Removal clears the SameLine collision. |
| `ref_init_keep_D` | `−relabeled x@81[1921,1922) → x@82[1928,1928) (SameLine → Exact)` | `x@82[1947,1948)` | At the Use line the false RHS x and the r binding twin gave policy off two x defs. Removal clears the SameLine collision. |
| `ref_init_keep_D` | `−relabeled x@82[1943,1944) → x@84[1976,1977) (SameLine → Exact)` | `x@82[1947,1948)` | The policy-off origin uses the r twin bytes. Removing the RHS x takes away the policy-on def at that line/path. |
| `ref_init_keep_U` | `−relabeled x@73[1716,1717) → x@74[1749,1749) (SameLine → Exact)` | `x@74[1762,1763)` | At the Use line the false RHS x and the r binding twin gave policy off two x defs. Removal clears the SameLine collision. |
| `ref_init_keep_U` | `−relabeled x@74[1758,1759) → x@76[1782,1782) (SameLine → Exact)` | `x@74[1762,1763)` | The policy-off origin uses the r twin bytes. Removing the RHS x takes away the policy-on def at that line/path. |

**`dfg_prune/cpp/03_templates.cc`**

| Owner | Signed receipt entry | Removed fabricated defs | Why the candidate is correct |
|---|---|---|---|
| `dependent_keep` | `−relabeled t@19[500,501) → t@20[505,505) (SameLine → Exact)` | `t@20[515,516)` | At the Use line the false RHS t and the x binding twin gave policy off two t defs. Removal clears the SameLine collision. |
| `dependent_keep` | `−relabeled t@20[511,512) → t@21[554,555) (SameLine → Exact)` | `t@20[515,516)` | The policy-off origin uses the x twin bytes. Removing the RHS t takes away the policy-on def at that line/path. |

**`dfg_prune/cpp/07_fold2.cc`**

| Owner | Signed receipt entry | Removed fabricated defs | Why the candidate is correct |
|---|---|---|---|
| `ref_to_pointer_keep` | `+removed_minted_uses a@197[5177,5177)` | `a@198[5233,5234)` | The false RHS a def supplied a reference scan of the formal. Only the policy-off twin scan (*copy@199) still mints the signature anchor. The parameter job cannot mint its own signature Use. |

**`dfg_prune/cpp/fold2/op_assign_plain.cc`**

| Owner | Signed receipt entry | Removed fabricated defs | Why the candidate is correct |
|---|---|---|---|
| `f` | `−relabeled x@32[1160,1161) → x@34[1244,1245) (SameLine → Killed(33))` | `x@33[1222,1223)` | The initializer reads x. Removing its false kill makes the policy-on label Exact from line 32 to 34. The policy-off label stays SameLine. |
| `f` | `−relabeled x@33[1222,1223) → x@34[1244,1245) (SameLine → Exact)` | `x@33[1222,1223)` | The operand of x + 0 supplied the old edge origin. Removing that false write retires the relabel from that origin. |
| `f` | `+relabeled x@32[1160,1161) → x@34[1244,1245) (SameLine → Exact)` | `x@33[1222,1223)` | The initializer reads x. Removing its false kill makes the policy-on label Exact from line 32 to 34. The policy-off label stays SameLine. |

**`dfg_prune/cpp/fold2/op_assign_ref_lhs.cc`**

| Owner | Signed receipt entry | Removed fabricated defs | Why the candidate is correct |
|---|---|---|---|
| `f` | `−relabeled x@32[1160,1161) → x@34[1260,1261) (SameLine → Killed(33))` | `x@33[1224,1225)` | The initializer reads x. Removing its false kill makes the policy-on label Exact from line 32 to 34. The policy-off label stays SameLine. |
| `f` | `−relabeled x@33[1224,1225) → x@34[1260,1261) (SameLine → Exact)` | `x@33[1224,1225)` | The operand of x + 0 supplied the old edge origin. Removing that false write retires the relabel from that origin. |
| `f` | `+relabeled x@32[1160,1161) → x@34[1260,1261) (SameLine → Exact)` | `x@33[1224,1225)` | The initializer reads x. Removing its false kill makes the policy-on label Exact from line 32 to 34. The policy-off label stays SameLine. |

**`dfg_prune/cpp/fold2/op_minus_assign.cc`**

| Owner | Signed receipt entry | Removed fabricated defs | Why the candidate is correct |
|---|---|---|---|
| `f` | `−relabeled x@32[1160,1161) → x@34[1245,1246) (SameLine → Killed(33))` | `x@33[1222,1223)` | The initializer reads x. Removing its false kill makes the policy-on label Exact from line 32 to 34. The policy-off label stays SameLine. |
| `f` | `−relabeled x@33[1222,1223) → x@34[1245,1246) (SameLine → Exact)` | `x@33[1222,1223)` | The operand of x + 0 supplied the old edge origin. Removing that false write retires the relabel from that origin. |
| `f` | `+relabeled x@32[1160,1161) → x@34[1245,1246) (SameLine → Exact)` | `x@33[1222,1223)` | The initializer reads x. Removing its false kill makes the policy-on label Exact from line 32 to 34. The policy-off label stays SameLine. |

**`dfg_prune/cpp/fold2/op_plus_eq_class.cc`**

| Owner | Signed receipt entry | Removed fabricated defs | Why the candidate is correct |
|---|---|---|---|
| `f` | `−relabeled x@23[691,692) → x@25[777,778) (SameLine → Killed(24))` | `x@24[754,755)` | The initializer reads x. Removing its false kill makes the policy-on label Exact from line 23 to 25. The policy-off label stays SameLine. |
| `f` | `−relabeled x@24[754,755) → x@25[777,778) (SameLine → Exact)` | `x@24[754,755)` | The operand of x + 0 supplied the old edge origin. Removing that false write retires the relabel from that origin. |
| `f` | `+relabeled x@23[691,692) → x@25[777,778) (SameLine → Exact)` | `x@24[754,755)` | The initializer reads x. Removing its false kill makes the policy-on label Exact from line 23 to 25. The policy-off label stays SameLine. |

**`dfg_prune/cpp/fold2/op_shl_assign.cc`**

| Owner | Signed receipt entry | Removed fabricated defs | Why the candidate is correct |
|---|---|---|---|
| `f` | `−relabeled x@32[1160,1161) → x@34[1244,1245) (SameLine → Killed(33))` | `x@33[1220,1221)` | The initializer reads x. Removing its false kill makes the policy-on label Exact from line 32 to 34. The policy-off label stays SameLine. |
| `f` | `−relabeled x@33[1220,1221) → x@34[1244,1245) (SameLine → Exact)` | `x@33[1220,1221)` | The operand of x + 0 supplied the old edge origin. Removing that false write retires the relabel from that origin. |
| `f` | `+relabeled x@32[1160,1161) → x@34[1244,1245) (SameLine → Exact)` | `x@33[1220,1221)` | The initializer reads x. Removing its false kill makes the policy-on label Exact from line 32 to 34. The policy-off label stays SameLine. |

**`dfg_prune/cpp/fold2/op_shr_assign.cc`**

| Owner | Signed receipt entry | Removed fabricated defs | Why the candidate is correct |
|---|---|---|---|
| `f` | `−relabeled x@32[1160,1161) → x@34[1244,1245) (SameLine → Killed(33))` | `x@33[1220,1221)` | The initializer reads x. Removing its false kill makes the policy-on label Exact from line 32 to 34. The policy-off label stays SameLine. |
| `f` | `−relabeled x@33[1220,1221) → x@34[1244,1245) (SameLine → Exact)` | `x@33[1220,1221)` | The operand of x + 0 supplied the old edge origin. Removing that false write retires the relabel from that origin. |
| `f` | `+relabeled x@32[1160,1161) → x@34[1244,1245) (SameLine → Exact)` | `x@33[1220,1221)` | The initializer reads x. Removing its false kill makes the policy-on label Exact from line 32 to 34. The policy-off label stays SameLine. |

**`dfg_prune/cpp/fold5/f5s_FALSE_obj.cc`**

| Owner | Signed receipt entry | Removed fabricated defs | Why the candidate is correct |
|---|---|---|---|
| `f` | `−relabeled x@16[804,805) → x@20[894,894) (SameLine → Killed(17))` | `x@20[904,905), x@17[848,849)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. The false x def on line 17 also supplied the old policy-on kill. |
| `f` | `−relabeled x@17[848,849) → x@20[894,894) (SameLine → Killed(18))` | `x@17[848,849), x@20[904,905)` | The old origin is the removed RHS x itself. At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |
| `f` | `−relabeled x@18[870,871) → x@20[894,894) (SameLine → Exact)` | `x@20[904,905)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |

**`dfg_prune/cpp/fold5/f5s_TRUE_enum.cc`**

| Owner | Signed receipt entry | Removed fabricated defs | Why the candidate is correct |
|---|---|---|---|
| `f` | `−relabeled x@16[822,823) → x@20[911,911) (SameLine → Killed(17))` | `x@20[921,922), x@17[866,867)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. The false x def on line 17 also supplied the old policy-on kill. |
| `f` | `−relabeled x@17[866,867) → x@20[911,911) (SameLine → Killed(18))` | `x@17[866,867), x@20[921,922)` | The old origin is the removed RHS x itself. At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |
| `f` | `−relabeled x@18[887,888) → x@20[911,911) (SameLine → Exact)` | `x@20[921,922)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |

**`dfg_prune/cpp/fold5/f5s_TRUE_macro.cc`**

| Owner | Signed receipt entry | Removed fabricated defs | Why the candidate is correct |
|---|---|---|---|
| `f` | `−relabeled x@16[811,812) → x@20[901,901) (SameLine → Killed(17))` | `x@20[911,912), x@17[856,857)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. The false x def on line 17 also supplied the old policy-on kill. |
| `f` | `−relabeled x@17[856,857) → x@20[901,901) (SameLine → Killed(18))` | `x@17[856,857), x@20[911,912)` | The old origin is the removed RHS x itself. At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |
| `f` | `−relabeled x@18[877,878) → x@20[901,901) (SameLine → Exact)` | `x@20[911,912)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |

**`dfg_prune/cpp/fold5/f5s_TRUE_obj.cc`**

| Owner | Signed receipt entry | Removed fabricated defs | Why the candidate is correct |
|---|---|---|---|
| `f` | `−relabeled x@16[803,804) → x@20[891,891) (SameLine → Killed(17))` | `x@20[901,902), x@17[846,847)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. The false x def on line 17 also supplied the old policy-on kill. |
| `f` | `−relabeled x@17[846,847) → x@20[891,891) (SameLine → Killed(18))` | `x@17[846,847), x@20[901,902)` | The old origin is the removed RHS x itself. At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |
| `f` | `−relabeled x@18[867,868) → x@20[891,891) (SameLine → Exact)` | `x@20[901,902)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |

**`dfg_prune/cpp/fold5/f5s_arr_bare.cc`**

| Owner | Signed receipt entry | Removed fabricated defs | Why the candidate is correct |
|---|---|---|---|
| `f` | `−relabeled x@9[340,341) → x@14[459,459) (SameLine → Killed(11))` | `x@14[469,470), x@11[415,416)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. The false x def on line 11 also supplied the old policy-on kill. |
| `f` | `−relabeled x@11[415,416) → x@14[459,459) (SameLine → Killed(12))` | `x@11[415,416), x@14[469,470)` | The old origin is the removed RHS x itself. At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |
| `f` | `−relabeled x@12[435,436) → x@14[459,459) (SameLine → Exact)` | `x@14[469,470)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |

**`dfg_prune/cpp/fold5/f5s_arr_label.cc`**

| Owner | Signed receipt entry | Removed fabricated defs | Why the candidate is correct |
|---|---|---|---|
| `f` | `−relabeled x@9[340,341) → x@14[466,466) (SameLine → Killed(11))` | `x@14[476,477), x@11[419,420)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. The false x def on line 11 also supplied the old policy-on kill. |
| `f` | `−relabeled x@11[419,420) → x@14[466,466) (SameLine → Killed(12))` | `x@11[419,420), x@14[476,477)` | The old origin is the removed RHS x itself. At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |
| `f` | `−relabeled x@12[442,443) → x@14[466,466) (SameLine → Exact)` | `x@14[476,477)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |

**`dfg_prune/cpp/fold5/f5s_arr_pp.cc`**

| Owner | Signed receipt entry | Removed fabricated defs | Why the candidate is correct |
|---|---|---|---|
| `f` | `−relabeled x@9[340,341) → x@18[474,474) (SameLine → Killed(15))` | `x@18[484,485), x@15[427,428)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. The false x def on line 15 also supplied the old policy-on kill. |
| `f` | `−relabeled x@15[427,428) → x@18[474,474) (SameLine → Killed(16))` | `x@15[427,428), x@18[484,485)` | The old origin is the removed RHS x itself. At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |
| `f` | `−relabeled x@16[450,451) → x@18[474,474) (SameLine → Exact)` | `x@18[484,485)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |

**`dfg_prune/cpp/fold5/f5s_arr_using.cc`**

| Owner | Signed receipt entry | Removed fabricated defs | Why the candidate is correct |
|---|---|---|---|
| `f` | `−relabeled x@10[364,365) → x@15[490,490) (SameLine → Killed(12))` | `x@15[500,501), x@12[443,444)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. The false x def on line 12 also supplied the old policy-on kill. |
| `f` | `−relabeled x@12[443,444) → x@15[490,490) (SameLine → Killed(13))` | `x@12[443,444), x@15[500,501)` | The old origin is the removed RHS x itself. At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |
| `f` | `−relabeled x@13[466,467) → x@15[490,490) (SameLine → Exact)` | `x@15[500,501)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |

**`dfg_prune/cpp/fold5/f5s_autoTRUE_assign.cc`**

| Owner | Signed receipt entry | Removed fabricated defs | Why the candidate is correct |
|---|---|---|---|
| `f` | `−relabeled x@6[139,140) → x@10[214,214) (SameLine → Killed(8))` | `x@10[224,225)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |
| `f` | `−relabeled x@7[181,182) → x@10[214,214) (SameLine → AliasUnstable)` | `x@10[224,225)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |
| `f` | `−relabeled x@8[190,191) → x@10[214,214) (SameLine → Exact)` | `x@10[224,225)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |

**`dfg_prune/cpp/fold5/f5s_cmt_arg.cc`**

| Owner | Signed receipt entry | Removed fabricated defs | Why the candidate is correct |
|---|---|---|---|
| `f` | `−relabeled x@7[197,198) → x@11[274,274) (SameLine → Killed(9))` | `x@11[284,285)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |
| `f` | `−relabeled x@9[250,251) → x@11[274,274) (SameLine → Exact)` | `x@11[284,285)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |

**`dfg_prune/cpp/fold5/f5s_cmt_ctor.cc`**

| Owner | Signed receipt entry | Removed fabricated defs | Why the candidate is correct |
|---|---|---|---|
| `f` | `−relabeled x@8[247,248) → x@12[336,336) (SameLine → Killed(9))` | `x@12[346,347), x@9[296,297)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. The false x def on line 9 also supplied the old policy-on kill. |
| `f` | `−relabeled x@9[296,297) → x@12[336,336) (SameLine → Killed(10))` | `x@9[296,297), x@12[346,347)` | The old origin is the removed RHS x itself. At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |
| `f` | `−relabeled x@10[312,313) → x@12[336,336) (SameLine → Exact)` | `x@12[346,347)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |

**`dfg_prune/cpp/fold5/f5s_cmt_line.cc`**

| Owner | Signed receipt entry | Removed fabricated defs | Why the candidate is correct |
|---|---|---|---|
| `f` | `−relabeled x@7[197,198) → x@12[275,275) (SameLine → Killed(10))` | `x@12[285,286)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |
| `f` | `−relabeled x@10[251,252) → x@12[275,275) (SameLine → Exact)` | `x@12[285,286)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |

**`dfg_prune/cpp/fold5/f5s_cmt_operand.cc`**

| Owner | Signed receipt entry | Removed fabricated defs | Why the candidate is correct |
|---|---|---|---|
| `f` | `−relabeled x@7[197,198) → x@11[294,294) (SameLine → Killed(8))` | `x@11[304,305), x@8[250,251)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. The false x def on line 8 also supplied the old policy-on kill. |
| `f` | `−relabeled x@8[250,251) → x@11[294,294) (SameLine → Killed(9))` | `x@8[250,251), x@11[304,305)` | The old origin is the removed RHS x itself. At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |
| `f` | `−relabeled x@9[270,271) → x@11[294,294) (SameLine → Exact)` | `x@11[304,305)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |

**`dfg_prune/cpp/fold5/f5s_enum_declr.cc`**

| Owner | Signed receipt entry | Removed fabricated defs | Why the candidate is correct |
|---|---|---|---|
| `f` | `−relabeled x@19[874,875) → x@24[1004,1004) (SameLine → Killed(21))` | `x@24[1014,1015), x@21[960,961)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. The false x def on line 21 also supplied the old policy-on kill. |
| `f` | `−relabeled x@21[960,961) → x@24[1004,1004) (SameLine → Killed(22))` | `x@21[960,961), x@24[1014,1015)` | The old origin is the removed RHS x itself. At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |
| `f` | `−relabeled x@22[980,981) → x@24[1004,1004) (SameLine → Exact)` | `x@24[1014,1015)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |

**`dfg_prune/cpp/fold5/f5s_enum_pp.cc`**

| Owner | Signed receipt entry | Removed fabricated defs | Why the candidate is correct |
|---|---|---|---|
| `f` | `−relabeled x@19[874,875) → x@28[1005,1005) (SameLine → Killed(25))` | `x@28[1015,1016), x@25[961,962)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. The false x def on line 25 also supplied the old policy-on kill. |
| `f` | `−relabeled x@25[961,962) → x@28[1005,1005) (SameLine → Killed(26))` | `x@25[961,962), x@28[1015,1016)` | The old origin is the removed RHS x itself. At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |
| `f` | `−relabeled x@26[981,982) → x@28[1005,1005) (SameLine → Exact)` | `x@28[1015,1016)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |

**`dfg_prune/cpp/fold5/f5s_enum_typedef.cc`**

| Owner | Signed receipt entry | Removed fabricated defs | Why the candidate is correct |
|---|---|---|---|
| `f` | `−relabeled x@19[874,875) → x@24[1002,1002) (SameLine → Killed(21))` | `x@24[1012,1013), x@21[958,959)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. The false x def on line 21 also supplied the old policy-on kill. |
| `f` | `−relabeled x@21[958,959) → x@24[1002,1002) (SameLine → Killed(22))` | `x@21[958,959), x@24[1012,1013)` | The old origin is the removed RHS x itself. At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |
| `f` | `−relabeled x@22[978,979) → x@24[1002,1002) (SameLine → Exact)` | `x@24[1012,1013)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |

**`dfg_prune/cpp/fold5/f5s_ext_compound.cc`**

| Owner | Signed receipt entry | Removed fabricated defs | Why the candidate is correct |
|---|---|---|---|
| `f` | `−relabeled x@11[600,601) → x@15[690,690) (SameLine → Killed(12))` | `x@15[700,701)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |
| `f` | `−relabeled x@12[654,655) → x@15[690,690) (SameLine → Killed(13))` | `x@15[700,701)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |
| `f` | `−relabeled x@13[666,667) → x@15[690,690) (SameLine → Exact)` | `x@15[700,701)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |

**`dfg_prune/cpp/fold5/f5s_ext_cond.cc`**

| Owner | Signed receipt entry | Removed fabricated defs | Why the candidate is correct |
|---|---|---|---|
| `f` | `−relabeled x@4[91,92) → x@8[185,185) (SameLine → Killed(6))` | `x@8[195,196)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |
| `f` | `−relabeled x@6[161,162) → x@8[185,185) (SameLine → Exact)` | `x@8[195,196)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |

**`dfg_prune/cpp/fold5/f5s_ext_ctor.cc`**

| Owner | Signed receipt entry | Removed fabricated defs | Why the candidate is correct |
|---|---|---|---|
| `f` | `−relabeled x@9[382,383) → x@13[477,477) (SameLine → Killed(10))` | `x@13[487,488), x@10[438,439)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. The false x def on line 10 also supplied the old policy-on kill. |
| `f` | `−relabeled x@10[438,439) → x@13[477,477) (SameLine → Killed(11))` | `x@10[438,439), x@13[487,488)` | The old origin is the removed RHS x itself. At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |
| `f` | `−relabeled x@11[453,454) → x@13[477,477) (SameLine → Exact)` | `x@13[487,488)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |

**`dfg_prune/cpp/fold5/f5s_ext_operand2.cc`**

| Owner | Signed receipt entry | Removed fabricated defs | Why the candidate is correct |
|---|---|---|---|
| `f` | `−relabeled x@11[600,601) → x@15[704,704) (SameLine → Killed(12))` | `x@15[714,715), x@12[666,667)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. The false x def on line 12 also supplied the old policy-on kill. |
| `f` | `−relabeled x@12[666,667) → x@15[704,704) (SameLine → Killed(13))` | `x@12[666,667), x@15[714,715)` | The old origin is the removed RHS x itself. At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |
| `f` | `−relabeled x@13[680,681) → x@15[704,704) (SameLine → Exact)` | `x@15[714,715)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |

**`dfg_prune/cpp/fold5/f5s_ext_paren.cc`**

| Owner | Signed receipt entry | Removed fabricated defs | Why the candidate is correct |
|---|---|---|---|
| `f` | `−relabeled x@4[91,92) → x@8[178,178) (SameLine → Killed(6))` | `x@8[188,189)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |
| `f` | `−relabeled x@6[154,155) → x@8[178,178) (SameLine → Exact)` | `x@8[188,189)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |

**`dfg_prune/cpp/fold5/f5s_generic_arg.cc`**

| Owner | Signed receipt entry | Removed fabricated defs | Why the candidate is correct |
|---|---|---|---|
| `f` | `−relabeled x@4[91,92) → x@8[182,182) (SameLine → Killed(6))` | `x@8[192,193)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |
| `f` | `−relabeled x@6[158,159) → x@8[182,182) (SameLine → Exact)` | `x@8[192,193)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |

**`dfg_prune/cpp/fold5/f5s_generic_operand.cc`**

| Owner | Signed receipt entry | Removed fabricated defs | Why the candidate is correct |
|---|---|---|---|
| `f` | `−relabeled x@6[153,154) → x@10[264,264) (SameLine → Killed(7))` | `x@10[274,275)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |
| `f` | `−relabeled x@7[220,221) → x@10[264,264) (SameLine → Killed(8))` | `x@10[274,275)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |
| `f` | `−relabeled x@8[240,241) → x@10[264,264) (SameLine → Exact)` | `x@10[274,275)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |

**`dfg_prune/cpp/fold5/f5s_phantom_star.cc`**

| Owner | Signed receipt entry | Removed fabricated defs | Why the candidate is correct |
|---|---|---|---|
| `f` | `−relabeled x@9[437,438) → x@13[514,514) (SameLine → Killed(10))` | `x@13[524,525)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |
| `f` | `−relabeled x@10[481,484) → x@13[514,514) (SameLine → Killed(11))` | `x@13[524,525)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |
| `f` | `−relabeled x@11[490,491) → x@13[514,514) (SameLine → Exact)` | `x@13[524,525)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |

**`dfg_prune/cpp/fold5/f5s_phantom_star_q.cc`**

| Owner | Signed receipt entry | Removed fabricated defs | Why the candidate is correct |
|---|---|---|---|
| `f` | `−relabeled x@9[437,438) → x@13[518,518) (SameLine → Killed(10))` | `x@13[528,529)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |
| `f` | `−relabeled x@10[485,488) → x@13[518,518) (SameLine → Killed(11))` | `x@13[528,529)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |
| `f` | `−relabeled x@11[494,495) → x@13[518,518) (SameLine → Exact)` | `x@13[528,529)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |

**`dfg_prune/cpp/fold5/f5s_tpl_name_call.cc`**

| Owner | Signed receipt entry | Removed fabricated defs | Why the candidate is correct |
|---|---|---|---|
| `f` | `−relabeled x@12[414,415) → x@16[500,500) (SameLine → Killed(14))` | `x@16[510,511)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |
| `f` | `−relabeled x@14[476,477) → x@16[500,500) (SameLine → Exact)` | `x@16[510,511)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |

**`dfg_prune/cpp/fold5/f5s_tpl_phantom.cc`**

| Owner | Signed receipt entry | Removed fabricated defs | Why the candidate is correct |
|---|---|---|---|
| `f` | `−relabeled x@8[187,188) → x@12[268,268) (SameLine → Killed(9))` | `x@12[278,279)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |
| `f` | `−relabeled x@9[237,238) → x@12[268,268) (SameLine → Killed(10))` | `x@12[278,279)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |
| `f` | `−relabeled x@10[244,245) → x@12[268,268) (SameLine → Exact)` | `x@12[278,279)` | At the Use line the false RHS x and the z binding twin gave policy off two x defs. Removal clears the SameLine collision. |

**`dfg_prune/cpp/fold6/f6_ref_decl_comment.cc`**

| Owner | Signed receipt entry | Removed fabricated defs | Why the candidate is correct |
|---|---|---|---|
| `f` | `−added_edges c@4[104,105) → c@1[0,0)` | `r@4[104,105)` | The false RHS r resolved to c. With the binding twin suppressed, it supplied the policy-on edge at its own bytes. Removing that origin eliminates the edge. |
| `f` | `−added_edges c@4[104,105) → c@2[15,15)` | `r@4[104,105)` | The false RHS r resolved to c. With the binding twin suppressed, it supplied the policy-on edge at its own bytes. Removing that origin eliminates the edge. |
| `f` | `−relabeled c@1[10,11) → c@2[15,15) (SameLine → Exact)` | `c@2[25,26)` | At the Use line the false RHS c and the x binding twin gave policy off two c defs. Removal clears the SameLine collision. |
| `f` | `−removed_edges c@4[100,101) → c@1[0,0)` | `r@4[104,105)` | Policy off reused the first c def on line 4, at t, for the false RHS r scan. Removing that scan takes this pair from three copies to two. The binding twin stays in the receipt. |
| `f` | `−removed_edges c@4[100,101) → c@2[15,15)` | `r@4[104,105)` | Policy off reused the first c def on line 4, at t, for the false RHS r scan. Removing that scan takes this pair from three copies to two. The binding twin stays in the receipt. |

**`dfg_prune/cpp/fold6/f6_ref_decl_nocomment.cc`**

| Owner | Signed receipt entry | Removed fabricated defs | Why the candidate is correct |
|---|---|---|---|
| `f` | `−added_edges c@4[99,100) → c@1[0,0)` | `r@4[99,100)` | The false RHS r resolved to c. With the binding twin suppressed, it supplied the policy-on edge at its own bytes. Removing that origin eliminates the edge. |
| `f` | `−added_edges c@4[99,100) → c@2[15,15)` | `r@4[99,100)` | The false RHS r resolved to c. With the binding twin suppressed, it supplied the policy-on edge at its own bytes. Removing that origin eliminates the edge. |
| `f` | `−relabeled c@1[10,11) → c@2[15,15) (SameLine → Exact)` | `c@2[25,26)` | At the Use line the false RHS c and the x binding twin gave policy off two c defs. Removal clears the SameLine collision. |
| `f` | `−removed_edges c@4[95,96) → c@1[0,0)` | `r@4[99,100)` | Policy off reused the first c def on line 4, at t, for the false RHS r scan. Removing that scan takes this pair from three copies to two. The binding twin stays in the receipt. |
| `f` | `−removed_edges c@4[95,96) → c@2[15,15)` | `r@4[99,100)` | Policy off reused the first c def on line 4, at t, for the false RHS r scan. Removing that scan takes this pair from three copies to two. The binding twin stays in the receipt. |

**`dfg_prune/cpp/fold6/f6_ref_ptr_comment.cc`**

| Owner | Signed receipt entry | Removed fabricated defs | Why the candidate is correct |
|---|---|---|---|
| `g` | `−added_edges q@4[100,101) → q@2[12,12)` | `p@4[100,101)` | The false RHS p resolved to q. With the binding twin suppressed, it supplied the policy-on edge at its own bytes. Removing that origin eliminates the edge. |
| `g` | `−added_edges q@4[100,101) → q@6[124,125)` | `p@4[100,101)` | The false RHS p resolved to q. With the binding twin suppressed, it supplied the policy-on edge at its own bytes. Removing that origin eliminates the edge. |
| `g` | `−relabeled q@4[94,96) → q@6[124,125) (SameLine → AliasUnstable)` | `p@4[100,101)` | Policy off recorded the rp twin as representative. Policy on had the alias-derived q at RHS p on line 4. Its removal leaves no shared line-4 origin to relabel. |
| `g` | `−removed_edges q@4[94,96) → q@2[12,12)` | `p@4[100,101)` | Policy off reused the first q def on line 4, at rp, for the false RHS p scan. Removing that scan takes this pair from three copies to two. The binding twin stays in the receipt. |
| `g` | `−removed_edges q@4[94,96) → q@6[124,125)` | `p@4[100,101)` | Policy off reused the first q def on line 4, at rp, for the false RHS p scan. Removing that scan takes this pair from three copies to two. The binding twin stays in the receipt. |

**`dfg_prune/cpp/fold6/f6_ref_ptr_nocomment.cc`**

| Owner | Signed receipt entry | Removed fabricated defs | Why the candidate is correct |
|---|---|---|---|
| `g` | `−added_edges q@4[95,96) → q@2[12,12)` | `p@4[95,96)` | The false RHS p resolved to q. With the binding twin suppressed, it supplied the policy-on edge at its own bytes. Removing that origin eliminates the edge. |
| `g` | `−added_edges q@4[95,96) → q@6[119,120)` | `p@4[95,96)` | The false RHS p resolved to q. With the binding twin suppressed, it supplied the policy-on edge at its own bytes. Removing that origin eliminates the edge. |
| `g` | `−relabeled q@4[89,91) → q@6[119,120) (SameLine → AliasUnstable)` | `p@4[95,96)` | Policy off recorded the rp twin as representative. Policy on had the alias-derived q at RHS p on line 4. Its removal leaves no shared line-4 origin to relabel. |
| `g` | `−removed_edges q@4[89,91) → q@2[12,12)` | `p@4[95,96)` | Policy off reused the first q def on line 4, at rp, for the false RHS p scan. Removing that scan takes this pair from three copies to two. The binding twin stays in the receipt. |
| `g` | `−removed_edges q@4[89,91) → q@6[119,120)` | `p@4[95,96)` | Policy off reused the first q def on line 4, at rp, for the false RHS p scan. Removing that scan takes this pair from three copies to two. The binding twin stays in the receipt. |

**`dfg_prune/cpp/fold7/f7_addressof.cc`**

| Owner | Signed receipt entry | Removed fabricated defs | Why the candidate is correct |
|---|---|---|---|
| `addressof_builtin_cpp` | `−relabeled c@1[30,31) → c@2[35,35) (SameLine → Exact)` | `c@2[45,46)` | At the Use line the false RHS c and the x binding twin gave policy off two c defs. Removal clears the SameLine collision. |
| `addressof_builtin_cpp` | `+removed_minted_uses c@1[0,0)` | `c@2[45,46), x@3[116,117)` | The false c def and the false call-argument x def (resolved to c) both supplied reference scans. Only the policy-off twin scan (x@2, x@5) still mints the signature anchor. The parameter job cannot mint its own signature Use. |

## Fold 4

Decision 20 preserves legacy defs throughout a reference initializer, including nested captures on both removal paths. The check follows the declared name through wrappers and handles the grammar’s function-shaped direct initialization separately from a typed prototype. W020 must retain `o@1 → o@5 killed k2`. W020B still requires `r@2 → r@4 exact`.

| Deferred position | Source | Restored operand |
|---|---|---|
| `cpp/s01_expressions@1145` | `auto &[a, b] = pr;` | `pr` |
| `cpp/t08_scope@103-104` | `int &r = o;` | `o` |
| `cpp/w20_reference_binding@62` | `int& r = o;` | `o` |
| `cpp/w21_pointer_reference@61` | `int *&r = p;` | `p` |

Allocation v2 accounts for **249 REDs**. S1a has 76 admitted, S2 has 67 pending admission, future slices have 102 and decision 20 defers four outside #818. The final 249 gate stays unmet. S125, T074, W020 and W021 return to main routing. The archived Query projection matched all 206 C++ positions, including 139 controls. The trace omits W037’s unnamed operator owner. Its one frozen span is the assignment target at byte 40, also present in both root observations.

Of 139 pre-fold signed alias changes, 15 return to pre-S2 counts. Five relabels come from `01_escapes.cc` at `x` bytes 1762 and 1947. Each `f6_ref_ptr_{comment,nocomment}.cc` restores one relabel and two members each of `added_edges` and `removed_edges`, from `p` at byte 100 or 95 respectively. The ledger identifies each endpoint and multiplicity. The projected golden has 124 signed changes across 40 of 112 files. Pre-fold native prune receipts agree on all 376 obligations. The sole reference initializer on a marked def line belongs to `rv` at line 104, which selects the declared `r` while the restored operand is `ref_src`. Zero prune migrations are expected. Of eight consumer rows, only alias gains a witness, for W020. Existing graph/prune expectations stay in force.

The archived Query traces also project eight restored fixture contributions, 14 in googletest and six in LevelDB, counting owners separately. The forced-header LevelDB lane projects zero. These population changes require fresh attribution, sampling and certification before crediting replay or L2/L3. The reference-twin kill remains follow-up work.

Four Python assertions failed before their corresponding fixes. The final affected Python run passed **136**, including **42 S2 tests**, with zero skips. Five new Rust regressions cover initializer forms and nested contributions, independent value and uninitialized controls, and the W020 graph. The controller observed all five intended REDs, passed the targeted and lib/AST selectors and reproduced the signed golden. The separate owner comparison failed. Fold 4 added **37.5 weighted production lines**. The adapter is 478.5, total S2 production growth is 500/500, and the two adapter test files are 562.5 and 60.5. The [controller commands](#fold-4-controller-commands) include the release selectors and expected counts.

### Fold 4b

The earlier native adapter protected the `left` field of every `lambda_capture_initializer`. Fold 2 protected the capture list more broadly. Fold 2b removed that protection and explicitly expected `[&k=rhs]` to lose both defs. Fold 4 inherited that behavior. The C++ grammar puts a direct `&` token and two fields, `left` and `right`, on each reference init-capture. The declaration guard looked for `declarator` and `value`, so both leaves reached the value-removal rule for the enclosing declaration of `l`. Fold 4b preserves contributions inside the two fields of that individual reference capture before either removal path. The new test checks the actual fixture, mixed captures in either order, a compound initializer, both by-value controls, and duplicate declared names under pointer and attributed reference wrappers on Query and Manual.

| Owner trace for `ref_init_capture_keep`, line 97 | Removed capture defs | All C++ owner deltas |
|---|---|---:|
| Earlier native | `x@2322` | 513 |
| Fold 4 projection | `x@2322` | 502 |
| Fold 4 native | `r@2318`, `x@2322` | 503 |
| Fold 4b projection | None | 501 |

All three inputs independently project the same **209 files, 266 owners and 501 deltas**, SHA-256 `e582d9a64c96fa4d60afc4263421428de5077304f1a4eb1e9dd382870bd4e7d5`. The owner keeps its separate removal of `src@2263`. The stored alias golden has no signed entry for this owner. Its expected totals remain **112 files, 40 changed, 124 signed members**. The `rc` prune obligation selects bytes on lines 95 and 99. The full endpoint scan found no selected def or use inside a reference init-capture. Expect **376 unchanged prune obligations and eight passing consumer rows**. The rechecked position and campaign projections give 206 C++ positions, 67 assigned, four deferred, and the same 8 fixture / 14 googletest / 6 LevelDB / 0 forced-header restorations. All four deferred IDs remain in the Fold 4 table.

Local checks passed **136 Python tests**, Rust formatting, and 30 source-model route/window checks. Ten of those windows fail with fold 4 behavior. The six synthetic witnesses also passed Clang C++17 syntax checks. The adapter is 486 weighted lines. The capture-specific guard adds 7.5, bringing S2 production growth to 507.5 against the 500-line budget. The two adapter test files measure 563.5 and 86.5. Native fold 4b RED/GREEN, receipt reproduction, campaign gates and the full workspace suite remain pending. [Exact memguard commands and expected totals](#fold-4b-controller-commands)
