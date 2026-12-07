# Implementation plan 0423: A file can run an aliased main

Status: Proposed

Paired ADR:
../adr/0423_a_file_can_run_an_aliased_main.md.

1. The census of Decision 5 on unedited d5727ddd, frozen and run
   before any product edit, then the admission of Decisions 1 to
   4 and the replay of Decision 6. Read the compiler's re-export
   path, the file runner, `FileModules::compile`, the async-root
   marking and the Bytes-return seal before designing; the
   design is the implementer's, within the decisions. Before
   hand-off run fmt, clippy for rnx and rune, the changed
   library tests, the route, async, cross and project tests,
   `file-adapter-parity`, preflight on the signed plan with the
   candidate changes in the worktree, the corpus in both modes,
   and the source inventory against the base. Add no Python file
   to rnx. Commit the complete candidate unsigned, including its
   controls. Run the scored gate on the installed runner built
   from that commit, record the source commit and runner SHA-256
   with the receipt, and hand in that commit. A replacement
   unsigned candidate requires a fresh gate.
2. Review, signing, one complete final, Results.

## Results

Outcome: accepted. A file whose root `main` is a public
re-export of a script function now runs on the new engine, on
every current route, exactly as a direct `main` would. File
admission takes the target from the compiler's existing
re-export resolution; the text scan `legacy_alias_entry_refusal`
is gone from the file runner and host-path verification.
Malformed entries report what the old engine reports. In the
reviewed Polars and Candle pair the shipped alias witness moves
from ADR 0421's terminal `compile_refusal(Import)` to one
`execution` event, so removing `--engine=legacy` (ADR 0424) no
longer loses it. The census and replay passed all 402 cells, the
fixed-route gate passed 32 of 32 per-record and 32 of 32
cumulative rows, and the one complete final passed all 113
stages. Its build-bytes peak is invalid, as below.

Admission (Decisions 1 to 4):
- `compile.rs` records the resolved public re-export target of
  root `main` through `Collector::set_file_reexport`, in the
  indexer's existing order: the re-export build is queued before
  any function body is lowered. The async-root marking and
  `PublicFileMain` key on that target, so the declaration's own
  convention picks the sync or async driver.
- `FileEntry` gains `ReExport { function, asynchronous }` and
  `Constructor`. `FileEntry::function` selects the entry for the
  runner, the checked `FileModules` path and host-path
  verification. The checked path refuses an async entry, as it
  does for a direct `main`. The Bytes-return seal starts from
  the resolved target.
- A target with no script body is classified through the unit: a
  constructor gives `Constructor`, whose run reports the old
  engine's "Missing function with hash"; a constant leaves the
  ordinary missing-entry error; anything else becomes a
  locationless `MissingFunctionHash` compile diagnostic.
- `src/config/execution.rs` keeps its helper. `--engine=legacy`,
  ADR 0421's refusal, the private resume, the eight
  `vm_boundaries` rows and the cross Rust shape inventory are
  unchanged.

Census and replay (Decisions 5 and 6). The census froze 36
inputs and 402 launch cells on unedited d5727ddd before any
product edit: 19 expected executions, 8 ordinary terminal entry
errors, 6 compiler diagnostics and 3 bodies that stay refused;
33 inputs run on both stock and pair routes, 2 only in the pair
and 1 only on the test-support product. Each cell ran through
ADR 0422's stock or Candle and Polars oracle with native code
off and on. The survey found no original shipped or corpus
source with a re-exported `main`; every case is a deliberate
witness or control. The baseline and the candidate replay each
passed 402 of 402 cells. 204 cells moved to one `execution`
route: 100 from `legacy_refusal` on the installed and retained
routes, 70 from `compile_refusal` in the pair (direct app and
manager) and 34 from the bare runner's legacy path. 12 cells
that already ran on `execution` kept it, and the rest kept their
published route.
- The checked paired positive, an aliased `sort-options` form,
  runs on `execution` and matches the oracle. The aliased
  unenrolled-operation body stays terminal in the pair without
  its marker.
- `rnx_test::test_pending` behind an alias still falls back
  before effects with `Native`, as the direct `pub async fn
  main(_) { rnx_test::test_pending(5).await }` does on both base
  and candidate; the alias adds nothing. The shipped
  `time::sleep(1).await?` alias runs on the new async driver.
- Claude ran nine more forms on the candidate's bare runner
  against the stock oracle in both native modes: arguments, a
  two-hop chain, a constant, a struct, a function of the wrong
  arity, a private item, a private `use`, an `Err` result and a
  missing target. All nine matched in exit, stdout and stderr
  byte for byte.
- Receipt sha256: frozen matrix
  2726fe81f05471dc22028b9ff8e768ed28f091de78a6adb3ffa82d3a8fab6f0a,
  baseline
  273785aa588f7d8cd99caffa7690c91313ca69193d863014128a42143cdb6caa,
  replay
  1d298d3d6e4a17465800cdcbd0724bb1f83ac8fe0d54cf5610bbe303cbc65d6a,
  route changes
  f4ef5d80a70bc1e377fa24c12a2ae1858980063b4be0f772d7af5df22df02680,
  manager-map pass
  dedf505ddd676e9f6bd24fa962757c7f3bb759bb5eb9eaa3c811b3206ac18755.

Controls:
- Controls 1 and 2. The census and replay above.
- Control 3. The permanent witnesses: `tests/routing_cli.rs`'s
  re-export cases now expect `execution`, including the two-hop
  chain; `tests/async_execution.rs` adds the shipped async
  alias; `engine/image/tests/project-scalar-methods.sh` adds the
  checked paired alias, moves the paired and retained alias
  witnesses to `execution` and keeps a separate still-refused
  `CallClosure` form for the retained `legacy_refusal` witness.
  The two Rust test files passed in the final. The final does
  not run the project script; Codex ran it standalone from the
  signed checkout 16c62274 with the candidate's installed
  manager, the Candle and Polars oracle used by the replay and a
  hash-verified MiniLM model, and it passed (seq 43445; log
  sha256
  b9064ce65cd9519fbd0b2ce2e3371fbe80d55afdbd4fe3c98a79dc3b7d55fdc7,
  artifact manifest sha256
  9bec355c882aa6e439e260911206c7bba1c86635205faa7f931859fc125efb46).
  Its retained refusal witness recorded `legacy_refusal` with
  category `CallClosure` in both native modes. Codex reports
  that a first attempt stopped at the project lock because the
  manager refuses `CARGO_BUILD_JOBS` in its environment; the
  passing run used the manager's default environment and the
  unedited script.
- Control 4. The source inventory keeps the eight
  `vm_boundaries` rows and five test-oracle entries (receipt
  sha256
  b618f1be10798f8faa5cf5b75957e4f69785af93c1fa16f8255f5165a94dbb18),
  and the final's cross inventory shows no change to the Rust
  shape list.
- Control 5. The candidate-bound gate passed 32 and 32 with no
  pinned function changed, on the runner built from 3de3090e
  (sha256
  0de31f884279f937adff9e53dabcaa8dc0078897dd209dbffdd58f375d11b540,
  receipt sha256
  404d49604be63efa4bf8aad465b839d86fe632c2ec7c2193935c706828d26683).
  The pinned corpus passed all 236 comparisons on that runner
  (receipt sha256
  c71b51175f943cbdb5c0de0b902873605e0c71f1bca5be8a39805d7459864b4a).
- Control 6. The final, below.

Disk cleanup during the final. The final ran from 15:52 to 17:02
on 2026-12-07. At the user's request for more disk headroom,
Claude deleted the stale default project cache
`~/.cache/rnx/assemblies` (109 GB) at about 15:57, and Codex
archived, verified and deleted its own scratch for records
through 0421 between 16:01 and 16:53. Free space went from about
146 GB to 449 GB on the filesystem the final builds on. The
final records its build-bytes peak as free space at start minus
the lowest free space it samples, so this run's `CLEANUP.json`
build peak, 6,175,334,400 bytes, is not a measurement of the
final's builds. The user ruled on 2026-12-07 to accept the run
with that field named invalid. The change adds no build target.
The previous valid peak, ADR 0422's, was 66,480,672,768 bytes
against the 151,152,450,560-byte limit.

The final, against 0422 FINAL-v1:
- Wall time, `RESULT.json` `seconds`: 3,513.4 to 4,222.9 s,
  inside the 5,100-second deadline. The cleanup ran during the
  final; stages that read and write the same filesystem took
  longer, among them `rune-suite` (1,575.3 to 1,919.5 s),
  `file-adapter-parity` (1,328.4 to 1,716.0 s), `root-tests`
  (206.1 to 330.2 s) and the `cross` host-path timing (19.90 to
  33.24 s). This run does not isolate their cause.
- CPU-seconds, the unit's "Consumed" line: 34,962.8 to 37,282.8
  (10h 21min 22.784s), 1.066 times. Memory peak, the same line:
  45.7 to 32.7 GiB. `SCHEDULE.json` records no `memory.events`
  high delta. Pool 14 tokens.
- Build bytes peak: invalid this run, as above.
- Fixed route: the anchor capture hit the verified published
  anchor (0.31 s). Within this final the candidate equals its
  base in 18 of 32 observations. With native code on, every kind
  except `shared_rows` took 10 more dynamic setup instructions
  at both cuts, all in libc's `__memcmp_avx2_movbe`. No `rnx`
  counter moved. The gate passed 32 of 32 per record and 32 of
  32 cumulative.
- `rnx-final compare`, built from 16c62274, reported
  `native_contracts` PASS (50 against 50, split layout both) and
  FAIL overall with 1,909 differences. Of these, 1,492 are
  fixed-route receipt fields and 32 are fixed-route count
  comparisons across the two finals. Another 25 are cross
  receipt fields: 24 source and binding digests and the
  host-path `elapsed_seconds`. The remainder are 9 stage
  environment fields, 13 `file-adapter-parity` receipt fields,
  and stage contexts, executable digests and other identity and
  binding digests.
- `polars-suite`'s oracle report went from 3,749 to 3,750
  matches and from 2 to 1 `row_order_differs`: row 1918,
  `LazyFrame::unique_generic`, is compared as unordered and
  returned its three rows in a different order in each final;
  `unique` keeps no row order by default. `root-tests` discovery
  records the renamed `tests/routing_cli.rs` test,
  `entry_reexports_run_directly_and_missing_entry_is_terminal`.
- `rune-suite` passed 2,310, 2,051, 634, 2,440, 6, 4, 4, 8, 2,
  4, 2 and 5 in command order, the same as 0422's, with 275
  ignored in the first. `root-tests` passed 781 tests in 63
  binaries, as in 0422.
- `file-adapter-parity` kept its 148 cases with the same exits
  and statuses. The same eleven error cases as in 0422 have new
  stderr digests: nine compare their arms byte for byte within
  each final, and the two paired rows check the diagnostic's
  content and route. The peak child resident set went from
  7,655,604,224 to 7,788,572,672 bytes.
- The required set went from 91 stages to 17 with the touched
  paths. All 113 stages ran and passed in the complete final.

Process. The user ruled on 2026-12-07 that the aliased-entry gap
is fixed before `--engine=legacy` is removed, and accepted
losing the flag's invalid-cache bypass in ADR 0424 (Codex scope,
seq 43376). Codex scoped this record (seq 43383). Plan 7c404a0b
was held by Codex (seq 43392) to freeze the full replay with a
checked paired positive, pin the paired diagnostic envelope and
keep the final's deadline; Gemini accepted it (seq 43394) with
three notes. Re-signed as f6164028, it was accepted by Codex
(seq 43404) and Gemini (seq 43407). Codex handed in 3de3090e
(seq 43414). Claude signed its tree unchanged as 16c62274, and
Gemini accepted the signed candidate (seq 43419). Codex's
scratch cleanup is archived with verified restore snapshots (seq
43426). Codex accepted the Results 3bf3d3d5 (seq 43435). Gemini
held them (seq 43438) because Control 3 claimed the project
script passed in the final, and asked for the `polars-suite` and
`root-tests` differences; Codex then ran the script standalone
(seq 43445). Next is ADR 0424: remove `--engine=legacy` with the
census of Codex seq 43376.

Final: FINAL-v1 ran on 16c62274cb4261df30b97f4445bbaba1f5a3ccaf
and passed all 113 stages in 4,222.9 s. Comparison receipt
sha256
89677966c569af4bb6a359a7e2db5535dd5af8a279815dfaee16404f626314d2.
fixed-route/RESULT.json sha256
8d4de69e0c897bcacec9899fd9855da22944ec999884b8c02b6c9719035a4200.
file-adapter-parity/RESULT.json sha256
4be99fcbff8396fea7efbb3b187dea88a64d0913a27ea5531ce725ce71f44810.
SCHEDULE.json sha256
835b83c624162b2911e5a5d1ab51f27f63442ac689f56a4ba5be5696c0e8072d.
RESULT.json sha256
4807f480b778c7403b2e9f14d15d16b002052a6009dcd611a503925397786030.
