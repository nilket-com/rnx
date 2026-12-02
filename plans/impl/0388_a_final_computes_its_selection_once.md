# Implementation plan 0388: A final computes its selection once

Status: Proposed

Paired ADR: ../adr/0388_a_final_computes_its_selection_once.md.

1. In tools/final/src/selection.rs, add a recheck of a pinned
   selection that verifies only the items of Decision 2, with an
   inner form that takes the policy directory so a test can
   change a scratch copy, and a finalization that uses it and
   requires the written SELECTION.json to match. The standalone
   check_selection, finalize and finalize_with keep full
   recomputation.
2. In tools/final/src/controller.rs, route the default
   check_selection and finalize hooks, which the live controller
   inherits, to the pinned forms.
3. Add tools/final/tests/selection_recheck.rs with Controls 1
   and 2. The git stand-in runs in a child test process, since
   child::git_command resolves git through PATH, so no test
   changes the environment of its siblings.
4. Before hand-off run the final tool's controls, its format and
   Clippy checks, the Python list check and preflight, off nano.
   Commit unsigned on the signed plan.
5. Review, signing, one complete final, Results.

## Results

Scope: within a final, the controller computes the selection once, at
the start, and pins it for the run. The checks before and after each
stage and at the end now verify only what can change during a run: the
selection's schema and canonical root, that the checked-out commit is
the candidate, a clean publishable tree for a final, the digest of the
checkout's files, the digest of the controller's policy, the written
SELECTION.json, and the tools the selected stages require. Before the
next stage starts, a missing SELECTION.json stops the run. Any
difference stops the run as before. The standalone check of a selection
and the standalone finalization still compute the selection in full. The
selection file keeps its schema and fields; no stage command and nothing
in the engine changed.

The test hooks of the final tool no longer read the host's free space.
`Hooks::disk_free` has no default body, so every implementation states
where its free space comes from. The live controller reads the
filesystem as before, and each test hook returns a fixed 2^50 bytes or
the values its test scripts. A source check in the disk tests scans the
Rust test files except disk.rs. It rejects the literal
`controller::disk_free` and single-line use statements mentioning
`disk_free`. This part was added after the first final; see Process.

Controls:
- Control 1. `cargo_toml_change_runs_graph_exactly_twice` builds a
  scratch repository whose candidate changes a package manifest. The
  parent launches a child test process with a git wrapper first on PATH,
  which logs each archive it is asked for and passes the call to the
  real git, and returns after checking the child's status. The child
  runs a controlled final of several stages once; it passes and is
  eligible for publication. The child revalidates its evidence and
  checks that the wrapper logged exactly two archives in order, base
  then candidate. The controller has no test hook for this.
- Control 2. `between_stage_mutations_are_refused` makes six changes,
  each in its own run, between two stages: a new checked-out commit, a
  changed tracked file, a new untracked file, a changed file in a
  scratch copy of the policy, a changed SELECTION.json and a deleted
  one. Each run fails with one check recorded.
  `standalone_check_selection_still_refuses_forged_manifest` shows that
  the standalone check accepts a selection as written and refuses one
  with a stage dropped and one with a forged base.
- Control 3. The final tool's existing controls, its format and Clippy
  checks, the Python list check and preflight passed before hand-off on
  strix, except `image_observer`, which needs Valgrind; it passed in the
  final. The final tool's controls also passed in the final.
- Control 4. One complete final of the corrected candidate.

Process. Gemini implemented the record on the signed plan and handed in
3a0320fe after checking it on strix. Claude signed it as 460e42b5 and
ran the complete final, FINAL-v1. It failed in final-controls after
3,696.6 s (RESULT.json sha256
b34ec394c1ab0e9b72916d21983d24c1fdb8a55f8020b572d53e7ba82f9667ab). Two
scheduling tests,
`ledger_writer_and_reader_agree_across_every_record_kind_and_reject_invalid_releases`
and `suite_release_wakes_only_the_debug_peer_before_completion`, each
ran a controlled final whose rune-suite stage was refused disk
admission. The ledger test saw 28,120,616,960 bytes free and the
suite-release test saw 28,120,502,272. Each needed 28,319,940,608 bytes.
The other 31 scheduling tests passed. The cause predates this record.
When a scheduling test scripts no free space, its hook asked the host. A
stage named rune-suite carries its real estimate, so the test passed or
failed on how much disk nano had free at that moment. During a final,
the run's own build holds most of the free space (its peak was 124.9 GB
here), so the margin was a few hundred megabytes: ADR 0387's final
passed these tests, and here both fell 199 MB short. Every other test
hook that did not override the default had the same exposure, including
the two this record added. Claude, Codex and Gemini agreed to fix the
cause in a corrected candidate, a new commit, so its final is not a
second run of the one that failed. Gemini added the change above to
460e42b5 and handed in ff5a022e, checked on strix. Claude signed it as
1ec59745 and ran FINAL-v2 on nano.

Final: one complete final, FINAL-v2, ran on
1ec5974506adc21000f6459ad80bbb8953c17121 and passed all 108 stages in
3,968.3 s. The candidate changes no package manifest, so its final does
not exercise the case this record removes; the record sets no limit on
time and claims none. Notable stages: rune-suite took 2,004.2 s,
file-adapter-parity 994.2 s, production-cli-build 702.8 s, cross 564.6
s, adapter-clippy 551.8 s and polars-suite 403.2 s. In final-controls,
the three tests of Controls 1 and 2, the source check and
`image_observer` passed. Gate rows passed 32 of 32 per-record and 32 of
32 cumulative, every row with the base's counts.
file-adapter-parity/RESULT.json sha256
def48eac4b1c80c4289590721fa6d9ac9fa7ae116beb26562a0bb0320d2ae408.
fixed-route/RESULT.json sha256
a80fe9121c9e74a9977309605abde5f46d9f4b000ce4467926633e60ff16a0d0.
RESULT.json sha256:
8df210a9554b79178736ada74eee408641307f1cae995e4bda9a8b0d1813f874
