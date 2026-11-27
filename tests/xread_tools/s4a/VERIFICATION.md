# S4a verification

The candidate worktree and the clean controller base both resolve to `b6ff9c2173334dd718f861d541c06826d510d50e`. The pinned original-main datum is `a0f2c427`. S4a has no native run or admission receipt. All commands below were run from `~/code/prism-818-s4a`.

## Executed locally

| Check | Result and scope |
|---|---|
| Affected Python selection below | 429 passed, 48 skipped. Tests cover historical routing, W032 generation/verification, source and census rebinding, exact witnessed geometry, transition continuity, incremental duplicate accounting, decision 13 and foreign-byte rejection. The selection includes older slice controls. |
| Clang GNU C17 and GNU C++23 syntax checks | Both source files accepted. C produced six warnings and C++ ten, including unevaluated side effects. This establishes dialect admission only. |
| Standalone pinned Tree-sitter grammar | C 0.24.1, C++ 0.23.4, runtime 0.25.10. The C GNU expression-alignof assignment has a real closing delimiter, a type identifier and one recovered `= number_literal`. The C++ fixture has an explicit function body under a class field list. The T087 fixture represents `sizeof(decltype(o++))` as a type argument. |
| Archived S071 control | The actual S3b golden passes the published PIN. Removing only its two byte-1238 def-originating edges fails with `target edge mismatch` in mandatory main mode. |
| Archived S3b reference | Regenerated the summary from attempt-05. Byte comparison passed. The SHA-256 is in the slice report. |
| Source and format | Targeted standalone Rust formatting, Bash syntax, Python syntax (17 files), JSON decoding (5 documents), and tracked diff whitespace checks passed. All 13 frozen IDs have original-main RED receipts. All 33 added ID/token positions resolve against the authored bytes. |

```bash
TMPDIR=/private/tmp/xread-s4a PYTHONDONTWRITEBYTECODE=1 python3 -m pytest -q --tb=short -p no:cacheprovider \
  tests/xread_tools/{test_s4a,test_policy_decision13,test_s1a_fold2,test_s1a_fold6,test_s2,test_s2_namespace,test_s3a,test_s3a_disclosure,test_s3b,test_s3b_decision25,test_s3b_decision27,test_s3b_reader}.py
clang -std=gnu17 -fsyntax-only tests/xread_tools/s4a/contexts.c
clang++ -std=gnu++23 -fsyntax-only tests/xread_tools/s4a/contexts.cpp
rustfmt --edition 2021 --config skip_children=true --check \
  src/ast/def_sites/{cpp,cpp_tests,declarations,evaluation,evaluation_tests,mod,tests,values}.rs \
  src/cpg_cache.rs src/cpg_cache/dfg_codec_tests.rs src/data_flow/build/{c,cpp}_prune_tests.rs \
  tests/ast/{xread_positions_test,xread_s2_test,xread_s4a_test}.rs tests/xread_tools/s4a/prune_inventory.rs
bash -n tests/xread_tools/s4a/controller.sh
git diff --check
```

Local receipts are under `/private/tmp/xread-s4a`. See `verification-final.txt`, `clang-c.txt`, `clang-cpp.txt`, `tree.c`, `tree.cpp`, `s071-control.txt`, `s3b-rebuilt.json` and `weighted.txt`.

## Diagnostic evidence

- The tests-first Python run failed the pre-S4a staging and W032 assertions. The third failure was an unavailable new reference module and gives no behavioral RED. The Rust additions and assigned contract are prepared as a test-only overlay. Native pre-change behavior of the new token rows remains unverified.
- An intermediate run reported 134 passes, one skip and one failure. The historical S3b test paired an S3b route with an S4a completion list. Pairing the stage with its own reconstructed route fixed that test and retained the rejection of unrelated fixed PINs.
- A whole-operand guard could have hidden T087 if the outer `sizeof` used an expression operand. The grammar instead exposes a `type` field enclosing `decltype`. A focused lib test requires the nested suppression and a separate test keeps a complex written operand intact.
- An owner-wide S071 line match could have admitted the true parameter origin. The verifier binds the def byte as well as its line, and the archived subtractive control failed. The gate remains open.

## Size

Net weighted production growth is 386. New weighted test and data sizes include the Rust AST contract (146.5), lib controls (149), prune probe (69), controller (198), witness checker (50), prune comparator (25), transition checker (122), Python controls (107), C/C++ witnesses (27/20), additions/controls manifests (35/17) and S3b summary (361). Sizes use `python3 scripts/file_size.py`. The budget excludes tests/data.

## Controller-only gates

The task forbids cargo, Prism and memguard in this sandbox. The fresh native base RED, candidate positions, lib/AST/alias/prune suites, release builds, consumer/intervention parity, full Python selection with the two Java helper variables and native span probe, certification, L2, replay, 13 L3 lanes and Tier-A matrix/quick are all **pending**. The successful local Python selection does not cover these gates. The prune missing-pair inventory is pending on both products. No altered obligation or native pass is inferred. Commands, expected counts, attempt custody and stop conditions are in [S4A-REPORT.md](../S4A-REPORT.md) and [controller.sh](controller.sh). Current-main integration and the full workspace suite remain pending before merge to main.
