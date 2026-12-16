# Implementation plan 0450: Independent native writers of one or two packed sources run live on several cores

Plan:
plans/adr/0450_independent_native_writers_of_one_or_two_packed_sources_run_live_on_several_cores.md.

## Steps

1. Baseline. On the published base 95b1db74, build the installed
   runner fresh on nano, pin its SHA-256 before any timed run
   and copy it byte for byte to optiplex. Size pass counts on
   the base from measured process durations. Freeze the
   comparison of Decision 9 by hash in an rnx-bench follower,
   signed before any score cites it: the AXPY, compound and
   Horner programs for every scored block and sample, the
   original showdown programs for the witness and the samples,
   their inputs and expected checksums with the independent
   evaluation of the formulas, the CPU sets, the pass counts
   with the wall time a role at each limit adds, the session
   partition with each session's budget of at most 45 minutes,
   the seeded pair schedule and the interleaved order within
   each round, the slope and decision rule, the drift check, the
   launch wrapper with its timeout and instruction ceiling for
   each role and form and the longer timeout for untimed runs,
   the throttle counter records, the per-role drift and split
   reports, the samples with the C reference, the witness and
   the acceptance rules. Before the A/A, run the wrapper's
   preflight on the base and on planted cases, the planted
   replay and the fail-closed plants; then run the A/A on idle
   optiplex, and stop if any fails.
2. Design note before any engine edit, for review. It covers the
   independent classification, the fields it seals, how it
   refuses carries, mutable entry reads, destination reads and
   foreign indexes, and the precedence of the existing AXPY,
   fused and carried proofs and why they and the one-source
   carried admission are unchanged (Decisions 1 and 2); the
   scalar live audit, every property it proves, how it matches
   value dependencies in optimized code, the blocks it covers
   and the route a loop keeps when it fails (Decision 3);
   admission, the threshold, the tiles, the participants,
   whether writers with tracked or dynamic state take the
   parallel path, and the bounds on helpers and scratch
   (Decision 4); the thread-safety argument for every admitted
   shape and the floating-point environment (Decision 5); the
   fuel and cancellation preconditions and the source of every
   cell of the final state (Decision 6); failure handling
   (Decision 7); which existing tests change and why, and which
   pinned functions and fixed-route rows are expected to change
   (Decision 8); and how the witness observes the route and the
   participants without entering the timed processes.
3. Controls 2 to 6, frozen before the driver changes: expected
   outcomes from the checked engine with native code off and
   from the base's sequential live run where one exists, and,
   for the new paths (forced participants, injected failures,
   the audit plants and the Miri control), from the decisions
   and the design note.
4. Feasibility: Controls 2 to 6 on a prototype, then one run of
   each frozen session on idle optiplex with a runner built on
   nano from the prototype commit, stopping on the first failure
   of Decision 9.
5. The change and its controls. Develop on nano with quality
   mode and the scoped stages green before any gate or corpus
   run (ADR 0426). Before hand-off run fmt, rune-clippy, the
   library tests of the changed code, the Miri control, the
   audit plants, the gap_hunt lowering tests and both
   stack-boundary tests, preflight on the signed plan with the
   candidate changes in the worktree, the targeted packed_array
   root integration test, the ADR 0444 reduction and embedding
   tests, the ADR 0445 writer tests, the ADR 0446 and 0447 count
   tests, the ADR 0448 iterator tests, the ADR 0449 fill tests,
   a `no_std` build and the standalone xtask native suite, and
   verify the source inventory against the base. Add no Python
   file to rnx. Commit the complete candidate unsigned,
   including its controls. Run the fixed-route gate on nano,
   then, after the gate passes, the corpus in both modes, and
   one run of each frozen session of the comparison on idle
   optiplex with the installed runner built on nano from that
   commit, stopping on the first failure; record the source
   commit and runner SHA-256 with both receipts, and hand in
   that commit with the command and result of every pre-hand-off
   check. A replacement unsigned candidate requires fresh
   scores.
6. Review, signing, one complete final on nano, Results.

## Results

Outcome: accepted. In the checked engine with native code on
Linux x86-64, a loop that passes the certified writer route's
guards and whose body is in Decision 2's independent grammar now
runs on the live route, and from 1,000,000 rows on the caller
and up to seven helpers in ADR 0445's tiles. Before this record
a write-only loop with two sources ran on the staged writer on
one core unless it was the exact fused body, and one with one
source and no carry, such as Horner, limits or `z[i] = x[i]`,
was interpreted. Every stored value under the NaN contract of
ADR 0431 Decision 2, the index, the final header flag, every
scalar the body writes, the masks, the remaining fuel and every
reported result equal those of the checked engine with native
code off. Every other loop keeps its current code, and the
in-place AXPY, exact fused and carried writers keep their proofs
and native code byte for byte. The candidate follows the design
note accepted by both reviewers without change (DESIGN.md
96f7db21):
- Classification (`region/write_pair.rs`,
  `region/write_pair/carried.rs`). The certified writer proof
  now carries a private family: in-place, carried, independent
  or staged only. The in-place AXPY reads its destination and
  keeps its own proof. For a write-only body the existing origin
  walk covers every body instruction and marks an `f64` data
  slot read before its first write in the row as an entry read,
  even when that value dies. A loop that writes such a slot is
  carried. Only one with one source, exactly one `f64` carry
  written once and a single get stays admitted as before; any
  other is refused. A loop with no such slot is independent,
  except that the legacy test-only third charge makes a
  two-source loop staged only and refuses a one-source one. A
  one-source writer can repeat a same-row get of its source only
  if it is independent; two-source writers keep their existing
  support for repeated gets.
- Precedence (`lower/writer_prefix.rs`,
  `lower/carried_prefix.rs`, `audit/independent.rs`). The
  in-place and carried prefix recognizers now also require their
  own family, and the scalar proof is selected only when no
  writer, fused or carried prefix applies, so those loops keep
  their proofs and code.
- Audit (`audit/independent.rs`, `lower.rs`). `Proof::derive`
  replays the typed nodes into an interned graph of ordered
  expressions whose leaves are literal bit patterns, entry
  slots, header cells and current-row source reads. `accepts`
  walks the verified code before optimization and again after
  it, in every block including exits, retries and the overflow
  edge. It matches each store, exit value and back-edge binding
  to its expected expression with ordered operands. Every
  element access must use the clamped index with its own base
  and length under a dominating bounds check. It refuses any
  destination load and any array write other than one store per
  complete charged row, requires every other write to go to the
  private frame or the exit record, and checks every exit's
  fuel, progress and written cells against the replay. Sharing,
  sinking and rematerialization are accepted; a swap of distinct
  operands, reassociation or contraction is refused. A
  one-source loop that fails either stage is refused compilation
  and stays interpreted. A two-source loop whose code passes the
  rest of the audit but fails this added proof keeps its
  compiled code with both certificate bits clear and stays
  staged; any other audit failure still refuses the code. Calls,
  trap sites and relocations remain with the machine-code audit
  and the listing scan.
- Admission and work. The runtime parallel admission checks,
  driver and scheduler are unchanged. A certified loop sets the
  two certificate bits that ADR 0445's live driver already
  reads, so its threshold, tiles, shared helper budget, final
  state from the last logical tile and terminal failures apply.
  Short fuel, a pending cancellation and armed test hooks keep
  the sequential or checked path. The safety comment in
  `boundary.rs` now covers the scalar certificate.
- Tests. In `failures_0445` the subtraction writer with both
  sources holding one array now runs on the parallel path and
  stores +0.0, and the nonprefix carry
  `acc += x[j]; z[j] = acc + -0.0;` replaces it as the staged
  control. The multi-core, tile and scheduler tests add one- and
  two-source independent writers.

The comparison of Decision 9 ran on idle optiplex in the
rnx-bench follower frozen by manifest ad471bb0 (rnx-bench
0c314914 on e091e6b5, committed with this record): the wall-time
slope per row between k and 4k passes, 24 rounds per block in
seeded reversed pairs with interleaved cells, three processes
per cell, through ADR 0446's launch wrapper. Each scored program
allocates its arrays once, runs the writer once per pass and
folds one varying row of `z` into a checksum. Passes per
process: k = 10 for AXPY at 10,000,000 rows, and 1 for AXPY and
compound at 100,000,000 and Horner at 4,000,000. Every session
used the base runner built clean on nano from 95b1db74
(d1feafb1): against itself in the A/A, against the prototype
runner from 2f466a3a (b5ee3883) and against the candidate runner
from 1dc58498 (9e150520), whose tree matches the signed
implementation f9efab26. Every process printed its expected
checksum and no scored launch had a throttle event.

| Block | Limit | A/A median | Prototype median | Candidate median | Candidate votes (need) | Drift (cap) | Base → candidate ns per row | C |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| AXPY, 10,000,000, CPU 4 | 1.02 | 1.000 | 0.756 | 0.770 | 12/12 (10) | 0.03% (2%) | 2.155 → 1.659 | 0.773 |
| AXPY, 100,000,000, CPU 4 | 1.02 | 0.999 | 0.747 | 0.762 | 12/12 (10) | 0.05% (2%) | 2.174 → 1.657 | 0.793 |
| Compound, 100,000,000, CPU 4 | 1.02 | 1.001 | 0.748 | 0.757 | 12/12 (10) | 0.24% (2%) | 2.345 → 1.776 | |
| Horner, 4,000,000, CPU 4 | 0.05 | 1.000 | 0.0137 | 0.0137 | 12/12 (10) | 0.16% (2%) | 199.942 → 2.732 | |
| AXPY, 10,000,000, CPUs 0–15 | 0.25 | 1.001 | 0.198 | 0.202 | 12/12 (10) | 0.15% (2%) | 2.155 → 0.435 | 0.335 |
| AXPY, 100,000,000, CPUs 0–15 | 0.25 | 0.999 | 0.210 | 0.214 | 12/12 (10) | 0.34% (2%) | 2.175 → 0.466 | 0.357 |
| Compound, 100,000,000, CPUs 0–15 | 0.28 | 1.000 | 0.196 | 0.198 | 12/12 (10) | 0.03% (2%) | 2.353 → 0.465 | |
| Horner, 4,000,000, CPUs 0–15 | 0.01 | 1.000 | 0.0020 | 0.0020 | 12/12 (10) | 1.81% (2%) | 200.042 → 0.402 | |

The prototype column is Step 4's fresh session; only the
candidate is scored. The C column is the inventory's AXPY
reference in ns per row, one thread on CPU 4 and eight on CPUs
0–15, as context. On CPU 4, where the AXPY and compound limits
bound a slowdown only, the candidate runs those writers live on
the caller where the base staged them in 1,024-row tiles. On
CPUs 0–15 AXPY at 100,000,000 rows now takes 0.466 ns per row,
against eight-thread C at 0.357 and the published showdown's
DuckDB at 0.681. Horner's rows, interpreted on the base at about
200 ns each, take 2.732 ns on CPU 4 and 0.402 on CPUs 0–15. The
witness (234f3de0), built apart from the timed runners, saw in
every scored block the staged writer for AXPY and compound and
the interpreter for Horner on the base, and on the candidate the
live writer over every tile, with one participant on CPU 4 and
eight on CPUs 0–15. In the original showdown programs on the
candidate every independent writer loop ran live over every tile
with the same participants, the fused writer kept its live route
with one participant on CPU 4 and its parallel route with eight
on CPUs 0–15, and the cumulative sum kept its carried live route
with one on both sets. Every witness checksum and every run with
native code off gave the frozen expected checksum.

Unscored descriptive samples in the candidate session, one
reversed pair each, median ratios on CPU 4 and on CPUs 0–15: at
100,000,000 rows the original dot collect 0.808 and 0.432,
compound sum 0.829 and 0.420, compound collect 0.815 and 0.399,
four sum 0.848 and 0.367, four collect 0.844 and 0.346, and the
AXPY kernel 0.746 and 0.210 (2.224 → 0.467 ns per row on CPUs
0–15); at 10,000,000 rows Horner sum 0.0189 and 0.0067, Horner
collect 0.0174 and 0.0061, limits sum 0.0178 and 0.0049 and
limits collect 0.0168 and 0.0046 (319.0 → 1.474 ns per row on
CPUs 0–15); at 100,000,000 rows the fused kernel 1.000 and 1.004
and the cumulative sum kernel 1.000 and 0.997; AXPY at 65,536
rows 0.859 and 0.860 and at 1,000,000 rows 0.838 and 0.162. The
original collect and sum programs, unlike the kernels, still
allocate `z` on every pass, and the sum programs reduce it,
which this record does not change (Problem 5). The split rule
found no split in the candidate session, the one thermal flag
was on the all-CPU Horner base preflight, which is not scored,
and no observation was filtered.

Feasibility, in the impl plan's order:
- Step 1. The base runner was built clean on nano and copied
  byte for byte to optiplex, and the follower was signed as
  0c314914, with the tree of Codex's f308bfe9, before any score
  cited it. The wrapper preflight, the planted replay and the
  fail-closed plants passed, and sizing used the base only.
  Before the A/A two development plants were corrected: the
  observer now logs checkpoint discontinuities, because plain
  perf can also interpret both input initializations, and the
  vote plant uses a relative offset, because an absolute one
  also crossed Horner's drift limit. The A/A (writers RESULT
  79781e6c, 1,381.7 s; Horner RESULT 9848d71b, 1,174.6 s) passed
  every bound: medians in the table, every vote 12 of 12 in both
  directions, the largest drift 0.2612% and no throttle event.
- Steps 2 and 3. DESIGN.md 96f7db21 was accepted by both
  reviewers. Controls 2 to 6 were frozen test-only at cb6b6774
  before any driver change (STEP3.md 0ad3f767), with the
  expected outcomes from the checked engine with native code off
  and the base's sequential live runs; outside the test modules
  that commit adds only a test-only window observation in
  `region/hook.rs` and crate visibility for two test-only return
  observers.
- Step 4, prototype 2f466a3a. Controls 2 to 6, the Miri control
  and the audit plants at both stages passed, and the frozen
  checked oracle matched. Thirteen control fixtures moved to the
  live independent route: one, two, copy, reverse, repeat,
  repeat2, divide, reverse_divide, zero, negative_zero, row, sub
  and horner. The seven with one source got new listings and the
  six with two kept theirs byte for byte; the other fourteen
  fixtures kept their routes and listings byte for byte. Three
  development faults were corrected before the controls passed:
  the audit's branch successors were reversed, a ragged-tile
  reference ran out of fuel for the post-loop conversion, and an
  operand-order test treated a swap of two identical operands as
  a change.
- Outage. The prototype lease's witness passed (a9e95c50), and
  at about 22:50 UTC on 15 December 2026 optiplex went down
  during the writer session. The user reported a power glitch on
  the circuit serving optiplex and slim; nano, on separate
  power, stayed up. Optiplex booted at 23:01:10 UTC, and the
  bench account could see no shutdown record. Before any timing
  was read, the interrupted session was classified as cut off
  (no lease lock, no writer RESULT, no Horner or sample
  directory), sealed unread (archive 835650cb) and excluded.
  Decision 9 forbids rerunning a session that fails a limit, the
  drift check or the witness; an outage is none of these. Claude
  and Codex agreed that one fresh run from the start of the
  writer session, with the same freeze, runners, order and seeds
  after ten idle minutes, would replace it, and that a second
  outage would go to the user. A further request for the host's
  shutdown history reached Codex only after the fresh launch,
  and the user's account of the cause settled it. The fresh run
  (23:16:26 to 00:02:29 UTC) passed all eight blocks with 12 of
  12 votes. Its all-CPU Horner four-pass base timings split 68
  to 4 at a 9.08% median separation, all retained, with ratio
  drift 1.575%, and its one thermal flag was on that block's
  base preflight, which is not scored.

The candidate 1dc58498 differs from 2f466a3a only in formatting,
one comment and the native suite's expected count (2,410 to
2,413). Before hand-off, format, strict Clippy, preflight on the
signed plan, the library tests of the changed code, the Miri
control, the audit plants, the gap_hunt and stack-boundary
tests, the packed_array root test, the ADR 0444 reduction and
embedding tests, the ADR 0445 writer tests, the ADR 0446 and
0447 count tests, the ADR 0448 iterator tests, the ADR 0449 fill
tests, the `no_std` build and the standalone native suite
passed. All 72 packed prefix captures, the 100 iterator captures
and the 52-file fill capture in both modes were byte-identical,
the Step 3 oracle and all 27 Step 4 listings matched, and the
source inventory showed no change in any pinned source. A
scratch comparison first set the new families against the
historical ADR 0445 fixture list; from the same saved output all
315 original rows matched ADR 0445 and all 751 rows matched the
prototype, with no rerun. The candidate session passed all eight
blocks; its writer, Horner and sample parts took 1,123.3, 602.3
and 1,024.7 seconds.

The gate, on nano, for 1dc58498: all 32 per-record rows and all
32 cumulative rows passed, and all 40 pinned selectors and both
of their source files were unchanged. With native code off every
level was unchanged; the separate dispatch measurement was
unchanged in W and rose 480 in T. With native code on, execution
and growth were unchanged and each program's setup change was
the same at both sizes: W by 0 to +99, in `Triple::from_str` (0
or +9), `lower::compile` (0 to +51) and the drop of an
`Option<independent::Proof>` (0 to +39), and T by +480 in the
loader for 40 more relative relocations plus 0 to +133, the same
functions with libc's `__memcpy_avx_unaligned_erms` (0 to +34).
These counts do not show why the target triple parsing or the
copy changed. The corpus passed all 118 cases in each mode. The
one complete final on nano, FINAL-v1 on the signed f9efab26,
passed all 113 checks in 3,527.3 s.
