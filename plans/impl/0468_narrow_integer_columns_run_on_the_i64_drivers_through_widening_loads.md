# Implementation plan 0468: Narrow integer columns run on the I64 drivers through widening loads

Plan: plans/adr/0468_narrow_integer_columns_run_on_the_i64_drivers_through_widening_loads.md.

## Steps

1. Map on the published base 92afb7f7, read-only, handed over for
   review before any edit. It lists everything Control 1 asks for:
   - the change surface, file by file;
   - each driver and path, how it widens each narrow width, its
     scratch and its fault rescan, and the driver witness;
   - 0466's answer and failure matrices, with any added cases and
     their I64 twins' answers on 92afb7f7, and the byte thresholds
     pinned again;
   - the widening scratch: its bound, and where the fresh and reuse
     paths charge it to the byte limit;
   - the 0465 and 0466 tools affected;
   - the timing matrix with each point's predicted driver;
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

Outcome: accepted. A plan with narrow integer inputs now takes the
drivers of its I64 twin. Each driver reads a narrow input through a
1,024-row block widened onto the stack, so a narrow call runs
`run_flat`, the fast zipper or the predicate driver exactly where its
twin does. Every answer 0466 froze is unchanged. On optiplex, every
timed narrow point ran at 0.777 to 1.369 times its I64 twin's time,
against 6.5 to 27 times in 0466; whole-column checked scans run faster
than their twins. The gate shows no difference on any scored route.

The map (Step 1) has the ID d7216490, the SHA-256 of its `SHA256SUMS`;
`MAP.md` is 9ead2506. Claude and Gemini accepted it (seq 54025,
54029). It kept 0466's 67 plans and 8,208 cases as exact prefixes and
added cases for each driver that now admits a narrow width, each
answered by its I64 twin on 92afb7f7: 133 plans, 8,976 cases and
23,156 calls, with 416 arithmetic faults and 292 work refusals. It
found that no driver needs a width exception, chose widening per block
into fixed stack arrays with no heap scratch, and predicted the driver
for each of the 1,328 untimed witness calls covering the timing grid.

The candidate changes exactly the map's 11 paths, with 286 lines
added and 85 removed:
- `rune/crates/rune/src/execution/column/plan.rs` drops the narrow
  veto on the fast shape, the boolean plan and the special drivers;
- `run.rs` adds the block widening: one non-inlined frame per arity
  holds 1,024 `i64` per input, filled per block through `Into<i64>`,
  sign extending signed widths and zero extending unsigned ones;
- `flat.rs`, `masked.rs` and `predicate.rs` read the widened block,
  and every fault rescan rereads the original physical slice at its
  original offset; `operands.rs` debug-asserts that the generic path
  only sees widened inputs;
- the tests and tools: `adapters/polars/tests/column/narrow.rs` and
  the column observer, probe and morsel checks under `tools/column`.

Memory. The widening storage is on the stack and never on the heap,
so neither the fresh nor the reuse path charges anything new. Its
payload is 8,192, 16,384 or 24,576 bytes at arity 1, 2 or 3; the
candidate's machine code subtracts at most 24,776 bytes from the
stack pointer and saves 32 bytes of registers, 24,808 bytes in all
(`stack.txt` 8a4a4fb8). Wide calls take no block. Polars runs
prepared kernels on its `rnx-polars-engine` thread with the default
stack. Of 0466's 536 byte caps, 144 fall by exactly the predicate row
buffer that the predicate driver no longer needs; no cap rises.

### Controls

Controls on the candidate, unsigned 9eba10d5 (hand-off `SHA256SUMS`
99dc1d28, `HANDOFF.md` 6a86c435, `controls.json` 304923f4):
- Control 1. The map, above.
- Control 2. Answers. The narrow and wide runs each wrote 23,156
  call records (a3a13ecf), the row bytes (e72daada) and 133 bounded
  replays (d24ce9e5), each byte-identical to the map's oracle. Claude
  decompressed 0466's oracle and found its 20,228 calls and
  42,279,876 row bytes to be exact prefixes of the candidate's.
- Control 3. Drivers. All 1,328 untimed witness calls matched the
  map's predicted drivers across the 24 points (664 calls per arm).
  Each newly admitted narrow case that faults does so at its twin's
  row and PC.
- Control 4. No copy. The observer found every narrow read at its
  owner's address and stride, and every widened read within its
  block (`observe.jsonl` 3f6c4286). Over 72 scaling cases a
  65,536-row range's peak live bytes stayed equal across parent
  sizes, and a planted widened copy exceeded its ceiling by at least
  523,264 bytes (`count.jsonl` 2d2692a5). Each narrow plan's byte
  limit was tested at its cap and one below.
- Control 5. Measurement, below.
- Control 6. Scope. Product changes stay within the map's paths
  (`scope.json` 25ac43c9). The worker build counted zero legacy
  constructions and calls across every narrow test; only the four
  wide fallback controls reached the legacy VM, and the 30 injected
  plants each fired as in 0466. All 51 core examples kept their
  engine, stdout and exit in both native requests (`core.json`
  e5767f7f). The corpus passed all 118 programs in each mode (CORPUS
  c7fe0265). The engine's seven, the helper's one and the installed
  client's zero defined dynamic symbols equal 92afb7f7's
  (`exports.json` 824557d6).
- Control 7. Exclusions. No file under `plans/` changed.
  `ci/hygiene.py` passed on the candidate and with
  `--revision 92afb7f7`.

### Measurement

Control 5, on optiplex: one session on CPU 4 with one worker, with the
load average at 0.14 at entry and 0.21 after, and neither throttle
counter advancing; the package counter read 402 before and after, from
before the session (`points.tsv` 916ce49f, `samples.tsv` f20e93d5,
`analysis.json` 56fc7a2b). The login started the user's services,
which were left alone. Snapshots at the boundaries show `nilket`
threads and the `glances` monitor last on CPU 4; between entry and the
end of timing, `nilket` used three scheduler ticks and `glances` none.
Each scan covers 1,048,593 rows, four scans per interval, including
clipping, execution, the transfer to Arrow and the drop. The shapes,
data and protocol are 0466's. All 48 self-comparison blocks ran before
any contrast, 12 pairs each, with no repeats or exclusions; Claude and
Gemini each recomputed every ratio and band from the raw samples.
Times are median ns per row. The ratio is the median of 12 paired
narrow-to-I64 times, placed against the wider self-comparison band;
0466 is that record's ratio:

| Narrow | Chunks | Rows per call | I64 | Narrow | Ratio | 0466 |
|---|---|---|---:|---:|---|---:|
| i16,i16 | single | whole | 0.558 | 0.523 | 0.877 below | 9.21 |
| i16,i16 | single | 16,384 | 0.377 | 0.516 | 1.369 above | 13.50 |
| i16,i16 | single | 65,536 | 0.413 | 0.495 | 1.197 above | 12.50 |
| i16,i16 | split | whole | 0.763 | 0.695 | 0.894 below | 6.72 |
| i16,i16 | split | 16,384 | 0.492 | 0.627 | 1.254 above | 10.47 |
| i16,i16 | split | 65,536 | 0.500 | 0.601 | 1.214 above | 10.34 |
| i32,i32 | single | whole | 0.610 | 0.553 | 0.900 below | 8.51 |
| i32,i32 | single | 16,384 | 0.386 | 0.493 | 1.271 above | 13.40 |
| i32,i32 | single | 65,536 | 0.425 | 0.502 | 1.194 above | 11.92 |
| i32,i32 | split | whole | 0.808 | 0.688 | 0.841 below | 6.54 |
| i32,i32 | split | 16,384 | 0.520 | 0.573 | 1.097 above | 10.07 |
| i32,i32 | split | 65,536 | 0.543 | 0.566 | 1.044 above | 9.90 |
| f64,i32 | single | whole | 0.527 | 0.553 | 1.048 above | 25.99 |
| f64,i32 | single | 16,384 | 0.502 | 0.583 | 1.176 above | 26.96 |
| f64,i32 | single | 65,536 | 0.488 | 0.569 | 1.156 above | 27.34 |
| f64,i32 | split | whole | 0.622 | 0.629 | 0.999 inside | 22.42 |
| f64,i32 | split | 16,384 | 0.624 | 0.667 | 1.068 above | 23.14 |
| f64,i32 | split | 65,536 | 0.591 | 0.638 | 1.089 above | 23.97 |
| u8,u8 | single | whole | 0.562 | 0.445 | 0.777 below | 9.20 |
| u8,u8 | single | 16,384 | 0.363 | 0.422 | 1.155 above | 14.49 |
| u8,u8 | single | 65,536 | 0.416 | 0.420 | 1.012 inside | 11.87 |
| u8,u8 | split | whole | 0.750 | 0.615 | 0.812 below | 6.92 |
| u8,u8 | split | 16,384 | 0.472 | 0.551 | 1.162 above | 10.92 |
| u8,u8 | split | 65,536 | 0.504 | 0.532 | 1.053 inside | 10.39 |

Every point meets Decision 5's goal of 1.5; the highest is 1.369, the
single i16 pair at 16,384 rows. Fifteen points lie above their
descriptive band, six below and three inside. In the witness pass, the
checked arms ran `run_flat` on single chunks and the fast zipper on
split ones, except that each ranged split scan's final 17-row range
lies in one chunk and runs `run_flat`; Q6 ran the predicate driver on
both arms. Whole-column checked scans ran faster than their twins,
reading half or less of the input bytes. Ranged scans ran 1.01 to 1.37
times their twins; Decision 5 asks for attribution only above 1.5, so
the Results do not attribute this further. Every checked witness call
took the AVX2 kernel path on both arms, while the block conversion,
compiled for the x86-64 baseline, uses SSE unpacking (`conversion.asm`
3975eceb). Peak live bytes and allocations are equal on both arms at
every point; `points.tsv` gives each point's peaks and numeric band.

### Checks, identities and gate

Checks before hand-off, on nano: development subjects, formatting,
Clippy, the preflight, the guard's 15, the final's 449 tests and
controls (4 ignored), `cross` and all 155 measurement cases passed.
The root suites passed 785, 724 and 713 tests (11, 8 and 8 ignored).
The Rune library passed 650 tests in its legacy configuration, 2,074
with execution and serde, 2,432 native and 2,402 optimized. The
Polars suite passed 330 (2 ignored) and the column integration target
17. Every count equals 0467's. The naming recount equals the
committed 4,123 keys, and the Miri manifest is unchanged. The
compiler's dependency files list all 11 touched Rust files across 37
recipes (`coverage/RESULT.json` e629d845).

Identities (`identity/manifest.json` 9db2abb1). All four change, as
the map predicted, and reproduce independently: the engine 882c32a1
to 3bc9400d, the helper 31bd9716 to 2c535bb2, the runner d48a9d8e
to c7b47921 and the worker e6f95e1a to 9ee39b59.

The gate, on nano, passed all 32 per-record rows against 92afb7f7 and
all 32 cumulative rows against the anchor 48fe3b15 (RESULT c0a9bccb,
`D7.json` e6944ba5), with the anchor's capture 3871a447 from cache. No
per-record row has `ordinary_pass_all=false`. Every W and T delta is
zero, per record, in both modes and at both sizes: execution, setup,
growth and dispatch.

### Signing and final

Claude (seq 54053) and Gemini (seq 54061) accepted the candidate.
The signed 418e74dc has the tree of 9eba10d5 (3be9f2f6) and the plan
d8ed5760 as its parent, with the same message bytes; Claude checked
all three before the final.

The complete final on nano, FINAL-v1 on the signed 418e74dc, passed
all 115 checks in 3,810.1 s (RESULT 832469c9). Its export coverage
(dfea574a) is byte-identical to the coverage of Codex's export of the
candidate. Its `candidate-EXPORT.json` (d06a327e) differs from Codex's
(d79280dd) only in provenance; the engine, helper and installed `rnx`
bytes are the same, with the engine 3bc9400d, the helper 2c535bb2 and
the runner c7b47921. Its fixed-route gate (RESULT d6d6861b) passed all
32 per-record rows against 92afb7f7 and all 32 cumulative rows against
the anchor 48fe3b15, with its capture 3871a447 from cache. Every W and
T total, per record and cumulative, equals the candidate's gate, and
all 16 native-on per-record rows have `ordinary_pass_all=true`.

### Follow-ups, unnumbered

- Next, by the user's order of 2026-12-18: a Python interface is
  scoped, in a repository of its own, before the retirement series
  resumes. Six VM constructor sites remain.
- The Polars compatibility demo in the benchmark repository is
  rerun on this record and published with a graphic.
- Ranged narrow scans still pay a block conversion; widening inside
  the vector kernels themselves could remove it. No record is placed
  for it.
- 0466's open decisions stay open: narrow outputs, Float32, UInt64,
  per-operation narrow arithmetic, Kleene logic for nullable Bool, a
  filter feeding a reduction and native code generation for column
  plans.
- Compensated summation and the 16-CPU kernel gaps stay parked.
  Earlier follow-ups not placed here, from 0453, 0454 and 0459 to
  0467, stay open.
