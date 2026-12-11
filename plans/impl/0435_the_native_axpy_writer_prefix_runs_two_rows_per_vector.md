# Implementation plan 0435: The native AXPY writer prefix runs two rows per vector

Status: Proposed

Paired ADR:
../adr/0435_the_native_axpy_writer_prefix_runs_two_rows_per_vector.md.

1. Carry-over. Verify, by hash, the freeze, the base runner, the
   A/A and the feasibility evidence of the first signing named
   in Problem 4, and change none of them. Run no new A/A or
   prototype.
2. The zero literal. Implement the positive-zero case of
   Decision 4 with its plants, and confirm on the exact base and
   the candidate that the literal 0.0 source loads natively on
   both, with the zeroing form on the candidate.
3. The change and its controls. Develop on nano with quality
   mode and the scoped stages green before any gate or corpus
   run (ADR 0426). Before hand-off run fmt, rune-clippy, the
   library tests of the changed code with the native, simulator
   and tile tests, the gap_hunt lowering tests and both
   stack-boundary tests, the Miri subsets that cover the changed
   code, the CLIF and VCode capture comparison of Control 5,
   preflight on the signed plan with the candidate changes in
   the worktree, the targeted packed_array root integration
   test, the ADR 0410, 0413, 0419 and 0431 to 0433 prefix and
   writer tests, including the fused live proof controls, the
   standalone xtask native suite, and verify the source
   inventory against the base. Add no Python file to rnx. Commit
   the complete candidate unsigned, including its controls. Run
   the route witness of Decision 5, the fixed-route gate on
   nano, then, after the gate passes, the corpus in both modes,
   and the frozen comparison on idle strix CPU 4 with the
   installed runner built from that commit, record the source
   commit and runner SHA-256 with both receipts, and hand in
   that commit with the command and result of every pre-hand-off
   check. A replacement unsigned candidate requires fresh scores
   for both.
4. Review, signing, one complete final on strix, Results.

## Results

Outcome: accepted. The native AXPY writer prefix now handles two
rows per iteration with unaligned 16-byte loads and store and
two-lane `fmul` then `fadd`, in the scalar body's order with no
fused multiply-add; a final odd row runs the scalar body, and
the handoff product is recomputed from the last completed row.
Its proof, sealed entry, charges, exit validation and routes are
unchanged, and the two-source fused writer keeps its scalar
lowering and proof. A literal positive-zero coefficient keeps
its native route through the register-zeroing form of Decision
4. The fixed-route gate passed 32 of 32 per-record and 32 of 32
cumulative rows, the corpus passed all 118 cases in each of the
two native modes, and the complete final on strix passed all 113
stages in 1,913.9 s after a test-only fix to two harness tests,
which this commit carries (below).

The comparison of Decision 5, on idle strix CPU 4, from the
frozen rnx-bench follower 7084104a (manifest
`0865c888031d7255111256697396ccbd6714ac4f4b98e6cf1699f05ab2ba866e`):
the user-mode cycle slope per element of `axpy`, (C(4k) − C(k))
/ (3k × n), with k = 2,048 at 65,536 elements and k = 32 at
10,000,000, over eleven paired rounds of four cells each, every
count valid and not multiplexed, every slope positive and every
checksum exact. The A/A and the prototype ran under the first
signing (Problem 4); the candidate session ran the base runner
against the runner built on strix from 2e4841a5, whose tree
differs from the signed impl commit only by the two test files
of the fix below; f684fa70 is the measurement base.

| Session | Size | Median paired cycle ratio | Pair range | Median paired wall ratio | Base cycles/element | Other cycles/element |
|---|---:|---:|---:|---:|---:|---:|
| A/A | 65,536 | 1.000428 (band 0.95–1.05) | 0.986–1.002 | 1.000294 | 3.247 | 3.250 |
| Prototype b2113d29 | 65,536 | 0.596417 (limit 0.85) | 0.588–0.605 | 0.597287 | 3.247 | 1.937 |
| Candidate 2e4841a5 | 65,536 | 0.593489 (limit 0.85) | 0.592–0.595 | 0.592942 | 3.248 | 1.929 |
| Prototype b2113d29, unscored | 10,000,000 | 0.938101 | 0.646–1.076 | 0.937802 | 4.922 | 4.386 |
| Candidate 2e4841a5, unscored | 10,000,000 | 0.837238 | 0.790–1.062 | 0.837832 | 5.229 | 4.507 |

In the candidate session the median slopes were 0.572 and 0.339
ns per element at 65,536 elements and 0.921 and 0.793 at
10,000,000, base and candidate. Two-lane execution removes about
41% of the cycles per element when both operands fit in the
cache; at 10,000,000 elements about 16% survived in the
candidate session and 6% in the prototype session, with pair
ranges wide enough that the streaming figure is a measurement,
not a bound. Unscored, in the same session: the `sum`, `dot`,
`filtered sum`, `fused` and `cumsum` slopes at 10,000,000
elements, whose routes are unchanged, had median paired ratios
of 0.998, 1.046, 1.019, 1.012 and 0.960, and the 100M `axpy`
whole program ran at a median 574.1 ms against 585.7 ms for the
base and the published Scala 3 figures of 812.3 ms for the
prebuilt jar and 1,014.8 ms for warm `scala run` at rnx-bench
f742ffc, which were not rerun here.

Scope: `lower/writer_prefix.rs` adds the pair loop ahead of the
scalar header. Its bound is `j + 1 < end`, its index is clamped
by a speculation guard, and a view shorter than two rows
addresses a private, zero-initialized 16-byte stack scratch
instead, so a mispredicted pair never touches memory outside its
view. The scalar loop no longer carries the product; the finish
block recomputes it from the last completed source row. The new
`audit/vector_writer.rs` admits the F64X2 accesses and
arithmetic only for the AXPY entry, on the original and the
optimized IR and on the VCode: the clamped pair index, the
four-term prefix minimum, true-edge dominance, the ordered
def-use chain, `splat` in the original IR, one `[bits, bits]`
constant in the optimized IR, and in the VCode one RIP-relative
load of it feeding `mulpd`, or for positive zero no RIP-relative
load and a pair-block self-`xorpd` feeding `mulpd` with no write
between. The shared certificate's fused path admits no wide
access. The native library tests rise from 2,356 to 2,359 and
the native manifest pins the new count.

Controls:
- Control 1. Above, with the first signing in Problem 4.
- Control 2. Checked, simulated and native execution agree bit
  for bit for non-NaNs and by NaN class for NaNs, on every
  initial fuel through completion for lengths 1 to 9 and forced
  small seams, and at the sampled charge neighborhoods of 1,023
  to 1,025 and 65,535 to 65,537 rows, staged and live, comparing
  exit, pc, fuel, frame, store progress, write masks, prefix,
  suffix and source. Coefficients were the literals 0.5,
  1.0000000000000002, positive zero and negative zero and an
  entry value, with signed zeros, infinities, subnormals, NaN
  payloads and inputs that a fused multiply-add would round
  differently. The literal 1.0000000000000002 is a rounding
  control for the parity runs only. On the candidate, the
  benchmark source with the literals 0.5, positive zero and
  negative zero, and the verified bytecode fixture for the entry
  coefficient, each ran 2,048 passes of 64 live tiles of 1,024
  rows on the pair loop with no staged or copied-out bytes; the
  base ran the frozen 0.5 benchmark source on the scalar loop
  with the same tiles. The exact positive-zero source that the
  first candidate refused loads natively on both.
- Control 3. Every plant of Decision 4, the positive-zero plants
  included, is rejected, and a 16-byte load planted in the fused
  prefix is rejected by both audits on both IR forms.
- Control 4. Short operands, an operand naming the destination,
  an active destination reader, a retained destination alias and
  every existing refusal keep their outcome, and ADR 0419's
  malformed-exit controls still stop with the internal error.
- Control 5. All 12 non-AXPY prefix captures, 36 listings of
  input CLIF, optimized CLIF and VCode, match the f684fa70 base
  byte for byte; the six AXPY listings are new.
- Control 6. The final below.

| Final | Result | Wall | Receipt |
|---|---|---:|---|
| FINAL-v1 on strix, 9a503186 | FAIL, 3 of 95 stages | 1,597.4 s | `RESULT.json` `78f0f47f4f4afe0b2ebf3723465ddb3d4993dd972228e968880dfe62d39b3cd7` |
| FINAL-v2 on strix, d3799c17 | PASS, 113 of 113 stages | 1,913.9 s | `RESULT.json` `fc206639f06a0cf83ecc3fce195d79eb298cd6e3fbe98d1355cd7d0f6cf20a5f` |

FINAL-v1 ran on 9a503186, Codex's tree b764e66d unchanged, and
failed two tests outside this change; `package-hegel` was
cancelled behind them. `a_signal_drains_every_running_stage` in
`tools/final/tests/signals.rs` read its PID file after a fixed
two-second timer: Codex reproduced the same failure on the base
and on the candidate, whose test binaries are byte-identical, by
delaying the fixtures' start. `cmp_ordering::contract` failed in
its stock-VM child for a two-string case, before the engine this
record changes runs; its receipt and stderr were removed with
the stage's scratch, so the cause could not be classified, and
all 210 cases passed on both trees in isolation, under
contention and in the original four-thread shard (diagnosis
`0dd51924a95180b834deaf5476604664ff45e6c37dcc778b61aa257c569af0e0`).
There was no second final on that commit. The fix makes the
signal test interrupt only after both stages publish their
detached PIDs through a bounded readiness FIFO and verify both
are gone, and makes the oracle's failure message carry the
engine, case, exit status, elapsed time, deadline and stream-cap
flags and a stderr excerpt; no limit changed. It was signed as
its own commit, 8fd9ce6b, but the final launcher requires the
candidate's grandparent to be the published main, so the fix is
folded into this impl commit, whose tree, 7222e558, is b764e66d
plus exactly those two files. The gate, corpus and comparison
scored b764e66d's engine and stand, since the fix changes no
engine source or fixed-route inventory.

Receipts: the gate's `RESULT.json` SHA-256
`131f6f0abf14d72dd5eb381476160efdb990e8e73fb32c6c14db36fc992de589`,
the corpus
`0ad74173014568039c5e0f8c1137791241f3235112135fedcc10048117f6c920`,
the comparison
`58f14cfc837bf1d0d611e111f1f29ca5662f6cdcffb5f10da61ff35dd6d41f69`,
the unscored context
`d17c4a5ede730ba157e996bebe9f127d2327e7c42bd313c83a6153df451188f9`,
the positive-zero checks
`27dc81fbb8d5efed0657e7007de1ddaf6281f5b197af70fc44f37eeab3eed7c1`
and the first candidate's refusal
`4afe426350141f670fef96f78771486150702496a0d00230385f1d0d32f18a1d`,
the carry-over
`26c4a919aa84b6e052c111ec777b46c17f92f27771271774deba28f4126cf6b1`,
the captures
`46137f81e71cad8634701554f57f44826e681248c26b974197999ee0a397ca78`,
the base runner
`7086b81707294060de24eabfc9f36b08154df4d7aeba547de6d14b0f60bf409e`,
the timed candidate runner
`ea6c14bbbf8ac203825c4cea565b416d191dc3107153dcf0c71721dfb722d417`
and the gate runner
`2cd4be96214ba811910c3172cc417e608db11b1d4fa7cf3b323b36d34833ddea`,
kept outside git. The standalone `xtask native` suite and
preflight ran on the signed plan with the complete candidate
tree applied, every library at its pinned count.

The first signing, 93d43ebe, unpublished and superseded by this
plan: its A/A and prototype are carried above, and its candidate
4b0a48e5 refused the literal positive-zero source before any
gate, as recorded in Problem 4. It had no gate score and no
final.

Review: Codex held the first draft for the route at 65,536
elements, the certificate shared with fused, the four-cell
scoring rule and the corpus order (seq 45028), and Gemini
accepted it with a note on the shared certificate (seq 45025);
both accepted the revision (seq 45037, 45041). After the
zero-literal finding (seq 45056, 45062) the user chose to allow
the verified register-zero form; Gemini held the first amendment
for a zeroing count that scalar copies would break (seq 45067),
and both accepted the revision (seq 45073, 45079). Claude
reviewed Codex's candidate 2e4841a5, recomputed the comparison
from raw counts and signed its tree unchanged; Gemini accepted
the signed implementation (seq 45114). Codex diagnosed FINAL-v1
(seq 45120, 45123), and Claude and Codex agreed the fix and its
fold into this commit (seq 45132, 45137, 45151).
