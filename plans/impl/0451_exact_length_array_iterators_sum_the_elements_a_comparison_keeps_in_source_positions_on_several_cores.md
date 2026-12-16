# Implementation plan 0451: Exact-length array iterators sum the elements a comparison keeps, in source positions, on several cores

Plan:
plans/adr/0451_exact_length_array_iterators_sum_the_elements_a_comparison_keeps_in_source_positions_on_several_cores.md.

## Steps

1. Baseline. On the published base a173bbe4, build the installed
   runner fresh on nano, pin its SHA-256 before any timed run
   and copy it byte for byte to optiplex. Size pass counts on
   the base from measured process durations. Freeze the
   comparison of Decision 9 by hash in an rnx-bench follower,
   signed before any score cites it: the base and `sum_if`
   programs, the sample programs and the DuckDB query, their
   inputs and expected checksums with the independent evaluation
   of the formulas, the CPU sets, the pass counts with the wall
   time a role at each limit adds, the session partition with
   each session's budget of at most 45 minutes, the seeded pair
   schedule and the interleaved order within each round, the
   slope and decision rule, the drift check, the launch wrapper
   with its timeouts and instruction ceilings and the longer
   timeout for untimed runs, the throttle counter records, the
   per-role drift and split reports, the witness's observer
   protocol, its pass counts and the native-off runs, the role
   pair of each sample, and the acceptance rules. Before the
   A/A, run the wrapper's preflight on the base and on planted
   cases, the planted replay and the fail-closed plants; then
   run the A/A on idle optiplex, and stop if any fails.
2. Design note before any engine edit, for review, with
   measurements of scratch stand-ins outside the engine where
   they decide the native path. It covers the library method and
   its error order; the eligible grammar, the guards and the
   compile-time refusals; the native choice between generated
   F64X2 code and a precompiled kernel per comparison, with
   measurements on nano and the listings or disassembly; how a
   kept value or -0.0 reaches its lane, the empty rule's
   per-group flag and its combination; the charges, cancellation
   and failure paths; the thread-safety statement of Decision 6;
   the evidence of Decision 4 for the chosen path; the captures
   and listings that must stay byte-identical, with their
   comparison; and the tests of the Controls with their files.
3. Controls frozen before the engine changes, in a test-only
   commit on a173bbe4: the expected `sum_if` results for
   Controls 2 and 3 from an independent evaluator, including the
   three rows of Decision 2's table, since the base has no
   `sum_if`; the routes, captures and listings of Decision 7
   recorded from the base; and the expected outcomes of the new
   path's evidence and faults as the accepted design note states
   them.
4. Feasibility: the frozen controls on a prototype, which must
   pass before any timing, then one run of Decision 9's
   comparison, with every candidate obligation applied to the
   prototype, on idle optiplex with the prototype runner, scored
   by the frozen rule. The record stops for review if a limit
   fails.
5. The change and its controls. Develop on nano; quality and
   scoped checks, the affected library tests, the Miri control
   and the standalone native suite pass before the gate, then
   the fixed-route gate and the corpus in both modes on nano,
   then each frozen candidate session of Decision 9 once on idle
   optiplex, on the complete unsigned candidate commit with its
   commit and runner hashes, stopping at the first required
   failure. Hand-off is that commit with the command and result
   of every check. A replacement candidate requires fresh
   scores.
6. Review, signing, one complete final on nano, Results.

