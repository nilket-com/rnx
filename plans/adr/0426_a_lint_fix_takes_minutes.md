# ADR 0426: A lint fix takes minutes

Status: Proposed

Base: published 4fcb59f1 (ADR 0425).

## Problem

1. In ADR 0425, a formatting failure in the complete final took
   four and a half hours to turn into a signable candidate
   (09:57 to 14:26 on 2026-12-08). rustfmt itself needs about
   three minutes for every manifest. The user called this
   unworkable.
2. There is no quick way to run what the final checks for format
   and lint. Before hand-off, fmt and Clippy ran for rnx and
   rune only. The final runs 25 format and 27 lint recipes over
   every manifest, so the gap showed up only 12 minutes into a
   complete final.
3. A scoped run cannot stay scoped. `final.sh --stages` adds the
   whole record's required stages to the named ones
   (`tools/final/src/selection.rs`, the `info["required"]`
   union), so the 52 requested format and lint stages became 89,
   including `cross`, `rune-suite` and `file-adapter-parity`.
   Each of five retries took 1,911 to 3,258 s.
4. Cheap checks fail late. A stale hash in
   `tools/verify/fixtures/census_manifest.json` needs no
   compiler, but it surfaced after 15 minutes inside `cross`.
   After a failure, the run still waited for running stages such
   as `rune-suite` before it stopped (31m51s).
5. Any amend forces fresh measurements.
   `tools/build_identity.rs` compiles the commit identity
   (`$Format:%H %T$`, with the Rune subtree) into the binaries,
   so a fixture-only or lint-only amend changes the binaries'
   digests. The gate's two runs then rebuild both sides, capture
   under Valgrind again, and replay the 236-case corpus, even
   when no measured code changed.

## Decision

1. Quality mode. One entry of `final.sh` runs exactly the format
   and lint recipes of the complete final's catalogue, for every
   manifest the complete final covers, plus only their true
   prerequisites (fetches, generated inputs). It may reuse a
   persistent warm target, kept apart from every target
   directory of the complete final and of `fixed-route`, so a
   warm run cannot reach a publication build. Its receipt is
   marked not publication-eligible. A test keeps its recipe set
   equal to the complete final's format and lint set, so a
   recipe added to one is added to both.
2. `--stages` runs the named stages and their prerequisites,
   without the record's required set. Its receipt states its
   scope and is not publication-eligible. The complete final
   keeps the required set and its stage list unchanged.
3. Development runs work on the actual worktree. Quality mode
   and `--stages` accept a signed plan with staged or unstaged
   work, or an unsigned candidate commit. Each binds a
   fingerprint of the source it ran on and fails if that source
   changes during the run. Publication keeps its clean, signed
   implementation identity.
4. A static pre-phase runs in every run mode, including the
   complete final, in the controller before cargo bootstrap and
   before any stage compiles, including `ci/execute_guard`. It
   runs every check that needs no compiler: census manifest
   hashes, fixture byte caps in `ci/data_consumers.json`,
   hygiene, commit subjects (in a form that works on a
   development worktree), the Python list, the live toolchain
   selector control, and toolchain routing such as a declared
   nightly lint writer against the toolchain it invokes. It
   fails in seconds. The stages keep their own checks and
   receipts, so the complete final's 113-stage catalogue is
   unchanged. The implementer reads the stages to find each
   check that qualifies. `--revalidate` and other receipt
   readers are unchanged.
5. Non-publication runs fail fast: the first failing stage
   cancels running and pending stages. A `--keep-going` option
   instead runs all independent work and reports every failure
   in one pass; a stage whose required producer failed is
   reported as blocked and does not run. The complete final's
   behavior is unchanged.
6. Measured inner payloads carry no commit identity. The engine
   image and the file helper are built without the commit stamp
   of `tools/build_identity.rs`, so two commits that differ only
   outside measured sources produce byte-identical payloads
   under the same recipe. User-visible version and worker
   identity and the archive provenance stay, in the launchers.
   Before attributing a digest change to the stamp, the
   implementer verifies the exact linked outputs.
7. Pre-hand-in gate and corpus reuse. The key covers the inner
   payload digests, the build recipe, the toolchain, the gate
   fixtures, the host and measurement context, the policy and
   the anchor; for the corpus, also its cases and flags, its
   baseline, the oracle, the corpus harness and the launcher.
   Reuse is partial and never replaces a measurement that
   changed:
   - Inner captures carry over only when the payload digests and
     their own binding match.
   - A changed outer launcher gets fresh installed-dispatch
     measurements in both native modes and fresh direct-output
     cross-checks, and the gate is rescored under the same
     policy.
   - The corpus carries over only on a full hit of executable
     and corpus inputs. When only the launcher changed, it is
     replayed against the existing pinned oracle (about 6 s).
   - The source-only and toolchain-shift runs share one
     candidate build and capture when the candidate's recipe,
     policy, digest and capture key are equal. Each keeps its
     own baseline receipts and role bindings.
   The complete final's `fixed-route` stage stays fresh.
8. The pre-hand-in order, in the implementation plan: reproduce
   a failure directly in a warm target; run quality mode until
   it is green; run the scoped stages the change touches; then
   run the gate and the corpus once on the commit to be handed
   in. A replacement hand-in needs fresh measurements only for
   the parts of the key in Decision 7 that changed.
9. Declared targets on nano with no unrelated jobs, measured in
   the Results:
   - A: a one-line formatting fix in an adapter, from edit to a
     green quality run, Clippy included, on a warm target, in at
     most 5 minutes. The cold run is reported.
   - B: an amend that changes only a fixture outside the gate's
     measured inputs and the pinned corpus, from commit to gate
     and corpus receipts valid for the new commit, in at most 15
     minutes, starting from the prior candidate's warm release
     target. The cold case is reported with its bound.
   - C: a stale census hash fails a quality or scoped run in at
     most 60 seconds.
   A missed target goes to the user with the measurement.

Out of scope: the complete final's stage set, its fresh
measurement in `fixed-route`, the bands and the anchor; finals
on strix and the final's own speed-ups (the next records). One
candidate, a gate run on it and one complete final under the
5,100-second deadline in `plans/impl/0338-final-limits.json`.
The Results compare the final's wall time, CPU time, memory peak
and build bytes with 0425's FINAL-v2.

## Controls

1. Quality mode's recipe set equals the complete final's format
   and lint set, every manifest included; its receipt is not
   publication-eligible, and the complete final and publication
   refuse it as evidence.
2. A selection test: `--stages` with format and lint names
   selects no stage outside their prerequisite closure, and the
   complete final's selection for 0425's paths still selects the
   same 113 stages.
3. An injected stale census hash, an injected fixture cap breach
   and a mismatched nightly lint writer fail in the static phase
   before any compile, in quality mode, scoped runs and the
   complete final.
4. An injected failing stage cancels the rest of a scoped run.
   With `--keep-going`, all independent stages run, every
   failure is reported, and dependents of a failed producer are
   reported as blocked.
5. An amend test: two commits that differ only in a file outside
   measured sources produce identical engine image and file
   helper digests under the same recipe. Their outer launchers
   differ, keep the version, worker and archive provenance, and
   get fresh dispatch measurements and a corpus replay.
6. Reuse tests: a changed payload digest, recipe, toolchain,
   gate fixture, host or measurement context, policy, anchor,
   corpus case, corpus baseline, corpus harness, oracle or
   launcher each forces a fresh measurement of exactly what it
   affects. A development run fails if its source changes
   mid-run.
7. Targets A, B and C measured on nano, with receipts.
8. The gate on the candidate, the corpus in both native modes,
   and one complete final pass.
