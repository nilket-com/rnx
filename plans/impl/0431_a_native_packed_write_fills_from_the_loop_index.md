# Implementation plan 0431: A native packed write fills from the loop index

Status: Proposed

Paired ADR:
../adr/0431_a_native_packed_write_fills_from_the_loop_index.md.

1. Baseline. On the published base f5cead93, build the installed
   runner and record its hash and host. Freeze the two sources of
   Decision 6 by hash, write them and the paired driver into a
   self-contained rnx-bench follower with tab-indented Python,
   because new Python cannot enter rnx, and run the A/A on idle
   strix CPU 4. Send the evidence.
2. Feasibility, per Decision 6, in its order: the empty source
   pair and the audit with its plants, then one bounded prototype
   at both sizes. Stop and report at the first that fails, with no
   scored gate and no final.
3. The change and its controls. Develop on nano with quality mode
   and the scoped stages green before any gate or corpus run (ADR
   0426). Before hand-off run fmt, rune-clippy, the library tests
   of the changed code with the native, simulator and tile tests,
   the gap_hunt lowering tests and both stack-boundary tests if
   lowering changed, the Miri subsets that cover the changed code,
   preflight on the signed plan with the candidate changes in the
   worktree, the targeted packed_array root integration test, the
   ADR 0410 and 0412 to 0419 prefix and writer tests, the corpus
   in both modes, and verify the source inventory against the
   base. Add no Python file to rnx. Commit the complete candidate
   unsigned, including its controls. Run the fixed-route gate on
   nano and the frozen comparison on strix CPU 4 with the
   installed runner built from that commit, record the source
   commit and runner SHA-256 with both receipts, and hand in that
   commit. A replacement unsigned candidate requires fresh scores
   for both.
4. Review, signing, one complete final on strix, Results.

## Results

Outcome: accepted. A counted loop in a file main that stores
`f(i)` into one packed F64 array, where `f` uses only the index,
literals and loop-invariant scalars, now runs natively, staged
below 65,536 elements and in live 1,024-row tiles at and above,
with the checked meaning of every row, fault and charge of
Decisions 1, 2 and 5. The fixed-route gate passed 32 of 32
per-record and 32 of 32 cumulative rows, the corpus passed all
236 cases in both native modes, and the one complete final on
strix passed all 113 stages in 1,909.8 s.

The measurement of Decision 6, on idle strix CPU 4 with five
shuffled paired samples per size after one warmup per runner,
from the frozen rnx-bench follower 734ea170. Every sample
printed `-1.25`.

| Program and runner | Median wall | Range | Median paired ratio |
|---|---:|---:|---:|
| 100M, base f5cead93 | 5,178.3 ms | 5,167.7–5,220.7 ms | |
| 100M, candidate e94600e0 | 354.4 ms | 351.0–354.4 ms | 0.0684 (limit 0.25) |
| 1M, base f5cead93 | 56.64 ms | 55.98–57.18 ms | |
| 1M, candidate e94600e0 | 9.94 ms | 8.98–10.17 ms | 0.1738 (limit 0.5) |

Each sample times the whole process, from launch through
allocation, `filled`, the fill loop and output to exit, so the
receipt has no phase split. The descriptive A/A of the base
against itself gave median paired ratios of 1.0001 at 100M and
1.0111 at 1M. The published Scala comparison at rnx-bench
c6485ee timed the same 100M build at 582.7 ms for warm `scala
run` and 380.1 ms for the prebuilt jar on the same CPU; it was
not rerun here. The candidate runner was built from e94600e0,
which has the same tree as the signed 64d44ac3.

Scope: the region analysis adds a `Fill` collection access,
proved by `prove_fill` for a file main loop whose store's value
is defined in the body by admitted operations over the index,
literals and slots that the body never redefines, with exactly
one charged store and one advance by one after it. A new
`CastI64ToF64` region node lowers to `fcvt_from_sint`; the audit
admits that conversion only for a fill. A fill's store addresses
the tile-local store counter, while the scalar frame keeps the
logical index and limit, so the body sees `lo + row` in every
tile. Integer division and remainder are admitted only by an
in-region constant other than 0 or -1, as the existing divide
audit requires; any other divisor refuses the region. The native
IR audit's zero-source branch rejects every load through either
packed base and accepts one store, clamped to the destination
length, at a row induction that starts at zero and advances by
one on a back edge that the store dominates; it runs on the
original and optimized IR, and a fill compiles only if both
pass. The sealed entry accepts an empty source pair only for a
region compiled as a fill, and every sourceful writer still
refuses a source shorter than its destination. An integer fault
in the value expression exits with `Retry`; `fill_retry` accepts
it only at a sealed `Retry` exit between the header and the
store, with the committed count equal to the row and the spent
fuel equal to the charges of the completed rows plus one, and
checked execution then resumes at that pc with the committed
prefix and the restored outer fuel. A tile that is not the last
continues only after a `Fuel` exit; for the existing writers no
other exit with fuel left was valid there, so their routes are
unchanged.

Controls:
- Control 1. Above.
- Control 2. Eight formulas, including `i as f64`, `(i % 1000)
  as f64`, a cast that rounds past 2^53, a literal integer
  division, negation, signed zero and an infinity, match checked
  execution bit for bit at lengths 0, 1, 1,023, 1,024, 1,025,
  65,535, 65,536 and 65,537, staged below 65,536 and in live
  tiles at and above. `x[i] = i as f64` with a limit one below
  the length matches across a forced staged seam of width 127
  and a real live seam, with native calls on both sides and the
  untouched last element kept.
- Control 3. A fuel sweep of eleven budgets at the loop start
  and around the first seam, on forced staged tiles of width 4
  and on live tiles, leaves exactly the paid rows written and
  every other element, including planted values on both sides of
  the seam, unchanged, with the checked error and fuel.
- Control 4. An index-dependent overflow in the first tile, a
  later tile that is not the last with outer fuel above its tile
  cap, and the last tile, staged and live, keeps exactly the
  earlier rows, reports the checked error and fuel and takes the
  `Retry` exit natively. An invariant integer zero divisor
  errors at the first row and a runtime nonzero divisor gives
  the checked result, both with zero native calls.
- Control 5. Destination load, vacant-source load, off-row store
  and duplicate store plants are refused by the audit on the
  original and optimized IR; an injected bad exit pc and bad
  count on the first and second live call stop with
  `NativePackedWriteExit` and the committed prefix, and an
  injected boundary refusal falls back to checked execution.
- Control 6. Reading the destination, reading another packed
  array, a parameter value, an f64 to i64 cast, a divisor of -1,
  a second store to either array, I64 and Bool destinations, a
  carried value and a call are refused; a sourceful writer
  refuses an empty or short source at the sealed boundary.
- Control 7. The existing packed sum, dot, filtered sum, Bool
  count, AXPY, carried cumsum and fused loops pass their route,
  result and audit controls, and all 14 prefix captures of those
  seven loops at 65,536 and 1,000,000 rows, 42 listings of input
  CLIF, optimized CLIF and VCode, match the f5cead93 base byte
  for byte (receipt
  `c30ca27e1509b3bc3f4f1dd36bde840c6003e4bc7fd418e453cca03fdcd2df52`);
  this comparison ran on nano after signing, against e94600e0,
  which has the signed tree.
- Control 8. The final below.

| Final | Result | Wall | Receipt |
|---|---|---:|---|
| FINAL-v1 on strix, 64d44ac3 | PASS, 113 of 113 stages | 1,909.8 s | `RESULT.json` `aee598520d95a3583f473eb1389f969fd882cc87d90c9dce04f22c83ff7dc2d5` |

Receipts: the gate's `RESULT.json` SHA-256
`1d7745dc3c54ba169d260077da4cbf2de7dc276cbf488e2e4eb269e0286e07b5`,
the corpus
`c5605610f074af41aafa419b5fa65862806142e318c031f983cae3dcf49e8880`,
the comparison
`e0ea23c3ae3f1fb2e1c3d956b1710933ec4859580b5400bfa7dc48d8d7fab7cb`,
the A/A
`9e7f39e0d9efea7ed999f80d59423ca3e1491d80b04ce65f7831ce94ddfa235b`,
the base runner
`ae9e8926f5378b5c59048d03173ec6fc24738a9d448c9b9fd01b05c2c1ce31a1`
and the candidate runner
`c734c7b2bc90a25cb71bf319613df29f349bca965b8d60e9e5c83142c259b67e`,
kept outside git.

Review: Gemini held the first draft for the new cast, the logical
index across tiles and fault exits from tiles that are not the
last (seq 44430). Codex held it for the same index, the sealed
empty source, the scalar scope and a valid live `Retry` (seq
44433), then for the fault-route controls, the vacant-source proof
and the A/A criterion (seq 44441), and then for the divisor
wording (seq 44452, 44462). Both accepted the revision (seq 44467,
44471). Gemini accepted the signed implementation with no findings
(seq 44509).
