# Implementation plan 0447: A native comparison count uses a precompiled AVX2 kernel

Plan:
plans/adr/0447_a_native_comparison_count_uses_a_precompiled_avx2_kernel.md.

## Steps

1. Baseline. On the published base aac5501e, build the installed
   runner fresh on strix, pin its SHA-256 before any timed run
   and copy it byte for byte to optiplex. Freeze the comparison
   of Decision 8 by hash in an rnx-bench follower: the
   once-per-scan count programs for every scored block and
   unscored sample with their inputs and expected checksums, the
   CPU sets, the pass counts set from measured process durations
   and input setup, the whole-session budget of at most 45
   minutes, the seeded pair schedule and the interleaved order
   within each round, the wall-time slope and counter group, the
   decision rule, the drift check with its cross-ratio
   exception, the launch wrapper with its timeout and
   instruction ceiling, the per-role drift and split reports,
   the short descriptive samples, the witness and the acceptance
   rules. Run the wrapper's preflight on the base and on planted
   cases, the planted replay of Decision 8, then the A/A on idle
   optiplex, and stop if any fails.
2. Design note before any engine edit, for review. It covers the
   detection and forced portable mode of Decision 3 and where
   the kernel is compiled out; the instruction and predicate for
   each relation and element type, and why each matches the
   generated code on NaNs, signed zeros, infinities and the ends
   of the `i64` range; the added proof fields of Decision 4 and
   how each cell of the sequential state is obtained for every
   admitted shape, including the last matching row when the
   final range has no match and a call with no match; every ADR
   0446 range check kept, and each field that a typed kernel
   result lacks by construction; the one-participant entry of
   Decision 2 and how it shares the helper budget with ADRs 0444
   and 0445; the failure handling of Decision 5; the audit of
   Decision 6, its prototype reference and the dispatch
   functions it covers; which pinned functions and fixed-route
   rows are expected to change and why; and how the witness
   observes the kernel and the participants without entering the
   timed processes.
3. Controls 2 to 6, frozen before the driver changes: expected
   outcomes taken from the base's generated sequential run and,
   for the new paths (one participant, forced portable mode,
   injected panics, the audit and the Miri control), from the
   decisions and the design note.
4. Feasibility, per Decision 8, in its order: Controls 2 to 7 on
   a prototype, then one bounded prototype session on idle
   optiplex with a runner built on strix from the prototype
   commit. Stop if the session fails Decision 8.
5. The change and its controls. Develop on nano with quality
   mode and the scoped stages green before any gate or corpus
   run (ADR 0426). Before hand-off run fmt, rune-clippy, the
   library tests of the changed code in kernel and in forced
   portable mode, the Miri control, the protected-shape audit,
   the gap_hunt lowering tests and both stack-boundary tests,
   preflight on the signed plan with the candidate changes in
   the worktree, the targeted packed_array root integration
   test, the count prefix, pair and selection tests, the ADR
   0444 reduction and embedding tests, the ADR 0445 writer
   tests, the ADR 0446 count tests, a `no_std` build and the
   standalone xtask native suite, and verify the source
   inventory against the base. Add no Python file to rnx. Commit
   the complete candidate unsigned, including its controls. Run
   the fixed-route gate on nano, then, after the gate passes,
   the corpus in both modes, and the frozen comparison on idle
   optiplex with the installed runner built on strix from that
   commit, record the source commit and runner SHA-256 with both
   receipts, and hand in that commit with the command and result
   of every pre-hand-off check. A replacement unsigned candidate
   requires fresh scores.
6. Review, signing, one complete final on strix, Results.
