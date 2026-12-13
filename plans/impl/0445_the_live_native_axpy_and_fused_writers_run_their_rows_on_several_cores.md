# Implementation plan 0445: The live native AXPY and fused writers run their rows on several cores

Plan:
plans/adr/0445_the_live_native_axpy_and_fused_writers_run_their_rows_on_several_cores.md.

## Steps

1. Baseline. On the published base d7442315, build the installed
   runner fresh and pin its SHA-256 before any timed run, and
   freeze the comparison of Decision 9 by hash in an rnx-bench
   follower: the AXPY and fused programs at every size with
   their expected checksums, the CPU sets, the pass counts (with
   the 1,000,000-row performance-core windows long enough to
   stay well above process launch noise at eight participants),
   the seeded pair schedule and the interleaved order within
   each round, the wall-time slope and counter group, the
   decision rule, the drift check with its geometric half
   statistic and cross-ratio exception, the launch wrapper with
   its timeout and instruction ceiling, the per-role drift and
   split reports, and the acceptance rules. Run the planted
   replay of Decision 9, then the A/A on idle strix, and stop if
   either fails.
2. Design note before any engine edit, for review. The note
   accepted under the second signing (DESIGN.md 3a8e05db)
   carries forward by hash, with both Gemini notes, unless a
   change is needed, which returns it to review. It covers the
   admission of Decision 3 and where it is settled once; the
   threshold of Decision 4; the tile claiming, frames, exit
   records, destination split and final-state rule of Decision
   5, with the scratch and helper bounds; the capability of
   Decision 6 and its safety argument for every shape the live
   audits admit; the failure handling of Decision 7, including
   the deterministic terminal report; how the budget and
   embedder setting of ADR 0444 are shared; which pinned
   functions and fixed-route rows are expected to change and
   why; and how the witness counts participants without entering
   the timed processes.
3. Controls 2 to 5, frozen before the driver changes; the
   controls frozen under the second signing (CONTROLS.sha256
   53563074) carry forward by hash if unchanged: expected
   outcomes of existing behavior taken from the base's
   sequential live run, and those of the new paths (failed
   thread creation, panics, planted malformed returns, the
   shared budget and the Miri control) taken from the decisions
   and the design note.
4. Feasibility, per Decision 9, in its order: Controls 2 to 6 on
   a prototype, which may be the prototype of the second signing
   (625335e4), then one fresh bounded prototype session on idle
   strix; no result of the stopped session is reused. Stop if
   the session fails Decision 9.
5. The change and its controls. Develop on nano with quality
   mode and the scoped stages green before any gate or corpus
   run (ADR 0426). Before hand-off run fmt, rune-clippy, the
   library tests of the changed code, the Miri control, the
   gap_hunt lowering tests and both stack-boundary tests,
   preflight on the signed plan with the candidate changes in
   the worktree, the targeted packed_array root integration
   test, the writer, tile, fill, carried and prefix tests of
   ADRs 0418, 0431 to 0436, 0441 and 0442, the ADR 0444
   reduction and embedding tests, the poisoning and no-replay
   control of Step 3 (poison.rs 8f1fb00f), a `no_std` build, the
   standalone xtask native suite, and verify the source
   inventory against the base. Add no Python file to rnx. Commit
   the complete candidate unsigned, including its controls. Run
   the fixed-route gate on nano, then, after the gate passes,
   the corpus in both modes, and the frozen comparison on idle
   strix with the installed runner built from that commit,
   record the source commit and runner SHA-256 with both
   receipts, and hand in that commit with the command and result
   of every pre-hand-off check. A replacement unsigned candidate
   requires fresh scores.
6. Review, signing, one complete final on strix, Results.
