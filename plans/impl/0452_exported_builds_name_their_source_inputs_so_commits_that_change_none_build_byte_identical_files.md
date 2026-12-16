# Implementation plan 0452: Exported builds name their source inputs, so commits that change none build byte-identical files

Plan:
plans/adr/0452_exported_builds_name_their_source_inputs_so_commits_that_change_none_build_byte_identical_files.md.

## Steps

1. Baseline. On the published base 71a663ae, reproduce the
   inventory's exported pair once on nano with its frozen
   recipe: the base and scratch commit 323dd242, taken from the
   inventory's retained repository or recreated by its setup
   script and checked against that hash, built cold, giving the
   499 differing bytes of the installed runner and the equal
   engine image and file helper. Record every consumer of the
   identity that Problem 5 names, with its file and line, in rnx
   and in the rnx-bench followers.
2. Design note before any product edit, for review. It covers
   the version line and its aliases; the provenance states and
   their constructors; each artifact's manifest and the class of
   every entry; the framing and order of the ID; both coverage
   passes, with where the nested engine's dep-info is captured;
   the canonical form of the identity code; the digest and its
   tag; the receipt's format, location, verifier and the trust
   source of each check; the worker compatibility ID; the gate's
   development stage and how fresh, warm and shared builds carry
   the receipt, including when a reconstruction the verifier
   owns may be kept and rechecked for the same commit, recipe
   and bytes, with no warm cache validating itself; the
   swapped-wrapper negative control of
   `export-cargo-home-repro.sh`, kept apart from accepted
   exports; the carry-forward verifier and its decision receipt;
   how the next timing follower records and checks receipts,
   with historical followers left untouched; and the tests of
   the Controls with their files.
3. Controls frozen before the product changes, in a test-only
   commit on 71a663ae: the pairs, plants and faults of Controls
   1 to 4 and 9 with their expected outcomes as the accepted
   design note states them, and the outcomes of Controls 5 to 8
   recorded from the base where the base can express them.
4. The change and its controls. Develop on nano; quality and
   scoped checks, the affected library tests, the release
   metadata test and full runs of `export-repro.sh` and
   `export-cargo-home-repro.sh` pass before the gate, then the
   fixed-route gate and the corpus in both modes on nano.
   Hand-off is the complete unsigned candidate commit with the
   command and result of every check.
5. Demonstration on the candidate, on nano: each pair of Control
   1 built cold through the installed export route, compared as
   whole files, with both receipts verified as Decision 6
   states.
6. Review, signing, one complete final on nano, Results.

## Results

Outcome: accepted. Line two of `rnx --version` now reads
`rune 0.15.0 (runner=rnx-v1-sha256:R engine=engine-v1-sha256:E
source=S)`. R and E are full SHA-256 source-input IDs, and S is
one of `verified-export`, `checkout-clean`, `checkout-dirty` and
`unknown-dirty`. The line names no commit. A commit that changes
no declared input now builds the same installed runner, engine
image and file helper, byte for byte. Before this record, adding
one blank line to a plan changed 499 bytes of the installed
runner (Step 1). On the candidate, a plan-only commit, a
final-tool-only commit, a `rune/README.md`-only commit and the
same commit exported at two paths under two enclosing
repositories each built identical files. Their verified receipts
were identical outside the provenance block, and for the same
commit at two paths even the provenance matched. `rnx-final
export carry` now decides whether a score may carry to another
commit. No
score was carried in this record, and it took no timing.

The candidate follows the design note accepted by both reviewers
(DESIGN.md 6203b3df):
- Declared inputs (`tools/identity/inputs.tsv`, `inputs.rs`,
  `sha256.rs`). Each manifest row has a role set (R, RE, REH, H
  or E), a kind (source or recipe), a Git mode and a path. Rows
  must be sorted and unique. A link, an escaping path or a mode
  that differs from the file refuses the build. An ID is a
  domain-separated SHA-256 over the framed rows of its role and
  the recipe. The runner's ID also covers the engine and helper
  IDs, and the helper's covers the engine ID. Plans, the final
  tool, `rune/README.md` and integration tests are outside every
  manifest. `tools/build_identity.rs` is hashed with the
  archive's expanded marker restored to its literal token. The
  build uses an in-tree SHA-256 (Decision 11). A test checks it
  against the published vectors and every split of messages
  around the block boundaries, and the controller recomputes
  each projection with `sha2` and refuses a disagreement.
- Build and provenance (`build.rs`, `tools/build_identity.rs`).
  The build script checks the manifests before compiling and
  emits the version line and the worker ID. A private
  constructor builds each provenance state. An unexpanded copy
  without its own `.git` is `unknown-dirty`, and an expanded
  marker with a missing, damaged, crossed or mismatched proof
  refuses the build. No parent directory is searched.
- Worker handshake (`src/worker.rs`, `jupyter/src/worker.rs`).
  The ready message carries `worker-v1-sha256:` plus a projection
  of the shared inputs with no feature set. Both packages
  compute it with the same `tools/build_identity.rs`. The kernel
  checks the protocol first, then the worker ID, and refuses a
  mismatch with its error.
- Export driver (`tools/final/src/export.rs`, `export_archive.rs`,
  `export_coverage.rs`). `rnx-final export build` regenerates the
  canonical archive, extracts it privately, and requires the
  extracted tree to equal the build source before and after the
  build. It refuses Cargo profile, target, wrapper and flag
  overrides in the environment and any Cargo configuration file
  above the source or in the Cargo home, and it fingerprints 14
  tools and the linker before and after the build. Two
  coverage passes follow. Every in-source path in the outer and
  nested dep-info, the C compiler's dependency output and each
  build script's declared inputs must be declared for the role
  that read it. Otherwise the build refuses with the stage, role
  and path, and issues no receipt. The receipt
  (`rnx-installed-export-v1`) holds the provenance block, the
  three IDs, the recipe and the length and SHA-256 of the
  installed runner, engine image and file helper. Issuing it
  requires the installed runner's version line to name the
  recomputed IDs and `verified-export`, and a probe that prints
  42 through the execution engine with the extracted engine and
  helper equal to the retained ones.
- Verification. `rnx-final export verify` rebuilds the commit cold
  in its own directory. It requires the whole receipt, the
  archive, the coverage evidence and each file to equal the
  reconstruction, comparing files by length, SHA-256 and a
  streaming byte comparison.
- Gate (`fixed_route_stage.rs`, `gate_inputs.rs`,
  `tools/column/paired_build.py`). The development stage no
  longer reads a commit from the version line. It verifies the
  candidate's export receipt as Decision 6 states. For
  descendants of the plan, the caller must name a controller
  pinned by SHA-256 that lies outside the export and its target.
  Fresh, warm and shared builds carry the receipt and its files.
  A same-source shared export that fails verification stops the
  gate rather than falling back to a new build. The production
  gate's scoring, capture rules and policy are unchanged.
- Carrying (`tools/final/src/export_carry.rs`). `rnx-final
  export carry` imports the signed freeze and score commits into
  a private bare repository with no template or inherited
  configuration. It requires an SSH signature from the caller's
  allowed signer, with the expected principal and fingerprint,
  and requires the score's first parent to be the freeze. It
  reads the evidence index from the signed tree at its frozen
  path and checks its digest against the caller's. It then
  checks every indexed file. Both sides are reconstructed
  independently. The receipts must be equal with only their
  provenance block removed. The installed runner, engine image,
  file helper, observer and witness must be equal in every byte,
  and the method inputs must equal the caller's. A patched
  observer is verified as a derived commit of its parent. The
  command writes `<check>-CARRY.json` (`rnx-score-carry-v1`)
  with CARRY or RESCORE. It refuses to start a decision when the
  file already exists at its initial check, and it publishes the
  file atomically. It does not exclude a concurrent writer, so
  each decision path needs a single writer.
- Caches and packages. The image package's engine inputs now
  include the three `tools/identity` files, and a test changes
  each identity input in turn.
- Tests. The frozen controls of Step 3 (`tools/final/tests/
  export_identity.rs` and `tools/final/tests/fixtures/0452`) run in
  the complete final with no adapter variable: Step 4 deleted
  their two `#[ignore]` attributes and added the test-only
  `export-test-adapter` binary.

The candidate's installed runner is 62,993,440 bytes (SHA-256
6aca6758), the engine image 29,319,128 (fae91eb2) and the file
helper 17,160 (7fff618d, unchanged from 71a663ae). Its IDs are
runner d6d81c8c, engine cff281d2 and helper cff4ca11.

Controls on the candidate:
- Control 1 (Step 5). Each pair below was built cold through the
  installed export route, and each side was verified
  independently. Every installed runner, engine image and file
  helper was identical across each pair and to the gate's
  candidate files. The README pair moved the Rune tree from
  9ec8c725 to 4d37d79a and kept every ID.

| Pair | Second commit | First receipt | Second receipt |
|---|---|---|---|
| Plan only | 6d641cab | 1116fc8c | 5e838f48 |
| Final tool only | 5baa5579 | 1116fc8c | cea777e2 |
| `rune/README.md` only | 0aecc970 | 1116fc8c | 42b148ed |
| Two paths, two enclosing repositories | 43b8a83e | 1116fc8c | 1116fc8c |

- Control 2. The 14 frozen rows of
  `tools/final/tests/fixtures/0452/inputs.tsv` each changed
  exactly the IDs the design assigns, in `source_id_projections`.
- Control 3. The proof faults (missing, truncated, Rune-field,
  crossed and wrong-revision) refused the build. A literal copy
  and a failed status check were `unknown-dirty`.
- Control 4 (Step 5). Unlisted reads refused coverage with the
  exact role and path: outer `src/outside0452.bin` (R), native
  `engine/launcher/installed/outside0452.h` (H), nested
  `engine/image/src/outside0452.bin` (E) and runner-only
  `src/main.rs` read by the engine (E). An escaping path and a
  duplicate row refused at preflight. None issued a receipt or
  artifact.
- Control 5. The Jupyter stages connect real default-feature
  peers. The kernel's identity tests accept the build's worker ID
  and refuse a different ID and protocol 2, each with its own
  error.
- Control 6. `tests/release_metadata.rs` asserts the new line and
  its aliases. `export-repro.sh` and `export-cargo-home-repro.sh`
  passed in full, including their path, repository and
  swapped-wrapper cases.
- Control 7. The development gate accepted fresh, warm and
  shared receipts that matched independent reconstructions after
  cache removal. It refused a wrong controller pin, missing and
  forged receipts, incomplete coverage observations, a stale
  runner with rewritten hashes and a source edited under a valid
  proof.
- Control 8. The cache-identity tests and the image-package key
  test passed in Step 4's rnx-project library run. The
  file-adapter parity tests passed in the scoped run.
- Control 9. `only_matching_verified_scores_carry` ran all 43
  frozen cases: the pristine and patched pairs carried, and the
  41 faults, including the forged scored receipt added at Step
  3, recorded RESCORE.

Feasibility, in the impl plan's order:
- Step 1. The cold export pair of 71a663ae and scratch commit
  323dd242 reproduced the inventory byte for byte. The installed
  runners differed in 499 bytes: 37 commit characters in
  `.rodata`, 442 in 26 `.llvm.` suffixes and the 20 build-ID
  bytes. Substituting those three sets reconstructed the second
  file with zero residual. Step 1 also recorded the identity's
  consumers in rnx and in the rnx-bench followers (STEP1.md
  fd0d4574).
- Step 2. DESIGN.md 6203b3df was accepted by both reviewers.
- Step 3. The controls were frozen test-only at 7ba31f43 on
  71a663ae and amended to 495d017d with the forged scored
  receipt case (STEP3-v2.md, STEP3-v2.sha256 df49d9d9). Both
  reviewers accepted the freeze.
- Step 4. The candidate's only edits to the frozen files are the
  two deleted `#[ignore]` attributes and the in-tree adapter
  fallback (frozen.diff 5d47a9c8). Before hand-off, the quality
  and scoped checks, the controller, fixed-route, export,
  file-adapter and toolchain tests, the proof faults, the release
  metadata test, the rnx, rnx-project and Jupyter library tests
  and both complete export scripts passed. The equivalence check
  compared the retained seed exports of f3330ae7 and 43b8a83e,
  both built with the updated binutils, and found all three
  artifacts and the coverage report identical (equivalence.json
  b1be6dec). Their archives and receipts differ, because the
  commits differ.
- Step 5. Controls 1 and 4 passed on the exact candidate
  (STEP5.md 51b6defd, RESULT.json aa6aae68).

The first scoped run failed in
`test_live_cache_and_anonymous_with_high_binding`, which the
`adr_0407_controls` controller check runs. Its fixture raised
"cache fixture precondition unmet after 3 GiB" while direct
builds ran at the same time. The candidate changes neither that
fixture nor `adr_0407_controls`. That test alone then passed.
Two rerun admissions in the same checkout refused before any
stage, because the failed run's stage drain was incomplete
(SCOPED-recovery and SCOPED-recovery2). A complete scoped run on
the identical commit in a fresh checkout, without the concurrent
direct builds, then passed. No threshold, scope or test input
changed.

Decision 9 holds the production gate's anchors unchanged. Claude
and Codex agreed one exception, for a host tool update. At 06:30
on 16 December 2026 nano's unattended security upgrades moved
binutils from 2.46-3ubuntu2.1 to 2.46-3ubuntu2.2. The changelog
entry (extract 7c5ced15) is CVE-2026-140038, which patches only
`gprofng/src/DbeSession.cc`. Six pinned tools changed bytes:
`ar`, `as`, `ld`, `nm`, `objcopy` and `readelf` (pins.log
0049dae7). The other ten native pins were unchanged. The first
candidate, f3330ae7, stopped before scoring because the approved
anchor names the old `nm`. The old packages were fetched with
`apt-get download` and extracted without installing. The old
`nm` hashed to the approved b0b94b82, and the new one is
9ab00387. Old and new `nm` gave identical output on all 28
symbol listings of the archived anchor and the seed trios with
the system libraries (compare.json 78a8a694), again with the old
tool on its own libraries (old-libs.json, the same bytes), and
the same way on the actual gate inputs (gate-nm.json 6b0a1a1e). All 28 role,
input, flag and output tuples matched before and after the
re-pin (pin-crosscheck.json 02e641d7). A tool-only recapture on
nano used the original approved runner, byte for byte, in a new
directory keyed by the new `nm` digest. All 32 cases matched the
approved capture in roles, counts, phases and per-function
tables (receipt d86796c7, capture 7b51e998). The candidate
re-pins the six tools in `tools/final/host-tools.json` and adds
`tools/final/nano-binutils-approval.json`, which binds the new
capture to the unchanged nano approval and to the new `nm`. The
original approval, its directory, the policy and the thresholds
are unchanged, and strix is untouched. A separate, unscored
rebuild of the anchor's source with Rust 1.98.1 differed from
the approved runner. The two binaries embed different Cargo
registry paths, so that comparison cannot isolate binutils, and
no score used it.

The gate, on nano, for 43b8a83e: all 32 per-record rows and all
32 cumulative rows passed (RESULT 316ab49b). With native code
off, W was unchanged and T changed only in dispatch, +36. With
native code on, setup changed by +36 in T and not at all in W,
and execution and growth were unchanged. That setup change is
the loader's, for three more relative relocations, with zero
residual. The corpus passed all 118 cases in each mode (931bba1c).

The signed candidate 369b0269 has the tree of 43b8a83e
(c830cf1f). The one complete final on nano, FINAL-v1 on the
signed 369b0269, passed all 113 checks in 3,511.2 s (RESULT
9c771eda). Its export of the signed commit produced the same
three files and the same three IDs as Step 5.
