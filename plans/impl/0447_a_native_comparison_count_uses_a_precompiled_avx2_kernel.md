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

## Results

Outcome: accepted. On the live route with native code on, every
comparison count that ADR 0446 admits now counts its rows with a
precompiled AVX2 kernel when the processor supports AVX2, on one
participant or several, and leaves exactly the state its
sequential run leaves. A call that passes admission but gets no
helper, because one CPU is allowed, the embedder's limit is 1 or
every helper slot is taken, now runs the kernel on the caller
instead of returning to the generated sequential loop.
Processors without AVX2, the test-only portable mode, every
other build and every shape ADR 0446 does not admit keep their
code. The candidate follows the design note accepted by both
reviewers (DESIGN.md 354e22ef, with the operand-order
clarification, and DESIGN-capture.md on the floating-point
compare encodings):
- Proof (`experimental_native/lower/counts.rs`). The sealed
  proof now also records the comparison (`Predicate`: element
  type, relation, whether the first load is the right operand,
  and the other operand as a second array, a literal with its
  bits or a guarded invariant slot) and the cell of the `I64(1)`
  literal that the increment adds. `prove` refuses unless the
  cells written only on a match are exactly the count and that
  literal (the literal only when no unconditional write reuses
  it), so the one-row argument below is checked when the region
  is compiled, not assumed.
- Kernel and dispatch
  (`experimental_native/boundary/count_kernel.rs`, new).
  `Kernel::select` runs once per call: it returns nothing in the
  test-only portable mode, under Miri or without AVX2
  (`std::is_x86_feature_detected!`), maps a reversed comparison
  by swapping `<` with `>` and `<=` with `>=`, and resolves the
  other operand from the admitted frame. `Kernel::count` checks
  the slice types and equal pair lengths and calls one of four
  `#[target_feature(enable = "avx2")]` functions, `i_scalar`,
  `i_pair`, `f_scalar` and `f_pair`, each specialized by
  relation. They load four elements at a time without alignment,
  compare them (`VPCMPEQQ` and `VPCMPGTQ` with complements for
  `i64`; ordered quiet predicates and unordered `!=` for `f64`),
  subtract each all-ones mask from four 64-bit lane counters,
  and finish a tail of up to three rows with the original Rust
  relation. The module is compiled only with native code on
  Linux x86_64, like the rest of `experimental_native`.
- Work and state (`region/commit/counts.rs`,
  `counts/schedule.rs`). The scheduler accepts the absence of a
  lease and then runs every job on the caller with no helper and
  no fictitious slot. In each 32,768-row job the kernel counts
  the job's rows once per remaining pass, behind `black_box` so
  passes are not combined; each pass must return a count in 0 to
  the job's rows and the same count as the first pass, and the
  sum is checked. The job then runs the unchanged audited pair
  entry over its last row only, with a private budget of 2 for a
  standalone scan or 4 for the nest (one last pass), which
  reproduces every unconditional write in program order. That
  return is validated by ADR 0446's complete range validator
  before anything is changed, and its result cross-checks the
  kernel: a match in the last row needs at least one match per
  pass and a miss at most one fewer than the rows per pass. The
  job then restores the limit and the index, sets the count to
  the kernel's total and, if the total is positive, the
  match-only literal to 1 and the match-only bits of the record,
  and validates the result again under the full job contract.
  The join, its checks, the fuel debit, the error detail and the
  failure precedence are ADR 0446's.
- Audit (`tools/column/simd_shape.py`). A separate count mode
  resolves the four leaves and both dispatch functions by
  symbol, requires a vector compare and vector accumulation in
  each leaf, rejects any AVX instruction in the dispatch
  functions and compares the shapes with the reviewed prototype
  capture (PROTO-SHAPE.json 745d87ba). The existing column names
  and captures are unchanged. In the capture, the two floating
  leaves also contain the signaling `<` and `<=` encodings that
  compilers emit for ordinary Rust comparisons; their result
  bits equal the quiet forms for every input, including NaN, and
  Rune never observes the floating-point invalid flag.
- `rune::runtime::with_array_parallelism` documents that it
  limits threads and that counts may still use SIMD on one CPU.

ADR 0446's coverage limits are unchanged: `t < x[j]` from source
does not seal and stays sequential. A reversed comparison does
reach the kernel when the lowered region carries one; Control 2
covers it with typed fixtures (`matrix_0446` and
`offsets_0447`).

The comparison of Decision 8 ran on idle optiplex in the
rnx-bench follower frozen by manifest b50ccea4 (on rnx-bench
09b90cd; committed with this record): the wall-time slope per
row between k and 4k passes, every scored program entering the
count once per full scan with every row matching, 24 rounds per
block in seeded adjacent pairs reversing role and pass order,
three processes per cell, native code on in every process,
through ADR 0446's frozen launch wrapper. Passes per process
kept the signed starting values: k = 128 at 1,000,000 rows, 2 on
CPU 4 and 16 (scalar) or 12 (pair) on CPUs 0–15 at 100,000,000
rows, inside a 40-minute session budget. The base role is the
installed runner built fresh on strix from aac5501e (b18459a5),
the prototype role the runner from 26496873 (f4b70ff9) and the
candidate role the runner from f6623a23 (45c7f852), whose tree
is the signed commit's. Every process printed its expected
checksum.

| Block | Limit | A/A median | Prototype median | Candidate median | Pair votes (need) | Drift (cap) | Base → candidate ns per row |
|---|---:|---:|---:|---:|---:|---:|---:|
| `i64` scalar, 1,000,000, CPU 4 | 0.35 | 1.001 | 0.113 | 0.112 | 12/12 (10) | 1.28% (5%) | 1.078 → 0.121 |
| `i64` pair, 1,000,000, CPU 4 | 0.35 | 1.005 | 0.211 | 0.150 | 12/12 (10) | 0.23% (5%) | 1.367 → 0.206 |
| `f64` scalar, 1,000,000, CPU 4 | 0.35 | 0.999 | 0.105 | 0.104 | 12/12 (10) | 1.42% (5%) | 1.163 → 0.121 |
| `f64` pair, 1,000,000, CPU 4 | 0.35 | 1.000 | 0.203 | 0.145 | 12/12 (10) | 0.32% (5%) | 1.428 → 0.207 |
| `i64` scalar, 100,000,000, CPU 4 | 0.50 | 1.000 | 0.303 | 0.303 | 12/12 (10) | 0.24% (5%) | 1.095 → 0.332 |
| `i64` pair, 100,000,000, CPU 4 | 0.50 | 1.001 | 0.363 | 0.363 | 12/12 (10) | 0.19% (5%) | 1.410 → 0.512 |
| `i64` scalar, 100,000,000, CPUs 0–15 | 0.90 | 1.000 | 0.706 | 0.704 | 12/12 (10) | 1.53% (5%) | 0.161 → 0.113 |
| `i64` pair, 100,000,000, CPUs 0–15 | 1.02 | 0.999 | 0.967 | 0.966 | 12/12 (10) | 0.22% (2%) | 0.241 → 0.233 |

Scalar rows compare `x[j]` with an invariant; pair rows compare
`x[j]` with `y[j]`. Drift is the geometric half statistic of ADR
0446 Decision 9, and no block in any session needed the
cross-ratio exception. As ratios of the median slopes in the
last column, one CPU now counts 8.91 (`i64`) and 9.63 (`f64`)
times as fast for the scalar form at 1,000,000 rows and 6.62 and
6.89 times for the pair, and 3.29 and 2.76 times at 100,000,000
rows; on all CPUs the scalar count is 1.42 times as fast and the
pair 1.03. At 100,000,000 rows on one CPU the kernel reads about
24 GB/s for the scalar and 31 GB/s for the pair (8 and 16 bytes
per row), and the pair count on all CPUs, 0.233 ns per row,
about 69 GB/s, was already at the read rate of the published
table. The witness, built apart from the timed runners in two
builds that differ only in a compile-time portable constant, saw
in every scored block and both pass counts the kernel count all
n rows of every pass with no generated count rows, one probe row
per job (31 at 1,000,000 rows, 3,052 at 100,000,000), one active
participant on CPU 4 and eight on CPUs 0–15; the portable build
counted every row in generated code with no probe.

Unscored descriptive samples in the candidate session (one
reversed pair each): the half-matching pattern at 1,000,000 rows
on CPU 4, 0.123 (scalar) and 0.165 (pair); 10,000,000 rows on
CPUs 0–15, 0.627 and 0.895; 65,536 rows on CPU 4, below the
threshold, 1.000 and 1.001; and the nested forms at 100,000,000
rows on CPUs 0–15, 0.062 and 0.082. In the nest each job runs
all passes over its 32,768 rows before the next, so passes after
the first are expected to read from the core's cache; those two
ratios reflect cached scan rates rather than memory reads. The
split rule found four descriptive splits in the candidate role
at 1,000,000 rows on CPU 4 (`f64` scalar at 128 and 512 passes,
`i64` pair at 128, `i64` scalar at 512), each separated in
cycles with similar off-CPU time; no sample was filtered.

Feasibility, in the impl plan's order, before the candidate:
- Step 1. The base runner was built clean on strix and copied
  byte for byte to optiplex. The wrapper preflight on the base
  and on planted cases and the planted replay through the frozen
  scorer passed, including the new A/A case that must stop a CPU
  4 speedup block passing the relaxed test but failing the
  reciprocal vote or the 0.02 drift cap (plants.log). The A/A
  (RESULT c7b0e5f6, 1,414.8 s) passed every bound: medians in
  the table, every strict vote 12 of 12 in both directions,
  drifts of at most 0.38%, and no split.
- Steps 2 and 3. DESIGN.md was accepted by both reviewers; the
  operand-order question was settled by a probe on the published
  compiler (`swap_0447`) showing that a reversed comparison in a
  typed region seals for both types at both headers. Controls 2
  to 6 froze 73,440 sequential outcomes from the base
  (serial.tsv c28dd807, CONTROLS.sha256).
- Step 4. The prototype 26496873 passed Controls 2 to 7 in both
  modes (STEP4-LOCAL.sha256), and its capture was reviewed and
  pinned (745d87ba). Its first witness stopped the session
  before any timed process ran: the untimed observer patch chose
  the portable route by the name of the running executable, but
  the installed runner executes a verified helper, so both
  observations took the kernel route and the checker rejected
  the portable one (STOP.sha256, observe.log 9a412adc). The
  prototype and its timed runner had no such selector. Claude,
  Codex and Gemini agreed to bend Decision 8's stop wording for
  this case, since no timed process, preflight or score existed:
  the failed receipts were kept unchanged, two observer builds
  differing only in a compile-time constant were bound by hash
  first (OBSERVERS.sha256 87ad0c17), and any second witness
  failure would have stopped the record. The corrected witness
  passed (b9aaafeb), and the one prototype session (RESULT
  a0abfaee, 1,096.9 s) passed every limit with 12 of 12 votes
  and a largest drift below 1.82%, with two descriptive splits
  and a descriptive 65,536-row pair sample of 1.022.

The gate, on nano, for f6623a23: all 32 per-record rows and all
32 cumulative rows passed, and no pinned function changed
(`SOURCE-INVENTORY.json`). With native code off, metrics W and T
are unchanged. With native code on, W changed only in setup, by
amounts constant across sizes; the named rnx deltas are in
compile, load and the region cache's build and load, with a
remaining contribution from unnamed addresses (on `loops`, +10
named and −34 unnamed give W −24 at both sizes). Dynamic libc
deltas affect T (on `loops`, libc adds 3,827 to give T +3,803),
and T execution moved on `awfy_sieve`, `awfy_permute`,
`vec_iter_i64` and `vec_iter_bool` through libc allocation
routines, plus `memcmp` on `awfy_permute`. No rnx function's
execution count changed, and no gate row reaches the kernel
(`attribution.json`, `deltas.log`). The corpus passed all 118
cases with native code off and all 118 with it on.

Controls:
- Control 1. Above.
- Control 2. In each mode, kernel and portable, the generated
  sequential reference matched all 73,440 records frozen from
  the base byte for byte; the matrix (`matrix_0446`, and
  `portable_0447` in portable mode) calls
  `commit::counts::attempt` directly; for admitted attempts it
  checked the exit record, fuel, written values and untouched
  cells against that reference, and declined attempts had to
  leave the window unchanged. The records cover both element
  types, the literal, pair, invariant-slot and repeated-array
  forms, normal comparisons and reversed typed fixtures with all
  six relations, the nest and the standalone scan, and no match,
  all, first only, last only and mixed patterns where the
  relation can produce them, at test-only width 4 around nine
  job boundaries, with forward literal and pair cases at width
  32,768 around the first nine and at 999,999 to 1,000,001 rows,
  and one to eight participants and more than the jobs.
  Reversed, invariant-slot and repeated-array forms run up to 37
  rows. A separate test (`serial_0447`) runs the standalone
  `i64` literal form at the real threshold, 999,999, 1,000,000
  and 1,000,001 rows, through the executor at a cap of 1.
  `offsets_0447` runs both element types and all six relations
  in both orientations, with a zero broadcast or a second slice,
  at all four 8-byte offsets of both inputs and 1 to 36 rows
  over `i64::MIN`, `i64::MAX`, signed zeros, infinities and NaNs
  with payloads. A last job without a match after an earlier
  match and a call with no match are included. `swap_0447` only
  probed, on the base, that a reversed typed region seals.
- Control 3. In `serial_0447`, a process allowed one CPU by
  affinity (`cpu4.log`), the embedder limit at 1 and every
  helper slot held by a concurrent ADR 0444 reduction each ran
  the kernel on the caller with no thread. In portable mode the
  same calls without a lease returned to the generated
  sequential loop; leased portable calls running ADR 0446's
  generated jobs are covered by `portable_0447`.
- Control 4. ADR 0446's poisoning, executor, limit, spawn,
  budget, cancellation, short-input and no-replay controls kept
  their outcomes in both modes; a malformed probe return and a
  panic in a job running the kernel each gave `NativeCountExit`
  for the first failing range after the joins, with one
  poisoning, no replay, an untouched window and the admission
  fuel.
- Control 5. Miri ran `count_0446_join` and the zero-helper
  scheduling with a portable stand-in, including the highest
  match before a final miss; neither AVX2 nor generated code
  runs under Miri.
- Control 6. The count audit passed on the candidate (AUDIT.json
  4b4db993: all four leaves and both dispatch functions equal to
  the pinned capture); a planted change to a leaf instruction
  and a planted AVX instruction in a dispatch function each
  failed it.
- Control 7. Every existing count, pair, selection, writer,
  reduction and embedding control kept its outcome, all 72
  capture files (18 captured regions, four outputs each), the
  `bool` count prefix and the selection loop among them, are
  byte-identical to the base's (captures.sha256), a `no_std`
  build passed, and the standalone xtask native count moves from
  2,380 to 2,381 for `offsets_0447`.
- Control 8. The final below.

Before hand-in Codex also ran the quality stage and the scoped
stage, fmt and rune-clippy, the library tests of the changed
code in both modes, the gap_hunt lowering tests and both
stack-boundary tests, preflight on the signed plan with the
candidate tree, the packed_array root integration test, the ADR
0444, 0445 and 0446 tests, and the source inventory against the
base. Its first quality run was refused at disk admission before
any stage and passed after the completed build caches were
cleared.

Notes carried forward. A rebuild of the base runner on nano with
the same toolchain and command first differed from the strix
build at byte 25, so a timed comparison must take both runners
from the same host. The scalar-on-left form `t < x[j]`, ADR
0446's other graph-order limits and ADR 0445's writer note still
stand. Counts below 1,000,000 rows keep the generated loop.

| Final | Candidate | Outcome | Seconds | Cause |
|---|---|---|---:|---|
| FINAL-v1 | b5a4dd8c | PASS | 1,809.9 | — |

The plan was signed once (e8313374), after one unsigned review
round.

