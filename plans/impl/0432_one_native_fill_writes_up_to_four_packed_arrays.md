# Implementation plan 0432: One native fill writes up to four packed arrays

Status: Proposed

Paired ADR:
../adr/0432_one_native_fill_writes_up_to_four_packed_arrays.md.

1. Baseline. On the published base a90000a3, build the installed
   runner and record its hash and host. Freeze the three
   programs of Decision 6 by hash, write them and the paired
   driver into a self-contained rnx-bench follower with
   tab-indented Python, because new Python cannot enter rnx, and
   run the A/A on idle strix CPU 4. Send the evidence.
2. Feasibility, per Decision 6, in its order: the fill entry
   with two destinations and the fill audit with its plants,
   then one bounded prototype that already moves the
   one-destination fill onto the new entry, timed with the
   frozen installed-runner settings. Stop and report at the
   first that fails, with no scored gate and no final.
3. The change and its controls. Remove the empty source pair and
   its `zero_source` mode, and split the fill capability from
   the write-pair capability. Develop on nano with quality mode
   and the scoped stages green before any gate or corpus run
   (ADR 0426). Before hand-off run fmt, rune-clippy, the library
   tests of the changed code with the native, simulator and tile
   tests, the gap_hunt lowering tests and both stack-boundary
   tests if lowering changed, the Miri subsets that cover the
   changed code, the CLIF and VCode capture comparison of
   Control 7, preflight on the signed plan with the candidate
   changes in the worktree, the targeted packed_array root
   integration test, the ADR 0410 and 0412 to 0419 and 0431
   prefix and writer tests, the corpus in both modes, and verify
   the source inventory against the base. Add no Python file to
   rnx. Commit the complete candidate unsigned, including its
   controls. Run the fixed-route gate on nano and the frozen
   comparison on strix CPU 4 with the installed runner built
   from that commit, record the source commit and runner SHA-256
   with both receipts, and hand in that commit with the command
   and result of every pre-hand-off check. A replacement
   unsigned candidate requires fresh scores for both.
4. Review, signing, one complete final on strix, Results.

## Results

Outcome: accepted. A counted loop in a file main that stores
once per iteration into each of one to four distinct packed F64
arrays, each value computed in that iteration from the index,
literals and loop-invariant scalars, now runs natively through
one fill writer, staged below a loop limit of 65,536 and in live
1,024-row tiles at and above, with the checked meaning of every
row, fault and charge of Decisions 1, 3 and 5. The one-array
fill of ADR 0431 runs on the same writer, and the write-pair
entry accepts only a source that covers its destination again.
The fixed-route gate passed 32 of 32 per-record and 32 of 32
cumulative rows, the corpus passed all 236 cases in both native
modes, and the one complete final on strix passed all 113 stages
in 1,832.8 s.

The measurement of Decision 6, on idle strix CPU 4 with five
shuffled paired samples per program after one warmup per runner,
from the frozen rnx-bench follower 435c1c37. Every dot sample at
100M printed `-68750000.0`, at 1M `-687500.0`, and every build
sample `-1.25`.

| Program and runner | Median wall | Range | Median paired ratio |
|---|---:|---:|---:|
| dot 100M, base a90000a3 | 9,777.3 ms | 9,760.6–9,781.6 ms | |
| dot 100M, candidate cee81349 | 776.7 ms | 773.3–778.9 ms | 0.0794 (limit 0.25) |
| dot 1M, base a90000a3 | 103.99 ms | 103.57–104.91 ms | |
| dot 1M, candidate cee81349 | 13.98 ms | 13.73–14.73 ms | 0.1332 (limit 0.5) |
| build 100M, base a90000a3 | 351.9 ms | 349.2–358.1 ms | |
| build 100M, candidate cee81349 | 352.4 ms | 349.5–355.9 ms | 0.9977 (limit 1.05) |

Each sample times the whole process from launch to exit: a dot
sample covers allocation, both fills, the dot pass and output,
and a build sample allocation, one fill and output, so the
receipt has no phase split. The descriptive A/A of the base
against itself gave median paired ratios of 1.0001 for dot at
100M, 1.0033 at 1M and 1.0056 for the build. The published Scala
comparison at rnx-bench 51d459e timed the same 100M dot at 973.0
ms for warm `scala run` and 775.9 ms for the prebuilt jar on the
same CPU; it was not rerun here. The candidate runner was built
from cee81349, which has the same tree as the signed 2c79727a.

Scope: `prove_fill` now collects every packed store between the
header and the back edge, at most four, into a `Fill` proof that
records each store's pc and destination slot in bytecode order,
and refuses a repeated destination, a store to the index, limit
or test slot, a non-F64 destination, a charged site other than
the header and the stores, and any operation after the last
store other than the increment and the uncharged literal 1, unit
and release bookkeeping that it uses. The proof lives on the
sealed region outside the collection descriptor. Each exit
records `fill_prefix`, the number of stores before its pc in the
stopped row, zero for the final `Continue`, computed from the
proof when the region is sealed, so the check survives the
release of analysis nodes. The fill has its own sealed entry
with four destination base and length pairs, unused pairs null
with length zero; `call_fill` requires the sealed count and
equal nonempty destination slices. `Store::fill_packed_f64`
borrows every destination through `get_disjoint_mut` on the slot
table, which refuses two slots holding one owner, and checks
each generation, reader count and extent before it returns any
view. The driver in `commit/fill.rs` validates each exit's row,
its per-destination prefixes against `fill_prefix`, and its
spent fuel, (k+1)·q at the header, one more at the final
`Continue`, and (k+1)·q + 1 + m at a fuel or `Retry` stop inside
the row, advances a tile that is not the last only from a header
exit with outer fuel left, and on the staged route acquires
every publication borrow before it copies any prefix. The native
IR audit binds each store, by its source location, to its
ordinal and to that destination's base and length parameters,
requires one row induction for all stores, and walks the control
flow from entry so that every join agrees on the executed store
prefix, the stores occur in bytecode order, every return's
constant pc and status match the sealed prefix, and the header
is entered only with no stores or all of them; it runs on the
original and optimized IR. The empty source pair and the
`zero_source` mode are removed from the write-pair entry.

Controls:
- Control 1. Above.
- Control 2. One to four destinations, with a shared value,
  stores in reverse order and periods 61, 79, 101 and 103, and
  the Problem 2 pair, match checked execution bit for bit at
  lengths 0, 1, 1,023, 1,024, 1,025, 65,535, 65,536 and 65,537,
  with no native call at length 0, staged at positive limits
  below 65,536 and in live tiles at and above, with the expected
  calls, seams and committed and staged bytes. Unequal lengths
  with the limit below both, a forced staged seam of width 127
  and three destinations in source order also match; a
  destination shorter than the limit refuses before any native
  call and reports the checked error with the earlier rows
  written.
- Control 3. With two and four destinations, on forced staged
  tiles of width 4 and live tiles, a fuel sweep through every
  charged site of rows 0, 1 and either side of the first seam
  leaves each destination with exactly its paid rows, keeps
  planted values on both sides of the seam, and matches checked
  execution's error and fuel.
- Control 4. An index-dependent overflow before the first store
  and between the stores, in the first tile, a later tile that
  is not the last with outer fuel above its tile cap, and the
  last tile, staged and live, takes the `Retry` exit natively,
  leaves the first destination one row ahead when its store
  precedes the fault, and reports the checked error and fuel.
- Control 5. The plants of Decision 4 are refused on the
  original and optimized IR; the audit runs for one, two and
  four destinations, and the multi-store plants, swapped stores,
  a skipped store before the next store's fuel exit, an
  exchanged base and length pair and cross-destination reads,
  are placed on adjacent stores with two and four destinations.
  With one and two destinations, an injected bad pc, prefix or
  fuel on the first and second live call stops with
  `NativePackedWriteExit`, with the earlier tiles and the
  current tile, which the native call had already written,
  committed through its end; a refusal before the first call
  leaves every destination untouched, and before the second
  leaves the first tile committed. On the staged route a refused
  last destination and a malformed count leave every original
  value, natively and under Miri.
- Control 6. Two slots holding one array keep checked execution
  with checked results while distinct arrays run natively; five
  stores, a repeated destination, a destination read, another
  packed read, an I64 destination and a carried value are
  refused; the write-pair and three-array writers refuse an
  empty source at the sealed boundary.
- Control 7. The existing packed writers and readers pass their
  route, result and audit controls, and all 14 prefix captures,
  42 listings of input CLIF, optimized CLIF and VCode, match the
  a90000a3 base byte for byte on nano before signing (receipt
  `a4788da7ac026d20019e917dc52b1ddf6592d1598bbeb846ee492715edfe543f`).
- Control 8. The final below.

| Final | Result | Wall | Receipt |
|---|---|---:|---|
| FINAL-v1 on strix, 2c79727a | PASS, 113 of 113 stages | 1,832.8 s | `RESULT.json` `a10901080b6412ca81229e53c6e1f8ef8d9b0694bbd5a0089b8d6ac6c7fd8d86` |

Receipts: the gate's `RESULT.json` SHA-256
`d44d3528e4177b1762648e9d78d6daa624d821f66c0b39bf33ca9d0d35e58962`,
the corpus
`bb8a615bd84d84040f199f1a4debe54a453bf3d750641eac2601c47e7ce1e432`,
the comparison
`02f49252e0811213c4e65042c6e761849b72124bd85039d5017cb176f92e667d`,
the A/A
`9cc4abf4b29cfa3be285079812cd5d4b3f3a579a24bb9efdd358233174317bf0`,
the base runner
`e4cd5e7ac33677058079721ff5861b27db988fde5795ce5bcd5961dcfce5591a`
and the candidate runner
`0e13177b0be199be0442daad904040452096958cc1d59e6fe48613061a1fb4db`,
kept outside git.

A first unsigned candidate, 16fc76c2, failed the fixed-route
gate: its native `shared_rows` setup grew by 702 instructions
against an allowance of 662, because the fill proof sat in the
general collection descriptor. The replacement keeps the proof
on the region, its setup grew by 69, and it was scored afresh.

Known issue, not changed here: the standalone `xtask native`
command checks pinned library pass counts in
`rune/tools/xtask/manifests/native.json` that were already stale
at a90000a3; the native row pins 1,777 where this candidate runs
2,352 under the manifest's features, and the execution-serde,
legacy and embedding-inventory-doc rows are also stale. The
final reads only the features and selectors of that file and
checks executed tests against discovery, so it is unaffected.

Review: Codex held the first draft for the per-pc exit rule,
store order in the audit, staged publication, the alias witness
and the timing of the moved one-array fill (seq 44548); Gemini
held it for the impossible shared-storage case, the live
threshold and store binding (seq 44557). Both accepted the
revision (seq 44569, 44571). Gemini held the candidate for the
stale native pass count (seq 44592); Codex measured the real
count (seq 44601), the final was shown not to read it, and
Gemini accepted (seq 44608).
