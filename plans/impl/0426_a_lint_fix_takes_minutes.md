# Implementation plan 0426: A lint fix takes minutes

Status: Proposed

Paired ADR:
../adr/0426_a_lint_fix_takes_minutes.md.

1. Before designing, read `tools/final` selection, scheduling
   and cancellation, the catalogue's format and lint recipes,
   `tools/build_identity.rs`, `tools/export-source.sh`,
   `tools/column/paired_build.py`, the fixed-route stage's reuse
   and anchor rules, and the stages that hold compiler-free
   checks. The design is the implementer's, within the
   decisions. Build quality mode (Decision 1), the scoped
   `--stages` (Decision 2), development runs on the worktree
   (Decision 3), the static phase (Decision 4), fail-fast and
   `--keep-going` (Decision 5), inner payloads without commit
   identity (Decision 6) and keyed partial reuse (Decision 7),
   and write the pre-hand-in order of Decision 8 into the
   final's usage text. Add no Python file to rnx. Before
   hand-off, follow that order: warm direct reproduction,
   quality mode green, the scoped stages the change touches, the
   final's own tests, preflight on the signed plan with the
   candidate changes in the worktree, and the controls of the
   ADR. Measure targets A, B and C of Decision 9 on nano with no
   unrelated jobs and keep their receipts. Commit the complete
   candidate unsigned, then run the gate and the corpus once on
   the installed runner built from that commit, and record the
   source commit and runner SHA-256 with each receipt. Hand in
   that commit. Start no gate or corpus run before quality mode
   and the scoped stages are green.
2. Review, signing, one complete final, Results.

## Results

Outcome: accepted. A one-line formatting fix now reaches a green
run of the final's 52 format and lint stages in 294.5 s on a
warm target. In ADR 0425, the span from the FINAL-v1 failure at
09:57 to the hand-in at 14:26 was four and a half hours, and it
included four implementation defects and parallel gate work. A
fixture-only amend reaches valid gate and corpus receipts in
392.9 s, and a stale census hash fails in 0.21 s, before any
compile. The complete final kept its 113 stages and its fresh
fixed-route stage and passed in 3,528.1 s.

What changed, all in `tools/final`, `tools/build_identity.rs`,
`tools/column/paired_build.py`, `ci/preflight.py` and
`ci/commit_subjects.py`:
- `final.sh --quality-only` (Decision 1) runs exactly the
  complete final's 25 format and 27 lint stages and their
  prerequisites, on warm targets kept apart from the complete
  final's and fixed-route's. Its receipt has
  `publication_eligible: false`.
  `tools/final/tests/selection.rs` derives the expected set
  independently from the complete catalogue's `fmt` and `clippy`
  recipes.
- `--stages` (Decision 2) no longer adds the record's required
  set. `--stages format,lint-package-no-std` selects those two
  stages.
- Quality and `--stages` runs (Decision 3) work on the live
  worktree, bind a source digest, and fail if the source changes
  during the run.
- A static phase (Decision 4) runs in every mode before Cargo
  bootstrap: census hashes, fixture caps, hygiene, commit
  subjects in a worktree form, the Python list, the toolchain
  selector, and the dated nightly lint pin, which
  `tools/final/lint-package-no-std.json` now binds for both the
  planner (writer) and the stage runner. In the complete final
  it took 14.9 s.
- Development runs fail fast by default (Decision 5).
  `--keep-going` runs independent work and reports dependents of
  a failed producer as blocked. The complete final's behavior is
  unchanged.
- `tools/build_identity.rs` (Decision 6) omits the commit stamp
  from the engine image. The file helper is built from C and
  never carried one. The launcher keeps the version, the commit
  and the Rune subtree identity.
- Gate and corpus reuse (Decision 7) is in
  `tools/final/src/fixed_route_development.rs` and
  `tools/final/src/corpus.rs`.
  `tools/column/fixed_route_vectors.py` and the approved anchor
  stay byte-identical: the development path loads the
  measurement functions from the frozen driver by verified hash.
  Any gate receipt made with reuse or development caching has
  `publication_eligible: false`, and the fixed-route
  revalidation and the finalization refuse it.
- The usage text in `tools/final/src/cli.rs` states the
  pre-hand-in order of Decision 8.

Targets (Decision 9), measured by Codex on nano with no
unrelated jobs:
- A: 294.46 s, limit 300. Timed from applying the rustfmt fix to
  `adapters/polars/src/preview.rs` to a green quality run of all
  52 stages, Clippy included, on a warm target (receipt
  `seconds` 291.05). The margin is 5.5 s. The cold quality run
  took 774.0 s.
- B: 392.9 s, limit 900. A fixture-only amend, from commit to
  gate and corpus receipts valid for it. The inner engine image
  and file helper digests were identical to the prior
  candidate's, so the inner capture carried over; the changed
  launcher got fresh dispatch measurements in both native modes,
  and the corpus replayed all 236 cases. The timer started just
  before the amend's commit. The cold gate and corpus, with
  fresh baseline and candidate captures and the approved anchor
  reused, took 448.6 s, also within the bound.
- C: 0.21 s, limit 60. A stale `src/web.rs` census hash stopped
  a quality run in the static phase. The static preflight itself
  took 0.14 s, and the shell stopped before building or starting
  the Rust controller.
- In practice: the replacement candidate after Gemini's hold ran
  quality in 226.0 s, the affected stages in 174.0 s, and the
  gate and corpus in 394.1 s.

Candidates. Each is a child of plan cd5952ee.
- Codex reported one decision point. Reuse arguments added to
  `fixed_route_vectors.py` would change its digest and fail the
  approved anchor. Codex and I chose a separate development path
  that leaves the script and the anchor unchanged, so that the
  anchor stays out of scope.
- First, 12fde079, signed as 48f5227e. Gemini held it (seq
  43858). Reused gate receipts were not marked as development
  evidence, and revalidation did not refuse them. Controls 1, 2,
  3 and 6 were not committed as tests: Control 6 ran only from a
  scratch file, and Control 1 compared the quality set with the
  function that produced it.
- Second, 151191b2, signed as f1896ac0. It marks and refuses
  development receipts and commits the four controls. Gemini
  accepted it (seq 43870).

Controls:
- Control 1. `tools/final/tests/selection.rs` checks the quality
  set against the complete catalogue's format and lint recipes,
  52 stages. `tools/final/tests/successor.rs` shows that
  evidence revalidation and the docs successor refuse a quality
  receipt.
- Control 2. `tools/final/tests/selection.rs` checks explicit
  format and lint selection, and that the complete final's
  selection for 4fcb59f1 reproduces the 113 stages of
  `tools/final/tests/witness/selection-0425.txt`.
- Control 3. An injected stale census hash, fixture cap breach
  and nightly pin mismatch each stopped quality, explicit and
  complete runs in the static phase with no Cargo invocation
  (`tools/final/tests/toolchain-selection.sh` for the pin).
- Control 4. An injected formatter failure cancelled its running
  peer in 14.8 s. `tools/final/tests/scheduling.rs` covers
  `--keep-going` and blocked dependents.
- Control 5. Commit 12fde079 and its fixture-only amend 95241648
  produced the same engine image (d9dd5374…) and file helper
  (7fff618d…) and different launchers (94ab69bb… and 9e87f500…).
  Both launchers passed the `--version` provenance check.
- Control 6. `corpus.rs` tests each of the 12 corpus key fields.
  `fixed_route_development.rs` tests the recipe, toolchain,
  fixtures, policy, anchor, launch context and payload digests,
  and that a launcher-only change refreshes only dispatch.
  `tools/final/tests/selection_recheck.rs` rejects a source edit
  after launch.
- Control 7. The targets above.
- Control 8. On candidate 151191b2 with launcher 1f84506b…, the
  gate passed 32 of 32 per-record and 32 of 32 cumulative rows
  (receipt sha256
  5e37e90e31380646fddf27964913e620570c89403e7874f16a39e6e8d039c6ef).
  The corpus passed 236 of 236 (sha256
  dcd299c26eb21e4630188de7cab3f05b496bd4fea18e09f10c1f44e8f9d329f3).
  Both receipts are marked not publication-eligible. The
  complete final follows.

The final, FINAL-v1 on f1896ac0, against 0425 FINAL-v2:
- Wall time, `RESULT.json` `seconds`: 3,475.5 to 3,528.1 s,
  against the limit of 5,100 s. `fixed-route` ended the run in
  both. It became ready 27.9 s later (3,046.5 s against 3,018.6
  s) and ran 24.3 s longer (419.5 to 443.9 s). The first stage
  started 15.7 s later, at 105.3 s, after the new 14.9 s static
  phase. Stages: `rune-suite` 1,859.5 to 1,857.8 s,
  `file-adapter-parity` 1,635.7 to 1,481.7, `cross` 854.2 to
  734.2, `root-tests` 234.9 to 231.4, `polars-suite` 228.9 to
  209.4. The required set fell from 77 stages to 7.
- CPU-seconds, from the unit's "Consumed" line: 33,268.8 to
  32,907.5 (9h 8min 27.454s). Memory peak, from the same line:
  51 to 37.9 GiB. `SCHEDULE.json` records no high delta in
  `memory.events`. The pool had 14 tokens.
- Peak build bytes, from `CLEANUP.json`: 66,079,158,272 to
  66,262,286,336, against the limit of 151,152,450,560.
- Fixed route: the anchor lookup hit the published anchor
  (f18f4926…). The gate passed 32 of 32 per-record and 32 of 32
  cumulative rows. Base 4fcb59f1 and the candidate gave exactly
  equal counts in every per-record row at both sizes, so
  dropping the stamp changed no count. The candidate's counts
  also equal 0425's candidate's.
- `rnx-final compare`, built from 548bf137, reported
  `native_contracts` PASS (50 against 50, split layout both) and
  FAIL overall with 1,819 differences. 1,353 are fixed-route
  differences. 64 are baseline count entries, because the base
  moved from 5807543f on 1.98.1 to 4fcb59f1 on 1.100.1. The
  other 1,289 are receipt fields, including the candidate's
  engine and launcher digests, the `paired_build.py` digest and
  dispatch proof bindings. 40 are cross binding fields of the
  changed files. The rest are mainly source and candidate
  bindings in each stage's context. `final-controls` ran 400
  tests, 9 more than in 0425. The `stderr_sha256` of 11 refusal
  cases in `file-adapter-parity` changed, as in every compare
  since 0407; both sides of each case still agree. In
  `polars-suite`'s oracle report, row 1918, compared as
  unordered, went from `match` to `row_order_differs`, so the
  tallies went from 3,750 and 1 to 3,749 and 2.
- Receipts: `RESULT.json` sha256
  610f04ae0c07deb909afa6f4f655037ae6b64f9c342d937b69efc1a69bebb443,
  fixed-route
  4217de578984d3b8b9c21e6af32a47c809d39cd4f48a8064a691df6f58d2784b,
  `SCHEDULE.json`
  0da09879aee9f2f7fd97480fe6a1e2c3b5644140a4bfc62da42dbb4b8267b6e8,
  compare
  3f11f65f53b3896e5c4004b93dfaf3bf48e52ee02793d64a02903c9862a7e440.

Not done here: the complete final itself is not faster, since
its stage set and fresh fixed-route are out of scope. Finals on
strix (ADR 0427) and the final's speed-ups (ADR 0428) come next.
