# Implementation plan 0466: Narrow integer columns are read in place as Rune integers

Plan: plans/adr/0466_narrow_integer_columns_are_read_in_place_as_rune_integers.md.

## Steps

1. Map on the published base a0dacecb, read-only, handed over for
   review before any edit. It lists everything Control 1 asks for:
   - the change surface, file by file;
   - the preparation barrier and every path to `Scalar::Stock`;
   - the drivers that admit each narrow width and their witness;
   - the answer matrix, frozen from the I64 run on the same values;
   - the failure matrix;
   - the 0465 tools affected;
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
3. On the exact unsigned candidate: Controls 1 to 5, 7 and 8 on
   nano, then the identities, the gate and the corpus; Control 6 on
   optiplex. Commands and output hashes are kept for the Results.
4. Hand-off: the complete unsigned candidate with the command and
   result of every check, the timing report and the attribution of
   each per-record gate difference.
5. Review and signing. The signed commit is checked to have the
   reviewed tree and parent.
6. One complete final on nano, then Results.

## Results

Outcome: accepted. Six narrow integer widths, Int8, Int16, Int32,
UInt8, UInt16 and UInt32, are column inputs read in place and widened
to checked I64. A narrow signature prepares only if the execution
engine admits its graph; any other outcome, a narrow output included,
is a preparation error that keeps its reason, and no narrow column
reaches the legacy VM. Over the map's 67 plans and 8,208 cases, each
narrow call gives the answers of its I64 twin byte for byte. All 24
timed narrow arms ran the scalar generic zipper and took longer than
their I64 twins; a kernel record follows. Against a0dacecb, native-on
execution W and T deltas and all growth deltas are zero on every
scored route. One compiler inlining change in the global allocator
adds native setup work, accepted under a disclosed exception to
Decision 8.

The map (Step 1) has the ID cee55a72, the SHA-256 of its
`SHA256SUMS`; `MAP.md` is 183e3f1f. Claude and Gemini accepted it
with three conditions that Codex agreed (seq 53780, 53786, 53790):
the two new tools compile as `#[path]` modules in the column
integration target, with their offline controls in an ordinary test;
the joined-worker hooks and the five rare-edge plants live in
`tools/column/observe_narrow.rs`; and the ordinary routing test checks
the boundary without instrumentation, the legacy event counts staying
Step 3 evidence. During Step 2 Codex found that the adapter's help
catalog and README still named only I64, F64 and Bool inputs. Claude
added those two paths to the map, text only, instead of deferring
them (seq 53798; amendment `SHA256SUMS` 046b3314).

The candidate changes exactly the map's 26 paths, with 1,490 lines
added and 161 removed:
- in `rune/crates/rune/src/execution/column`, the six storage tags
  in `mod.rs`, borrowed narrow slices and an exact integer load in
  `lease.rs`, physical admission and driver gating in `plan.rs`, the
  narrow operand in `operands.rs` and `run.rs`, and exhaustive
  matches in `flat.rs` and `predicate.rs`;
- the preparation barrier in `src/column/prepare.rs`, the widening
  cursor in `src/column/views.rs`, and the physical signature kept
  through both host calls in `src/column.rs` and
  `src/column/scalar.rs`, whose legacy conversions stay closed;
- in `adapters/polars`, the six dtypes in `src/column.rs`, their
  script spellings in `src/column/script.rs`, and the catalog and
  README text;
- the tests and tools: `tests/column/narrow.rs`,
  `tools/column/narrow_probe.rs` and
  `tools/column/observe_narrow.rs`, with the 0465 tools, the reuse
  fixtures and the xtask column probe updated for the new tags.

A plan with any narrow input takes neither the fast nor the special
drivers (`plan.rs`), so an admitted narrow plan on the primitive path
runs the generic zipper or the masked path, as the map predicted.
Reference mode and every replay run `Scalar::Core`.

### The Decision 8 stop and its exception

The first candidate, d637a33f, stopped under Decision 8 (package
33324fe0, gate RESULT d7683c55). Its gate passed, but native setup
W grew on seven of the eight kernels. In the base, the RawVec growth
path inlines the counting allocator's accounting and calls
`System::realloc` directly. In the candidate, it calls an out-of-line
`rnx::memory::Counting::realloc`, which holds the call to
`System::realloc` and the accounting. Each matched
`GlobalAlloc::realloc` costs 9 more instructions in the allocator,
and the callers save part of that. No allocator source changed. All
672 caller and operation pairs over the 16 setup profiles match,
including the libc `realloc` edges, and every function group
reconciles to the phase totals with zero residual (`callers.tsv`,
`D8.json`). Claude checked the machine code and the arithmetic in
all 16 setup rows.

Claude ruled with Codex (seq 53808) that a moved inlining boundary for
an existing source operation is the layout cost class of ADR 0355,
not new executed work. Decision 8's fixed-route recipe, gate and
bands did not change; its stop rule was bent for this class only. A
native setup difference is reported, not a stop, only when all four
hold: execution W and T deltas are zero at both sizes, with growth
deltas zero and the native-off inner counts unchanged; the gate
passes its committed rules; the function attribution reconciles with
zero residual; and the call counts of the operations involved match
by caller. Anything else still stops. Gemini concurred (seq 53831).
The revised candidate, 45f82886, adds only the catalog amendment to
d637a33f, and every Step 2 and Step 3 check ran again on it. The
realloc boundary in `src/memory.rs` is now a known layout-sensitive
site: a committed gate failure there gets a source fix.

| Native setup | Realloc calls | Allocator | Callers | Net W |
|---|---:|---:|---:|---:|
| fib | 3,265 | +29,385 | -24,788 | +4,597 |
| loops | 555 | +4,995 | -4,620 | +375 |
| numeric_calls | 779 | +7,011 | -6,373 | +638 |
| shared_rows | 0 | 0 | -3 | -3 |
| awfy_sieve | 1,803 | +16,227 | -14,492 | +1,735 |
| awfy_permute | 7,838 | +70,542 | -59,332 | +11,210 |
| vec_iter_i64 | 1,331 | +11,979 | -11,377 | +602 |
| vec_iter_bool | 1,137 | +10,233 | -9,446 | +787 |

Each count is the same at 1 and 5 repetitions. Callers sums the
RawVec, SmallVec and bitset and TryVec deltas. The last is a
separate inlining change: in `CompoundBitSet::insert` the base's call
to `TryVec::into_boxed_slice` matches an inline candidate branch, and
both match the `try_extend` counts. Net dispatch W is unchanged and
T adds 5 loader instructions in each mode.

### Controls

Controls on the candidate, unsigned 45f82886 (hand-off
`SHA256SUMS` 13f12972, `binding.json` c476b50f):
- Control 1. The map, above. It froze the answers of 20,228 core
  calls on 67 plans and 8,208 cases from each case's I64 twin on
  a0dacecb: 19,808 successes, 128 arithmetic faults and 292 work
  refusals, with 536 limit pairs and 67 bounded re-preparation
  replays. It listed 78 barrier cases and 24 timed points, and it
  predicted that all four identities change, the naming keys and
  Miri pins stay, 17 tests in the column integration target and
  330 in the Polars suite.
- Control 2. Answers. The narrow calls and their I64 twins, in the
  core and the host, whole and through ranges, wrote 20,228 call
  records (5d869621), 42,279,876 row bytes (0143d9a0) and 67 bounded
  replays (a57dee98). Each is byte-identical to the map's frozen
  oracle; Claude decompressed the oracle and compared the hashes
  (`controls.json` 649b47d9).
- Control 3. VM boundary. The map's 78 barrier cases are 48
  unplanted and 30 injected. The ordinary
  `joined_preparation_and_scalar_routing` test, which runs in every
  final, checks the 48 unplanted cases through Rust and a script:
  each fails at preparation with its reason. It also replays a
  bounded Memory refusal on an admitted narrow handle on
  `Scalar::Core`. A separate worker build (`worker.diff` f261e1d5)
  adds the 30 injected cases, five plants at each of six widths.
  Each plant fired once per interface, twice per case, with matching
  reasons and no legacy event. The worker counted zero legacy
  constructions and calls across all narrow tests, through `apply`
  and `apply_reusing`, and counted the four wide fallback controls.
  The worker counts are Step 3 evidence; the final runs the
  uninstrumented test.
- Control 4. Failure. All 420 failed core calls across 210 cases,
  whole and ranged, and all 536 limit pairs give the map's
  outcomes. Cancellation ends a call with no replay, and
  no case publishes a partial result or debits work twice
  (`checks/narrow`, `checks/wide`).
- Control 5. No copy. The width-aware observer checked 1,328 calls,
  finding every narrow read at its owner's address and stride
  (`observe.jsonl` 56561f6b). Over 72 scaling cases, 24 groups at
  three parent sizes, a 65,536-row range's peak live bytes stayed
  equal; a planted widened copy exceeded its ceiling by at least
  523,264 bytes (`count.jsonl` 2676ed9a).
- Control 6. Measurement, below.
- Control 7. Scope. Product changes stay within the map's paths
  (`scope.json` ade5d065). All 51 core examples kept their engine,
  stdout and exit in both native requests (`core.json` e5767f7f).
  The corpus passed all 118 programs in each mode (CORPUS
  553e96c1). The engine's seven, the helper's one and the installed
  client's zero defined dynamic symbols equal a0dacecb's
  (`exports.json` 26761a42).
- Control 8. Exclusions. No file under `plans/` changed.
  `ci/hygiene.py` passed on the candidate and with
  `--revision a0dacecb`.

### Measurement

Control 6, on optiplex: one session on CPU 4 with one worker, with the
load average at 0.16 at entry and zero core and package throttle
counters before and after timing (`points.tsv` bbce623e,
`samples.tsv` e65421dc, `analysis.json` b0e28ed6). Each scan covers
1,048,593 rows, four scans per interval, including clipping,
execution, the transfer to Arrow and the drop. I64 holds the same
values as the narrow arm. Checked rows compute `x * 2 + y`; Q6 is
`(d >= 0.05) & (d <= 0.07) & (q < 24)` with an F64 discount. All 48
self-comparison blocks ran before any contrast, 12 pairs each, with
no repeats or exclusions; Claude and Gemini each recomputed every
ratio and band from the raw samples. Times are median ns per row.
The ratio is the median of 12 paired narrow-to-I64 times, and the
band is the wider of the two self-comparisons:

| Narrow inputs | Chunks | Rows per call | I64 | Narrow | Ratio | Band |
|---|---|---|---:|---:|---:|---|
| i16,i16 | single | whole | 0.549 | 5.071 | 9.21 | 0.939 to 1.064 |
| i16,i16 | single | 16,384 | 0.371 | 5.009 | 13.50 | 0.891 to 1.122 |
| i16,i16 | single | 65,536 | 0.400 | 4.992 | 12.50 | 0.824 to 1.213 |
| i16,i16 | split | whole | 0.759 | 5.097 | 6.72 | 0.956 to 1.046 |
| i16,i16 | split | 16,384 | 0.480 | 5.036 | 10.47 | 0.923 to 1.084 |
| i16,i16 | split | 65,536 | 0.486 | 5.025 | 10.34 | 0.951 to 1.051 |
| i32,i32 | single | whole | 0.597 | 5.092 | 8.51 | 0.963 to 1.038 |
| i32,i32 | single | 16,384 | 0.374 | 5.010 | 13.40 | 0.937 to 1.067 |
| i32,i32 | single | 65,536 | 0.421 | 5.000 | 11.92 | 0.937 to 1.067 |
| i32,i32 | split | whole | 0.779 | 5.105 | 6.54 | 0.887 to 1.127 |
| i32,i32 | split | 16,384 | 0.500 | 5.040 | 10.07 | 0.947 to 1.056 |
| i32,i32 | split | 65,536 | 0.513 | 5.035 | 9.90 | 0.950 to 1.053 |
| f64,i32 | single | whole | 0.518 | 13.481 | 25.99 | 0.957 to 1.045 |
| f64,i32 | single | 16,384 | 0.503 | 13.488 | 26.96 | 0.962 to 1.040 |
| f64,i32 | single | 65,536 | 0.494 | 13.488 | 27.34 | 0.962 to 1.039 |
| f64,i32 | split | whole | 0.601 | 13.505 | 22.42 | 0.940 to 1.064 |
| f64,i32 | split | 16,384 | 0.585 | 13.510 | 23.14 | 0.802 to 1.247 |
| f64,i32 | split | 65,536 | 0.567 | 13.500 | 23.97 | 0.967 to 1.035 |
| u8,u8 | single | whole | 0.548 | 5.072 | 9.20 | 0.937 to 1.068 |
| u8,u8 | single | 16,384 | 0.346 | 5.001 | 14.49 | 0.929 to 1.076 |
| u8,u8 | single | 65,536 | 0.423 | 5.070 | 11.87 | 0.969 to 1.032 |
| u8,u8 | split | whole | 0.736 | 5.090 | 6.92 | 0.834 to 1.200 |
| u8,u8 | split | 16,384 | 0.461 | 5.032 | 10.92 | 0.957 to 1.045 |
| u8,u8 | split | 65,536 | 0.483 | 5.020 | 10.39 | 0.943 to 1.061 |

All 24 narrow points lie above their bands. The I64 checked arm ran
AVX2 (`run_flat` or the fast zipper) and the I64 Q6 arm the
specialized scalar predicate; every narrow arm ran the scalar
generic zipper, at about 5.0 ns per row for checked rows at any width
and 13.5 for Q6. The ratios include driver selection, so they do not
isolate the cost of widening a load. Peak live bytes were equal for
the checked arms; the narrow Q6 arm used 80 more.

### Checks, identities and gate

Checks before hand-off, on nano: development subjects, formatting,
Clippy, the preflight, the guard's 15, the final's 449 tests and
controls (4 ignored), `cross` and all 155 measurement cases passed.
The root suites passed 784, 724 and 713 tests (11, 8 and 8 ignored).
The Rune library passed 650 tests in its legacy configuration, 2,074
with execution and serde, 2,432 native and 2,402 optimized. The
Polars suite passed 330 (2 ignored), four more, and the column
integration target 17, four more. The naming recount equals the
committed 4,123 keys, and the Miri manifest and native suite counts
are unchanged. The compiler's dependency files list all 25 touched
Rust files across 37 recipes, both new tools in the ordinary
integration target included (`coverage/RESULT.json` 3449b5a4).

Identities (`identity/manifest.json` 1327a54e). All four change, as
the map predicted, and reproduce independently
(`projected.json` 1a953cbd): the engine 882c32a1, the helper
31bd9716, the runner caaebdc5 and the worker e6f95e1a. The engine
and installed bytes changed; the bare helper bytes did not.

The gate, on nano, passed all 32 per-record rows against a0dacecb and
all 32 cumulative rows against the anchor 48fe3b15, with the
anchor's capture 3871a447 from cache (RESULT 16373c0f, `D8.json`
5cba058d). Against a0dacecb, native-on execution W and T deltas at
both sizes and all growth deltas are zero, and the native-off inner
counts match. Net dispatch W is unchanged and T adds 5 loader
instructions in each mode. Seven native-on W rows exceed the frozen
setup allowance at both sizes and pass under the committed
`base_per_mille_v1` rule; fib adds 4,597 against a frozen allowance
of 1,645. All 64 row totals equal those of the stopped d637a33f.

### Signing and final

Claude (seq 53820) and Gemini (seq 53831) accepted the candidate.
The signed acc1a0d7 has the tree of 45f82886 (1629bb10) and the plan
0753bb46 as its parent; Claude checked both before the final.

The complete final on nano, FINAL-v1 on the signed acc1a0d7, passed
all 115 checks in 3,812.0 s (RESULT 1642907a). Its export coverage
(8e38ec39) is byte-identical to the coverage of Codex's export of the
candidate. Its `candidate-EXPORT.json` (445e940e) differs from
Codex's (7f2d7f38) only in provenance; the engine, helper and
installed `rnx` bytes are the same, with the engine 882c32a1, the
helper 31bd9716 and the runner caaebdc5. Its fixed-route gate
(RESULT 310b2e4f) passed all 32 per-record rows against a0dacecb and
all 32 cumulative rows against the anchor 48fe3b15, with its capture
3871a447 from cache. Every W and T total, per record and cumulative,
equals the candidate's gate; the same seven native-on W rows pass
only under `base_per_mille_v1`, every native-on execution and growth
delta against a0dacecb is zero, and net dispatch T adds 5 in both
modes. The native-on relocation phase attributes 5 T to the loader
at both sizes. The native-off attribution comes from the matching
candidate's dispatch profiles. Both recipes that build the column
integration target ran its tests and the offline controls: 17 passed
in the target and 330 in the Polars suite (2 ignored).

### Open decisions (Decision 7)

Each stays out of scope until a record takes it:
- narrow outputs: which widths, and whether an out-of-range result
  is an error or a checked conversion;
- Float32: whether arithmetic follows binary32 rounding or widens to
  F64;
- UInt64: how values above `i64::MAX` are represented;
- per-operation narrow arithmetic, at the original width;
- Kleene logic for nullable Bool: how unknown values propagate;
- a filter feeding a reduction: how it changes reduction order;
- native code generation for column plans.

None blocks HTTP function validation.

### Follow-ups, unnumbered

- Next record: the retirement series resumes with HTTP function
  validation, as the vote and Decision 10 set.
- Then a narrow column kernel record: let narrow plans keep the fast
  and special drivers, with a widening load, against this record's
  timing. Its plan decides the order relative to the next
  retirement rows.
- The Polars adapter README is reorganized later into shorter pages
  checked by tests.
- Earlier follow-ups not placed here, from 0453, 0454 and 0459 to
  0465, stay open.
