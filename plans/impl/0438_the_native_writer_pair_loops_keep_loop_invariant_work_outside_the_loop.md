# Implementation plan 0438: The native writer pair loops keep loop-invariant work outside the loop

Status: Proposed

Paired ADR:
../adr/0438_the_native_writer_pair_loops_keep_loop_invariant_work_outside_the_loop.md.

1. Baseline. On the published base 67670346, build the installed
   runner and record its hash and host. Freeze the crumble
   sources at both sizes, checksums, pass counts, role order,
   driver, band, limit and stop rules of Decision 5 by hash in a
   self-contained rnx-bench follower with tab-indented Python,
   because new Python cannot enter rnx, and wrap `perf` with
   `env -u PERF_BUILDID_DIR` so the runner keeps its native
   engine. Build the plain C reference loops with a recorded
   compiler, flags and source hash. Run the eleven-pair A/A for
   `axpy` and for `fused` at 65,536 elements on idle strix CPU
   4. Send the evidence.
2. Feasibility, per Decision 5, in its order: the listings and
   the audit with its plants, then the route witnesses of
   Control 2, then one bounded prototype timed with the frozen
   installed-runner settings at 65,536 elements for both
   kernels, with the 10,000,000-element slopes and the C
   reference loops taken in the same session and kept unscored.
   Stop and report at the first that fails, with no scored gate
   and no final.
3. The change and its controls. Develop on nano with quality
   mode and the scoped stages green before any gate or corpus
   run (ADR 0426). Before hand-off run fmt, rune-clippy, the
   library tests of the changed code with the native, simulator
   and tile tests, the gap_hunt lowering tests and both
   stack-boundary tests, the Miri subsets that cover the changed
   code, the CLIF and VCode capture comparison of Control 5,
   preflight on the signed plan with the candidate changes in
   the worktree, the targeted packed_array root integration
   test, the ADR 0410, 0413, 0419, 0431 to 0436 and 0438 prefix
   and writer tests, including the AXPY and fused vector
   controls of ADRs 0435 and 0436, the standalone xtask native
   suite, and verify the source inventory against the base. Add
   no Python file to rnx. Commit the complete candidate
   unsigned, including its controls. Run the route witnesses of
   Control 2, the fixed-route gate on nano, then, after the gate
   passes, the corpus in both modes, and the frozen comparison
   on idle strix CPU 4 with the installed runner built from that
   commit, then the exact instruction counts of Decision 6,
   record the source commit and runner SHA-256 with both
   receipts, and hand in that commit with the command and result
   of every pre-hand-off check. A replacement unsigned candidate
   requires fresh scores for both.
4. Review, signing, one complete final on strix, Results.

## Results

Outcome: accepted. The native AXPY and two-source fused writer
pair loops no longer recompute work that does not change between
iterations. After Cranelift's mid-end has run, the
scratch-guarded bases, the comparisons against two that select
them, constants and, for AXPY, the coefficient splat move to the
entry block, so the pair loop keeps only the pair-index clamp,
its loads, arithmetic and store, the index step and the loop
test. The bound, recognition, sealed entries, charges, exit
validation, routes and every other lowering are unchanged, and
the IR and machine audits follow the new form. The fixed-route
gate passed 32 of 32 per-record and 32 of 32 cumulative rows,
the corpus passed all 118 cases in each of the two native modes,
and the complete final on strix passed all 113 stages in 1,824.1
s (FINAL-v1, RESULT `436e10d4`, STORAGE `6595aa98`).

The comparison of Decision 5, on idle strix CPU 4, from the
frozen rnx-bench follower aa478e02 on rnx-bench 0d832ca (freeze
`36c51ac8a37ebf492a823cba8e157dba2fce0b252767a409547e6ff5a11a725a`):
the user-mode cycle slope per element, (C(4k) − C(k)) / (3k ×
n), with k = 2,048 at 65,536 elements, k = 32 for `axpy` and k =
22 for `fused` at 10,000,000, over eleven paired rounds of four
cells each, every count valid and not multiplexed, every scored
delta positive and every checksum exact. The base runner was
built from the published 67670346, whose engine is f2577eba's,
and the candidate session timed the runner built from 4bb3d639,
whose tree is the signed impl commit's. The C reference rows
time a plain SSE2 loop for each kernel, built with `gcc -O3
-std=gnu11 -march=x86-64 -msse2 -mno-avx -ffp-contract=off
-fno-fast-math`, against the rnx runner of the same session,
under the same pass-count protocol.

| Session | Kernel, size | Median paired cycle ratio | Pair range | Median paired wall ratio | Base ns/element | Other ns/element |
|---|---|---:|---:|---:|---:|---:|
| A/A | `axpy`, 65,536 | 0.998815 (band 0.98–1.02) | 0.968–1.007 | 1.003512 | 0.342 | 0.342 |
| A/A | `fused`, 65,536 | 1.000015 (band 0.98–1.02) | 0.978–1.006 | 0.998437 | 0.429 | 0.429 |
| Candidate 4bb3d639 | `axpy`, 65,536 | 0.744264 (limit 0.85) | 0.734–0.755 | 0.745968 | 0.342 | 0.255 |
| Candidate 4bb3d639 | `fused`, 65,536 | 0.821105 (limit 0.90) | 0.790–0.844 | 0.825079 | 0.438 | 0.357 |
| Candidate, unscored | `axpy`, 10,000,000 | 0.950248 | 0.842–1.185 | 0.950826 | 0.793 | 0.754 |
| Candidate, unscored | `fused`, 10,000,000 | 0.983543 | 0.945–1.188 | 0.982606 | 0.944 | 0.930 |
| C over candidate, unscored | `axpy`, 10,000,000 | 0.798464 | 0.728–0.912 | 0.807371 | 0.751 | 0.605 |
| C over candidate, unscored | `fused`, 10,000,000 | 0.833817 | 0.756–0.857 | 0.833105 | 0.927 | 0.774 |

At 65,536 elements two-lane AXPY went from 0.342 to 0.255 ns per
element and `fused` from 0.438 to 0.357, so removing the
invariant work took 26% of AXPY's cycles and 18% of `fused`'s
while the arrays fit in the cache. At 10,000,000 elements the
unscored median cycle ratios were 0.950 for `axpy` and 0.984 for
`fused`. The candidate used fewer cycles in eight of eleven
`axpy` pairs and seven of eleven `fused` pairs. The same-session
C loops ran at 0.605 and 0.774 ns per element against the
candidate's 0.751 and 0.927, so rnx is still about a quarter
slower than plain C on `axpy` and a fifth on `fused` once the
arrays exceed the cache. The change leaves a gap to C in both
kernels.

Decision 6, the exact user-mode instruction count for `axpy` at
10,000,000 elements, over the same pass windows (k = 32 and
128), with the pair loop's share taken from the emitted header,
body and back edge on their taken paths weighted by their visit
counts, so each entry's terminating test counts inside the loop:

| Runner | Inside the pair loop, per element | Outside, per element | Total, per element | Outside, per tile |
|---|---:|---:|---:|---:|
| Base 67670346 | 10.502930 | 1.210138 | 11.713068 | 1,239.1 |
| Candidate 4bb3d639 | 7.502930 | 1.215978 | 8.718908 | 1,245.1 |

Per element, the candidate retires three fewer instructions
inside the pair loop, 7.50 against 10.50, and the same 1.2
outside it. The outside figure is everything else, including the
runner, dispatch, the scalar rows and the tile boundaries; it is
about 1,240 instructions per 1,024-row tile and was not
attributed further. AXPY retired about 26% fewer instructions at
10,000,000 elements, while its median paired wall-time ratio was
0.951. This is consistent with memory pressure, but the counts
do not identify the limiting resource or how much time the work
outside the loop costs. Whether the tile cadence or the store
path explains the gap to C is left to a later record.

Unscored, in the candidate session: the `sum`, `dot`, `filtered
sum` and `cumsum` slopes at 10,000,000 elements, whose routes
are unchanged, had median paired ratios of 1.004, 0.973, 0.996
and 1.074. The five `cumsum` wall-time ratios ranged from 0.997
to 1.084. The median was 7.4% above the base in this session,
against 0.4% in the parked session. Control 5's `cumsum` CLIF
and VCode captures match the base byte for byte. The cause of
the timing difference was not investigated. In five whole runs
each of the 100,000,000-element programs, `axpy` took a median
of 571.1 ms against 571.9 for the base, and `fused` 654.5 ms
against 653.1; every output was exact.

The emitted pair loops, counted from the machine code on the
taken path of one pair with the header branch and the back-edge
jump, base and candidate, with stack reloads in the pair loop:

| Entry | Base instructions | Candidate instructions | Base reloads | Candidate reloads |
|---|---:|---:|---:|---:|
| AXPY, literal 0.5 | 21 | 15 | 1 | 1 |
| AXPY, literal −0.0 | 21 | 15 | 1 | 1 |
| AXPY, literal +0.0 | 21 | 14 | 1 | 0 |
| AXPY, entry coefficient | 25 | 18 | 2 | 2 |
| `fused` | 26 | 20 | 3 | 6 |

Every new loop is shorter than the published one, as Decision 2
requires. The `fused` loop reloads six frame values per pair
against three before, three of them values the loop does not
read; the register allocator places them, and the loop met its
limit with them. Decision 2's text describes up to four reloads
per fused pair, a figure from the bounded attempt before the
plan was re-signed; the candidate has six. Decision 2 allows and
counts reloads and limits the loop's length, not its reloads, so
Claude and Codex agreed to report the difference here rather
than treat four as a limit.

Scope: `lower/pair_hoist.rs` runs after Cranelift's optimizer
and before register allocation. It moves the total, pure
instructions of the pair body (integer and vector constants,
comparisons, speculation-guarded selections, bitcasts and
splats) whose operands are defined in the entry block to just
before the entry terminator, leaving the per-row guard and
address in place. It also reloads the frame limit from its own
slot at each later signed limit comparison, so the value is not
kept in a register across the loop. `lower.rs` takes this path
for a certified pair writer: it optimizes, applies the move,
verifies the transformed function and compiles it, and the
production path audits the machine output and the transformed,
optimized IR, so the audits see exactly what was compiled.
`audit/vector_writer/pair_listing.rs` replaces ADR 0435's
same-block coefficient checks: it checks the pair loop's control
flow, rejects a comparison against two, a scratch selection, a
constant-pool load or a vector-register zeroing inside it, and
traces the certified coefficient, the exact RIP-relative
literal, ADR 0435's register-zeroing idiom for positive zero or
the entry-frame scalar's splat, from its single materialization
before the loop through permitted register copies to the
multiply on the entry and back edges. The literal's pool bytes
and displacement are still matched exactly. `audit/axpy.rs`
rebuilds the optimized-away limit argument for its
false-argument plant from the dominating entry-frame load. The
native library test count stays at 2,359.

The frame limit can be reloaded because nothing writes it during
a native tile call. The writer proof keeps the header test,
index, array slots and limit distinct
(`experimental_core/region/write_pair.rs`), AXPY's recognizer
rejects a body output to the limit and the fused prefix
recognizer rejects it independently, so the limit is never in an
exit write mask. The access map grants a frame store only for a
cell in an exit mask, the optimized-IR audit checks every frame
store against that permission, and the host sets the limit on
the private tile frame before each native entry. The pass
matches only the original entry load and offset and does no
clobber analysis of its own, so the guarantee is the admission,
the frame permissions and the call boundary; the parity matrices
corroborate it.

Controls:
- Control 1. Above.
- Control 2. ADRs 0435 and 0436's parity matrices pass unchanged
  for both writers, staged and live: every fuel through
  completion on lengths 1 to 9 and forced small seams, and the
  sampled charge neighborhoods at 1,023 to 1,025 and 65,535 to
  65,537 rows, values agreeing bit for bit for non-NaNs and by
  NaN class for NaNs. On the frozen benchmark source, the route
  witnesses saw the candidate run 2,048 passes of 64 live tiles
  of 1,024 rows on the pair loop for each kernel, with no staged
  or copied-out bytes.
- Control 3. Every plant of Decision 4 is rejected. In the pair
  loop: a comparison against two, a scratch `cmovae`, a
  RIP-relative constant-pool load and a vector-register zeroing.
  For AXPY: a load that overwrites the saved coefficient before
  its use, the product fed back into the saved register, a
  multiply of the temporary by itself, a multiply into the saved
  register, a jump inserted before the permitted copy and an
  extra block boundary there. For positive zero: the zeroing
  idiom deleted, replaced by OR, taken from another register or
  repeated. A fixture padded to exactly the published
  instruction count fails the strictly-shorter check, which
  lives in the tests and is not a production refusal. The
  conditional block-parameter plants do not apply, since the
  change moves dominating definitions and adds no loop-carried
  parameters. Every existing plant, ADRs 0435 and 0436's
  included, is still rejected.
- Control 4. Every existing refusal and malformed-exit control
  keeps its outcome.
- Control 5. All 30 captures of the 10 non-writer workload and
  size pairs, input CLIF, optimized CLIF and VCode of `count`,
  `cumsum`, `dot`, `filtered sum` and `sum` at two sizes, match
  the 67670346 base byte for byte. The 4 writer pairs match in
  input CLIF, and their optimized CLIF and VCode are new.
- Control 6. The final below.

The finals of this record's engine, each on its own signed
candidate:

| Final | Candidate | Outcome | Seconds | Cause |
|---|---|---|---:|---|
| FINAL-v1, as ADR 0437 | ad2c2086 | FAIL | 1,611.2 | two `rune-suite` `gap_hunt::cmp_ordering` children on the stock engine timed out at 20 s; the libtest leader threads were observed asleep on a futex in the deadline snapshots |
| FINAL-v2, as ADR 0437 | 64e33de4 | FAIL | 1,584.7 | `final-controls` `scheduling.rs`: 20 s readiness waits |
| FINAL-v1 | 22bcf8e2 | PASS | 1,824.1 | — |

Plan history. The first signed plan, b3c136fb, required that the
pair loop reload nothing from the stack. Its Step 2 stopped
before candidate timing: with the invariants moved out, the
listings still reloaded 1 frame value per 0.5 or negative-zero
AXPY pair, 0 at positive zero, 3 per entry-coefficient pair and
6 per `fused` pair (receipt
`ee62096ca6d1d365129879fe9fea73bd7b94f1603c34747b960d4b3ad5d0584b`).
Claude and Codex agreed one bounded, untimed attempt to shorten
live ranges. It reached zero on the three literal AXPY forms but
left 2 on the entry form and 4 on `fused`
(`01301f0252667635d60b1e5bed685735078bfe29e09d1e9e2eba28eb5180d5bd`).
Because the reload ban stood in for the speed the limits
measure, the plan was replaced before candidate timing, reviewed
and re-signed as 003e9dac: reloads are counted, and each pair
loop must be shorter than the published one; the limits, the A/A
band and Step 1 carried over unchanged. On the re-signed plan,
the first prototype failed a retained optimized-IR control: it
reread the initial fuel from its frame slot before the prefix
debit, so the handoff proof could not tie the debit to the entry
fuel, and the fused proof refused while the AXPY live-writer
check returned false
(`5d85a611b9a3d90c6f0da46a464400dba0d9b64b646be205f5cecadd6b502f03`).
As with ADR 0436's foreign-map control, this was ruled a defect
in the prototype, not a feasibility result, since the prototype
had not been timed; the corrected prototype keeps the entry fuel
value and passed Step 2
(`b32408cd1fc7bb30aa4717f51661948b5d327a49b177511e60a51dfed403926f`).
That prototype kept the frame-limit reload and counted 1 reload
per literal or negative-zero AXPY pair, 0 at positive zero, 2
for the entry form and 6 for `fused`.

The first two finals ran while this record was numbered ADR
0437, and both failed tests outside this change. In the first,
two stock-engine `gap_hunt::cmp_ordering` children,
`constructor/Greater/imported` (case 62) and
`mixed-ordering/int-ordering/lt` (case 131), used 5 and 4 clock
ticks of CPU and timed out at their 20 s deadline; the libtest
leader threads were observed asleep on a futex in the deadline
snapshots. Codex replayed each of four selectors 110 times per
host, 440 runs each on nano and strix, including iterator case
47 on both engines. The slowest took 257 ms. Host samples around
the failure showed heavy write pressure while the final's Cargo
builds ran, with 22% full I/O pressure and 2.57 GiB dirty. A
per-thread deadline snapshot was folded into the second
candidate, whose final then failed on the scheduling control's
20 s waits. Three of the five finals since ADR 0429 had failed
on timed waits, so the user ruled on 2026-12-11 to fix the
final's overload first and paused this record. ADR 0437 did
that, publishing 67670346 with the all-thread deadline snapshot,
and this record was renumbered ADR 0438 and its plan re-signed
on that base as d91339ed. The only changes were the number, the
base and one list of prefix tests. The candidate drops the
snapshot that ADR 0437 now publishes and carries the parked
engine unchanged: its `experimental_native` tree is
byte-identical to ad2c2086's, and all five pair-loop listings
match the parked captures. The A/A, gate, corpus, comparison and
instruction counts were taken again on the new base. The parked
candidate had scored 0.749645 for `axpy` and 0.823218 for
`fused`.

Receipts: the gate's `RESULT.json` SHA-256
`33954480ffa52e9a02a65fd3cacb62c2e3a7ea42b3debba539d1632a22227e1a`,
the corpus
`602357b36167093149fc615ff7e0956959a0ae0b95de05fb5fba19ad0b47ac6e`,
the A/A
`e3a43e60c750676c0709ba95a6bb0e7249143a9ec5cb588bcca1cdf495eec89e`,
the comparison
`9784339402f1077791a20d8d3c856f72afc4fd73b9393d01d2da12c97059ce06`,
the unscored context
`4e684f8aa57ab90c30301df90b4a3757facf1537a233293b8161e1a32b87f4e8`,
the instruction count
`afce2437acbcfa0d022cd9b7b009ad999e940f7de9b445adb202cf1dc7ad8f19`,
the route witnesses
`e055c518f48a5e434b17eefdc4e89dc66ba4d57f47475c3c6a500a69e9847048`,
the listings manifest
`f2a84849feb27a0d4b1fb64205f0c7dc4e8005e6cb4b0933aaae758840446a83`,
the captures
`69db4d08db573e71f70ce997fc3941954137a12a5a7446f4547c52cc649c4fdc`,
the base runner
`1cabf84e34a8ad16d4daa0a99819673d3a4e04713e6ae1ca54d390a0a6e6fe51`,
the timed candidate runner
`cb99b2a4be46ed87f4e95323597828533279e900ebed3b97ae793c7c29972615`
and the gate runner
`4b4dd79b54c719b34a05ba6ccc38926f5c3bdc3be9e195fb8cf9fb6a758f02aa`.
