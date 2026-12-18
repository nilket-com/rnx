# Implementation plan 0465: Borrowed Arrow morsels run on a prepared column without a copy

Plan: plans/adr/0465_borrowed_arrow_morsels_run_on_a_prepared_column_without_a_copy.md.

## Steps

1. Map on the published base 8920e1ad, read-only, handed over for
   review before any edit. It lists everything Control 1 asks for:
   - each measured shape's admission and driver;
   - whether `PreparedColumn` is `Send` and `Sync`;
   - the layout and answer matrix, frozen from the existing whole
     call;
   - the failure matrix;
   - the no-copy witnesses, the planted copies and any hook they
     need;
   - the timing matrix and its A/A protocol;
   - the predicted identity changes, the naming delta, the Miri pins
     and the test counts.

   The reviewed map and its hash stay in scratch.
2. The change, one unsigned commit on the plan: the map applied. On
   nano, these pass:
   - formatting, Clippy, the guard's and the tools' tests, the
     preflight and `ci/commit_subjects.py --development`;
   - the Rune library's tests in every configuration the final runs
     for it, the root suites, the Polars adapter's tests, the
     final's controls, `cross` and the measurement cases.

   A compile-only sweep of every configuration the final builds for
   a touched package, with dependency info, covers every touched
   Rust file.
3. On the exact unsigned candidate: Controls 1 to 4, 6 and 7 on
   nano, then the identities, the gate and the corpus; Control 5 on
   optiplex. Commands and output hashes are kept for the Results.
4. Hand-off: the complete unsigned candidate with the command and
   result of every check, the timing report and the attribution of
   each per-record gate difference.
5. Review and signing. The signed commit is checked to have the
   reviewed tree and parent.
6. One complete final on nano, then Results.

## Results

Outcome: accepted. Borrowed Arrow morsels run on a prepared column
without a copy, through the existing API and with no product change.
A caller clips each input's Arrow chunks and bitmaps to the range,
builds borrowed `Column`s and calls `PreparedColumn::execute` once per
range. Over the map's 1,908 layouts the ranges give the whole call's
answers row for row and debit its work. Four tests in the Polars
adapter's column integration target check answers, work, concurrency,
refusals, byte limits and the tools' offline controls. Separate
observer and counting builds show that the core reads every input
span at its owner's address and that a range's peak live bytes stay
constant as the parent column grows. The timing on optiplex is M1's
baseline. No identity changed, and every gate figure equals its base.

The map (Step 1) has the ID 141324d2, the SHA-256 of its
`SHA256SUMS`; `MAP.md` is 201cb6f6. Review changed only its observer
section from the first version (457d7957), and Claude and Gemini
accepted the second before any edit. The candidate changes exactly its
six paths, all test or measurement code, with 2,264 lines added:
- `adapters/polars/tests/column.rs` compiles the other five into the
  column integration target by `#[path]`;
- `adapters/polars/tests/column/morsels.rs` holds the per-range
  caller, a test helper, and the four tests;
- under `tools/column`, `morsels.rs` is the standalone measurement
  tool, `morsel_probe.rs` its probes, `morsel_checks.rs` the observer
  checks and planted copies, and `observe_morsels.rs` the observer
  patch with its pins and anchors.

Claude accepted the map on the condition that the candidate's tools,
which have no target of their own, compile in a target the final runs
and that their offline controls run in every final;
`prepared_memory_boundaries` runs them. The first scratch commit
failed the naming guard on five identifiers. The candidate c220b735
renames only those, and nothing was scored on the first.

Controls on the candidate, unsigned c220b735:
- Control 1. The map, above. It froze 26,478,516 rows from the base's
  whole calls in 1,908 layouts, cut into 3,984 ranges (60 empty), with
  45 failure cases and 96 byte limits. It predicted no identity,
  naming, Miri pin or `native.json` change, 13 tests in the column
  integration target and 326 in the Polars suite.
- Control 2. Answers. Tiling each layout at its assigned width of
  1,024, 16,384 or 65,536 rows wrote 26,478,516 rows equal to the
  map's frozen rows byte for byte (`rows.bin` 9de797de), and every
  range's SHA-256 and valid count matches `ranges.tsv`; Claude
  recomputed both. Each tiling ends with the whole call's remaining
  work. Two threads that share one plan, each with a disjoint span and
  work share, give the whole call's rows and together debit its valid
  rows. The committed tests compare ranges with a live whole call on
  the same plan. The comparison with the frozen rows, which the map
  specifies, is the standalone validation on the candidate in Step 3
  (`controls.json` ae18198f).
- Control 3. No copy.
  - Owner identity. A separate observer build records the address
    and offset of every consumed span before its first read and,
    after the call, checks them against the owners: values and
    validity separately, Bool included, bitmaps by absolute bit. A
    skipped span is checked through its descriptor. Nonempty result
    buffers keep their addresses after the move into Arrow
    (`observe.jsonl` 32be6e83). The tool applies the
    observer to a private copy of the candidate after checking each
    file's hash and anchors, behind a feature that defaults off. It
    touches the copy's Rune manifest and nine files under
    `execution/column` (`observer.diff` 32632717) and is never linked
    into a product, the gate or the timed binary.
  - Scaling. A counting build ran one [0, 65,536) call for each of
    24 groups of shape, layout and mask. Peak live bytes, requested
    bytes, allocations and descriptors stayed the same across parents
    of 65,536, 262,144 and 1,048,576 rows, with the peak at most the
    requested bytes and those at most the frozen ceiling
    (`count.jsonl` 5d4168c0).
  - Planted copies. A numeric clone, separate repacks of Bool values
    and of validity, and a joined result each fail an identity check.
    A planted 8,192-byte packed payload exceeds every ceiling, by at
    least 7,168 bytes.
- Control 4. Failure. All 45 cases give the map's outcome. In checked
  I64, faults on either side of a range boundary stop at the whole
  call's absolute row and PC; with work for the first range only, the
  ranges fault while the whole call refuses for work. Too little work
  refuses in the range the map names. Cancellation during mask
  building and during execution gives `Canceled` with no output. An
  overrun refuses even inside a bitmap's padding. A failed range
  publishes and debits nothing, and earlier ranges stay committed.
  Byte limits at and one byte below the preparation and execution
  minimums of all six shapes, each with its own plan, give the map's
  results. The execution minimum at no rows is 17,432 bytes for
  pricing, 568 for product and F64 add, 25,512 for the predicate,
  8,888 for checked I64 and 504 for Bool NOT.
- Control 5. Measurement, below.
- Control 6. No product line changed (`scope.json` bf111f69). All 51
  core examples kept their engine, stdout and exit in both native
  requests (`core.json` e5767f7f). The corpus passed all 118 programs
  in each mode (CORPUS 438a68c7). The engine's seven and the installed
  client's zero defined dynamic symbols equal 8920e1ad's
  (`exports.json` 7c2dcf0c).
- Control 7. No file under `plans/` changed. `ci/hygiene.py` passed
  on the candidate and with `--revision 8920e1ad`.

Measurement (Control 5), on optiplex: one session on CPU 4 with the
load average at 0.00 at entry and zero core and package throttle
counters before and after timing (`points.tsv` 13fd6526,
`samples.tsv` 351f10e5). Each scan covers 1,048,593 rows
and includes clipping, execution, the transfer to Arrow and the drop
of each result. All 56 A/A blocks ran before any contrast. Of 42
contrasts with the whole call, 25 fall below the A/A band, 10 inside
and 7 above, with no repeats or exclusions; Claude and Gemini each
recomputed every ratio and band from the raw samples. Whole is the
median ns per row of the 36 whole arms. Each width gives the median
of its 12 paired tiled-to-whole ratios and its place against the
band:

| Expression | Chunks | Whole ns/row | 1,024 | 16,384 | 65,536 |
|---|---|---:|---:|---:|---:|
| Q1 pricing | single | 1.628 | 1.029 above | 0.872 below | 0.891 below |
| Q1 pricing | split | 1.743 | 1.035 inside | 0.868 below | 0.885 below |
| Q6 product | single | 0.358 | 0.858 below | 0.672 below | 0.883 below |
| Q6 product | split | 0.584 | 0.576 below | 0.597 below | 0.630 below |
| Q6 predicate | single | 0.526 | 1.514 above | 1.033 above | 1.013 inside |
| Q6 predicate | split | 0.605 | 1.523 inside | 1.049 inside | 1.017 inside |
| Checked I64 | single | 0.552 | 0.939 inside | 0.702 below | 0.795 below |
| Checked I64 | split | 0.768 | 0.629 below | 0.571 below | 0.618 below |
| F64 add | single | 0.503 | 1.102 above | 0.800 below | 0.900 below |
| F64 add | split | 0.759 | 0.694 below | 0.651 below | 0.662 below |
| Masked add | single | 0.489 | 1.055 inside | 0.792 below | 0.875 below |
| Masked add | split | 0.624 | 0.942 below | 0.706 below | 0.805 below |
| Bool NOT | single | 0.005 | 18.923 above | 1.686 above | 0.884 inside |
| Bool NOT | split | 1.228 | 1.057 above | 0.991 inside | 0.995 inside |

The split predicate at 1,024 rows has an A/A band of 0.318 to 3.140,
so its ratio is inconclusive. Single-chunk Bool NOT runs packed, at
0.005 ns per row whole; 1,024-row ranges made 4,100 allocations to
its four. A single-chunk pricing scan at 16,384 rows peaked at
147,672 live bytes above the resident owners and plan, against
8,405,344 for the whole call.

Checks before hand-off, on nano (`binding.json` 4d79ada1):
development subjects, formatting, Clippy, the preflight, the guard's
15, the final's 449 tests and controls (4 ignored), `cross` and all
155 measurement cases passed. The root suites passed 784, 724 and 713
tests (11, 8 and 8 ignored). The Rune library passed 650 tests in its
legacy configuration, 2,074 with execution and serde, 2,432 native and
2,402 optimized, as on 8920e1ad. The Polars suite passed 326 (2
ignored), four more, and the column integration target 13. The naming
recount equals the committed 4,123 keys, and the Miri manifest is
unchanged at 98 helpers and 78 witnesses. The compiler's dependency
files from both recipes that build the column target list all six
paths (`coverage/RESULT.json` 4a983909). Codex's scope script first
counted nested Rune worker summaries twice; corrected, it passed on
the saved receipts, and no suite ran again.

Identities (`identity/manifest.json` 1b3afa26). All four reproduce
independently (`projected.json` f7ba9f09) and equal 8920e1ad's: the
engine 5c9d3a86, the helper a2f0d54a, the runner 5fcd3e88 and the
worker ec870fb4.

The gate, on nano, passed all 32 per-record rows against 8920e1ad and
all 32 cumulative rows against the anchor 48fe3b15 with the ordinary
bands, with the anchor's capture 3871a447 from cache (RESULT
fb703e35, `gate-review.json` e45955ca). Every W and T count, phase,
function and dispatch figure equals its base, and the engine, helper
and runner the gate measured are byte-identical to the base's.

Claude and Gemini accepted the candidate. The signed 7c3062e3 has the
tree of c220b735 (82ffb4da) and the plan fd335f3c as its parent;
Claude checked both before the final.

The complete final on nano, FINAL-v1 on the signed 7c3062e3,
passed all 115 checks in 3,861.8 s (RESULT d3f8142d). Its export
coverage (e7b2c5e4) is byte-identical to the coverage of Codex's
export of the candidate and of 8920e1ad's. Its `candidate-EXPORT.json`
(8b9239f9) differs from Codex's only in provenance; the engine, helper
and installed `rnx` bytes are the same. Its fixed-route gate (RESULT
ee381ecd) passed all 32 per-record rows against 8920e1ad and all 32
cumulative rows against the anchor 48fe3b15, with its capture
3871a447 from cache. Every W and T count, phase, function and
dispatch figure equals its base, and the relocation phase reports no
added relocations. Both recipes that build the column integration
target ran the four tests, the offline controls included: 13 passed
in the target and 326 in the Polars suite (2 ignored).

The morsel recipe the database side can rely on:
- Prepare once with a byte limit for the largest call; the limit
  applies to each call separately. Budget resident owners, descriptor
  storage, concurrent calls and kept results outside it.
- Keep the Arrow owners alive through the call. Check lengths, types,
  range arithmetic and bounds, then clip each input's positive
  overlaps. Use each bitmap's own bytes, bit offset and displacement,
  validity included, and never count bitmap padding as rows. An empty
  range uses typed empty columns.
- Execute once per range, carry the returned remaining work into the
  next and move the result into Arrow; each result can be drained
  before the next range runs.
- On a replay, stop with the prior ledger; earlier ranges stay
  committed. Only an arithmetic fault carries a row; add the range's
  origin with checked arithmetic, and keep the PC. A whole call can
  refuse for work where the same ranges fault.
- Share one prepared plan across workers, each with a disjoint span
  and its own work share.
- At 65,536 rows no measured shape ran above its A/A band. At 16,384
  rows the single-chunk predicate (1.033) and packed Bool NOT (1.686)
  did.

Follow-ups, unnumbered:
- Next record: M1, narrow columns, with this timing as its baseline.
  Its plan decides whether narrow types are refused at compile time on
  the scalar fallback that still runs on the legacy engine, or cross
  an explicit, tested conversion. The retirement series resumes with
  HTTP function validation after M1.
- A checked range entry in the core is placed only if the database
  side needs one.
- Earlier follow-ups not placed here, from 0453, 0454 and 0459 to
  0463, stay open.
