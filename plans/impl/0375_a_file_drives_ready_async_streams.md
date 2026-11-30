# Implementation plan 0375: A file drives ready async streams

Status: Proposed

Paired ADR: ../adr/0375_a_file_drives_ready_async_streams.md.

1. The ready stream, its `next()` and `resume()` operations and
   the select over fresh `next()` operations of Decisions 1 to
   6, and the controls. Run rune-suite, rune-clippy,
   project-suite, root-tests and cross by their stage commands,
   plus fmt, Clippy and preflight, and the fixed-route gate.
   Commit unsigned.
2. Review, signing, one complete final, Results.

## Results

Scope: a named script async function containing `yield`, bound by `let`
to a local and driven from a file, runs on the new engine as a stream.
It reuses the interpreted generator step and its private packet from
ADRs 0368 to 0370, and its producer has the synchronous file await
policy, so a step that would wait on a host operation refuses before any
effect. The receiver stays confined to its local. `next().await` and
`resume(input).await` each advance the stream once. A select over fresh
`next()` operations tries its operands in order, advancing each tried
stream once and moving to the next operand when that operand's pattern
misses; a stream that is not tried is not advanced and is available at
the next select. Stock keeps each operation's receiver exclusively
borrowed until the select exits, unless that operation was tried and its
pattern missed: an arm may advance its own winning stream, but an arm
that uses a stream whose operation still holds it fails in stock with
"Cannot write the receiver: it is being written", while a stream whose
operation missed can be used. The compiler conservatively refuses every
use of another operand's stream in an arm. Such an arm, the same stream
in two operands, an escaping stream or operation, and a pending host
wait each refuse at compile time and fall back before effects. In a
synchronous `main`, a stream that is bound but never driven still
refuses as Yield, now located at its initializer; in an async `main` it
runs on the new engine. The held-call select of ADR 0373 keeps its
refusal location. No stream value, opcode, driver or protected selector
was added.

Controls:
- Control 1. Focused tests cover draining to repeated `None`; `resume`
  with feedback, each state pattern with its payload, an exhausted
  resume, a miss and an `else`; a select over two streams in which the
  losing stream keeps its place and both keep their order; a pattern
  miss on `None`; a stream calling a capturing local closure across
  yields; side effects that run exactly once; and release on completion,
  error, hard fuel exhaustion, cancellation and a dropped slice at every
  one-instruction cut point, in both native modes, with the store empty
  afterwards.
- Control 2. A stream awaiting a host operation, an escaping stream, an
  escaping operation, a duplicate operand and an arm that uses a losing
  stream still borrowed by its operation each refuse at compile time,
  and an earlier effect prints once on the automatic route with stock's
  exit and output. For the first four the fallback's diagnostic equals
  stock's. For the losing-stream arm either arm may win, so the test
  requires both stock and the fallback to report "Cannot write the
  receiver: it is being written" without comparing the location.
- Control 3. l1-00414 to l1-00416 run on the new engine through the
  public CLI in both native modes with stock's empty output and exit 0.
  The debug and release replays matched all 118 public entries with
  stock's output and exits in both native modes, and no other entry
  changed route. Eleven entries remain legacy-only, all in closures.rn.
  Cross passed.
- Control 4. Native-on T setup rose 24 instructions on shared_rows and
  28 on the other seven kinds, at both sizes. On all eight kinds two
  added relative relocations account for 24 of them. The recorded
  residual is 0 on shared_rows and +4 on each of the other seven; that
  +4 appears inside libc's `__memcmp_avx2_movbe`, and its caller and
  cause are not established. Every named rnx function keeps the base's
  count. Execution and growth did not change, and no scored fixture
  drives a stream.
- Control 5. The pre-sign screen also passed every row. Its per-record
  rows, and the candidate values of its cumulative rows, equal the
  final's. Seven cumulative anchor values differ because the screen
  rebuilt the anchor instead of reusing the published capture.

Final: one complete final, FINAL-v1, ran on
693f7782789aa3c5399f7bc336685a8dc797c29a and passed all 107 stages in
3,692.3 s. Notable stages: rune-suite took 2,017.3 s, cross 614.0 s,
fixed-route 238.3 s, root-tests 182.2 s, rune-clippy 156.7 s,
project-suite 148.7 s and final-controls 111.7 s. Gate rows passed 32 of
32 per-record and 32 of 32 cumulative on the ordinary bands, with no
exemption. fixed-route/RESULT.json sha256
3863a4ff7e327d455446da56dd562b78da03bf10ed73e3acf30dabc560ccc161.
RESULT.json sha256:
14d7b62bdb2d976de2f52ba2c063ce56331f5d75771cb134d326362755641bae
