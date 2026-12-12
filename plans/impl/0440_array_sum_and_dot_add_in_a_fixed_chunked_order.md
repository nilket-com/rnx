# Implementation plan 0440: Array sum and dot add in a fixed chunked order

Status: Proposed

Paired ADR:
../adr/0440_array_sum_and_dot_add_in_a_fixed_chunked_order.md.

1. Baseline. On the published base bb4767b2, build the installed
   runner and record its hash and host. Freeze, by hash, in a
   self-contained rnx-bench follower with tab-indented Python,
   the ordered `sum` and `dot` loop programs, the method
   programs, both sizes, checksums, pass counts, role order,
   driver, band, limits and stop rules of Decision 7, because
   new Python cannot enter rnx, and wrap `perf` with `env -u
   PERF_BUILDID_DIR` so the runner keeps its native engine.
   Build the plain C reference loops with a recorded compiler,
   flags and source hash. Run the eleven-pair A/A of each loop
   program against itself at 65,536 elements on idle strix CPU
   4. Send the evidence.
2. The scalar reference of Decision 5 and the order, error and
   fuel controls of Controls 2 to 5, with their expected
   outcomes frozen from the reference before any method exists,
   and the planted kernels of Control 2. State the charge, debit
   points and error precedence of Decision 6 first. Send them
   for review; the engine parity they check becomes executable
   in step 3.
3. Feasibility, per Decision 7, in its order: the controls on a
   prototype in stock Rune and in the checked engine with native
   code off and on, then one bounded prototype timed with the
   frozen installed-runner settings at 65,536 elements for both
   methods, with the 10,000,000-element slopes and the C
   reference loops taken in the same session and kept unscored.
   Stop and report at the first that fails, with no scored gate
   and no final.
4. The change and its controls. Develop on nano with quality
   mode and the scoped stages green before any gate or corpus
   run (ADR 0426). Write the method documentation of Decision 3.
   Before hand-off run fmt, rune-clippy, the library tests of
   the changed code with the native, simulator and tile tests,
   the gap_hunt lowering tests and both stack-boundary tests,
   the Miri subsets that cover the changed code, the capture
   comparison of Control 7, preflight on the signed plan with
   the candidate changes in the worktree, the targeted
   packed_array root integration test, the ADR 0410, 0413, 0415
   to 0419, 0431 to 0436 and 0438 prefix and writer tests, the
   ADR 0439 registration documentation tests, the standalone
   xtask native suite, and verify the source inventory against
   the base. Add no Python file to rnx. Commit the complete
   candidate unsigned, including its controls. Run the route
   witnesses of Control 6, the fixed-route gate on nano, then,
   after the gate passes, the corpus in both modes, and the
   frozen comparison on idle strix CPU 4 with the installed
   runner built from that commit, record the source commit and
   runner SHA-256 with both receipts, and hand in that commit
   with the command and result of every pre-hand-off check. A
   replacement unsigned candidate requires fresh scores.
5. Review, signing, one complete final on strix, Results.

## Results

Outcome: accepted. `Array` has `sum()` and `dot(y)` for arrays
of `f64`, documented with the order of Decision 2, the
cancellation example of Problem 2 and the advice to write a loop
when source order matters. One Rust kernel,
`packed_array::reduce`, computes both in stock Rune and in the
checked engine with native code off and on: eight striped
binary64 accumulators per chunk of 4,096 elements, the fixed
pairing of the eight, and the fixed tree over chunks. The
compiler may pack adjacent lanes into SSE2 registers but cannot
reassociate or contract. A separate scalar reference,
`packed_array::reduction_reference`, written for clarity, is
what every path is tested against. The ordinary `while` loops,
their ordered native prefixes and the writers are unchanged. The
fixed-route gate passed 32 of 32 per-record and 32 of 32
cumulative rows, the corpus passed all 118 cases in each of the
two native modes, and the complete final on strix passed all 113
stages in 1,796.2 s (FINAL-v1, RESULT `be3525ac`, STORAGE
`1c2d7516`); its receipts index all 39 wait logs.

The frozen comparison, on idle strix CPU 4, user-mode cycles per
element from the slope between two pass counts, eleven paired
rounds, the installed runner built from the candidate (fbfb5418)
running both roles with native code on:

| Kernel and size | Loop cycles per element | Method cycles per element | Median method-over-loop ratio | Range | Limit |
|---|---:|---:|---:|---:|---:|
| `sum`, 65,536 | 2.000 | 0.364 | 0.182 | 0.181–0.182 | 0.50 |
| `dot`, 65,536 | 2.434 | 0.707 | 0.290 | 0.282–0.297 | 0.50 |
| `sum`, 10,000,000, unscored | 2.839 | 1.586 | 0.576 | 0.465–0.632 | — |
| `dot`, 10,000,000, unscored | 4.059 | 2.823 | 0.698 | 0.605–0.862 | — |

At 10,000,000 elements, unscored, a plain C SSE2 loop in the
same order (frozen source and flags) took 1.150 times the
method's cycles for `sum` and 1.068 times for `dot`; the smaller
speedups at this size are consistent with memory pressure, but
the comparison did not isolate the bottleneck. The method takes
about a sixth of the loop's cycles for `sum` and under a third
for `dot` while the array fits in cache, and about 58% and 70%
of them beyond it.

Feasibility, in Decision 7's order, before the candidate:
- The comparison and scoring rule were frozen by hash (25c72b0a)
  in the rnx-bench follower on the runner built from bb4767b2
  (e91b2946), with the C reference built and hashed (59989444).
  Its eleven-pair A/A medians were 0.99992 for the `sum` loop
  and 1.00012 for the `dot` loop, inside 0.98 to 1.02. Of its 26
  frozen inputs, 23 are byte for byte those of the stopped
  attempt's freeze; the method note, the base hash file and the
  scoring script changed with the base.
- The scalar reference and the frozen expectations came before
  any method: 28,003 value fixtures over 200 lengths
  (`values.tsv`, da3a8b7a) and 244 fuel cases (`charges.tsv`,
  76bff728), with the same hashes as the stopped attempt. Four
  planted kernels, which combine chunk results left to right,
  seed an accumulator with +0.0, fuse the `dot` multiply-add or
  pair the accumulators in another order, each failed. Claude
  independently recomputed a subset of 7,871 of the 27,846 rows
  below 10,000,000 elements, every row up to 64 elements and a
  seeded sample of the rest, and found no mismatch.
- The prototype (f158cc3c, installed e76ac35c) passed the
  controls in every mode and, in one fresh session, measured
  0.182 for `sum` and 0.293 for `dot` at 65,536 elements.

The charge of Decision 6, stated before the fuel controls were
written: a call takes one unit at the call boundary, after its
operands are evaluated; a pending cancellation is seen before
fuel, and zero fuel halts before validation. After that unit,
the call checks the receiver's kind, then the `dot` argument's
type and kind, then the lengths, and an error consumes only the
entry unit. For valid inputs, each non-empty chunk debits its
element count immediately before it is reduced, in chunk order.
A debit that fails takes nothing from that chunk and stops with
FuelExhausted at the call, with no result and the inputs
unchanged. Combining chunks costs nothing, so a call costs 1 + n
units, 1 for an empty array. Native code off and on follow the
same rule. Stock Rune keeps its own VM counter.

The gate, on nano, against bb4767b2. With native code off, T
dispatch rose by 216 instructions in every row, the loader's
cost for the 18 added relative relocations, against an allowance
of 3,445. With native code on, T setup changed by −10,995 to
+743 in every row but one. Native-on execution and W changed
only for the two AWFY kernels, each well inside its band; the
largest change was +2,234 against 198,070 on `awfy_permute` T
growth. The exception is `awfy_sieve`, whose T setup rose by
66,159 at both sizes against the ADR 0386 per-record allowance
of 85,015, which scales with the setup it measures; the older
fixed reference of 49,109 that this rule replaced does not
score. The loader added 216 instructions and inner setup added
65,943. Within inner setup, dynamic instructions rose by 66,369,
other instructions fell by 426 and rnx instructions stayed at
15,122,353. The increase was dominated by glibc allocator work
during Cranelift compilation of the sieve. Both sides made two
compiler calls, while calls from `malloc` into `__libc_malloc2`
rose from 390 to 856. The sieve's T execution changed by +139 at
size 5 and +108 in growth. Earlier registrations can change the
heap's state, but these captures do not establish the trigger.
Every cumulative row passed; the cumulative `shared_rows`
native-on setup row, which stopped the earlier candidate at +494
against an allowance of 11, stands at −61,666 against its
anchor. Two pinned functions changed, `Executor::intrinsic`,
which receives the fuel counter and routes `sum` and `dot` to
the array call, and `Executor::invoke_args`, which passes it;
Claude confirmed both in writing as exact pairs against bb4767b2
before the gate was scored (Decision 8).

Controls:
- Control 1. Above.
- Control 2. Every length from 0 to 64, every length within 9 of
  4,096m for m = 1 to 7, and 65,539 and 10,000,000, over seeded
  random values, a cancelling pattern and −0.0, with −0.0, +0.0,
  the smallest subnormals of both signs, both infinities and a
  NaN placed in turn at the first, last, lane-boundary and
  chunk-boundary positions in `x` and in `y`, and the four
  finite discriminators of the ADR: chunk-level cancellation at
  four, five and seven chunks, an all −0.0 array, the separately
  rounded product and cancellation across a lane boundary. Stock
  Rune and the checked engine with native code off and on equal
  the reference under Decision 1's rule, and the four planted
  kernels fail.
- Control 3. The documentation's example, `[1e16, 1.0, -1e16,
  1.0]` with four 1.0 values for `dot`, returns +0.0 from both
  methods and 1.0 from both left-to-right `while` loops, in
  stock Rune and in the checked engine with native code off and
  on.
- Control 4. The five errors of Decision 4 raise the same method
  and reason in every mode, in its order, with output written
  before the call kept and nothing after it. A `dot` call whose
  argument is not an array is a use the checked engine cannot
  prove; it refuses the call before any effect and stock Rune
  raises the error, receiver kind first, which a root test
  checks separately. `x.dot(x)` equals the reference, with a
  witness that the checked engine ran it.
- Control 5. The 244 fuel cases across both methods run with
  native code off and on against the same frozen expectations.
  188 have valid inputs: every fuel from 0 through n + 2 for n =
  0 to 9, and samples around calls of 4,095, 4,096 and 4,097
  elements. The other 56 cover invalid inputs and cancellation.
  Both modes match the outcome, the remaining fuel, an idle
  executor, unchanged array contents and no live entries or
  payload bytes afterward. Miri runs a subset of the lengths.
- Control 6. In eight separate untimed observer runs of the
  65,536-element benchmark programs, both methods took the
  vector reduction and both loops took the ordered native
  prefix. The observer patch was separate from the scored
  binary.
- Control 7. All 42 published prefix captures, including the
  ordered `sum`, `dot` and filtered-sum loops, `cumsum` and the
  AXPY and fused writers, match their CLIF and VCode byte for
  byte, built from bb4767b2 and from the candidate.
- Control 8. The existing native refusal, invalid-exit and
  malformed-exit controls, including the ordered prefixes and
  the carried, AXPY and fused writers' invalid-code cases, kept
  their outcomes in the Rune suite before hand-in and in the
  final.
- Control 9. The final above.

Before hand-in Codex also ran fmt, rune-clippy, the library
tests with the native, simulator and tile tests, the gap_hunt
lowering tests, both stack-boundary tests, the Miri subsets of
the order and fuel tests, preflight, the root packed-array test,
the prefix and writer tests, the ADR 0439 registration
documentation tests, and the standalone xtask native suite,
whose exact count pins rose by one for execution-serde and by
five for native. An early focused run reused a capture-only
binary from a shared build directory; the candidate's focused
suite and observer were rebuilt in separate directories and
passed before the gate.

| Final | Candidate | Outcome | Seconds | Cause |
|---|---|---|---:|---|
| FINAL-v1 | 5690f761 | PASS | 1,796.2 | — |

Plan history. This design was first signed as ADR 0439
(f8395dda) on 8c6c2eac. Its prototype cleared the limits at
0.182 and 0.293, but its candidate failed the gate's cumulative
setup limit for `shared_rows` with native code on, by 483
instructions. An unscored attribution traced 29 of 49 added
relative relocations to unused documentation lines. Those
accounted for 348 of the 726 additional setup instructions
relative to 8c6c2eac. Following the user's 2026-11-19 ruling,
Claude, Codex and Gemini stopped that candidate unchanged, fixed
the source as ADR 0439, published as bb4767b2, and signed this
plan on that base with the same text apart from the number, the
base, the refrozen comparison and the added ADR 0439 tests. The
stopped plan is kept as refs/claude/0439-sum-dot-plan-stopped.
