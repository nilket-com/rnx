# Implementation plan 0371: A file awaits a named async function

Status: Proposed

Paired ADR: ../adr/0371_a_file_awaits_a_named_async_function.md.

1. File admission and the awaited call of Decisions 1 to 6, and
   the controls. Run rune-suite, rune-clippy, project-suite,
   root-tests and cross by their stage commands, plus fmt,
   Clippy and preflight, and the fixed-route gate. Commit
   unsigned.
2. Review, signing, one complete final, Results.

## Results

Scope: in a file module, a named async free function is admitted when
the module is compiled for the file runner, and a direct `await` on a
call that resolves statically to one lowers through `await_script`, the
certified script call that sessions already use under ADR 0273. Awaited
helpers may await one another and enrolled host waits, and the callee's
frames keep its continuation while ADR 0299's runtime loan lets the host
drive a pending host future. Only a public root `main` that is itself
async selects the sliced waiting driver; a synchronous root beside async
helpers keeps its synchronous entry, including when another module
defines a function named `main`, and a private root `main` stays
refused. Every body is still validated in full. No production driver,
protected selector or policy entry changes.

Correction to Problem 2 and Problem 3: two shared modules, diverging.rn
and general.rn, use only directly awaited named helpers, and three,
closures.rn, select.rn and streams.rn, hold futures; census-0212 is a
separate generated wrapper.

Controls:
- Control 1. CLI tests compare inner errors, early returns, argument
  side effects and budgets with stock. A readiness-signalled interrupt
  lands during a nested pending host wait and during a CPU-only loop.
  In-process tests cover located refusals, a settled result or failure
  ahead of a late interrupt, and every suspension cut of a successful, a
  failing and a depth-limited nested invocation under both native
  settings. Explicit cancellation and a dropped slice leave no live
  entries or payload bytes.
- Control 2. Bare and unawaited calls, returned, stored and indirectly
  called futures, wrong targets, async blocks and closures, streams and
  `select` refuse at compile time with a located message, and an effect
  before the refusal prints once on forced and automatic routes. A
  synchronous `main` beside unused async functions keeps its synchronous
  route and output.
- Control 3. All 118 public file entries matched stock's stdout, stderr
  and exit in both native modes, in debug and release builds. Exactly
  census-0212, l1-00296 to l1-00305 and l1-00319 to l1-00334 moved to
  the new engine, and legacy-only cases fall from 43 to 16. The sixteen
  that remain now refuse first with more specific classes: CallClosure
  for l1-00280 to l1-00290, AwaitRequired for l1-00412 and l1-00413, and
  Select for l1-00414 to l1-00416. Cross passed.
- Control 4. Every scored profile, at both sizes and in both native
  modes, has the same total and per-symbol instruction counts as the
  base: all per-record setup and execution deltas are zero, and
  `region::cache::build` stays at 28,998 instructions across the sixteen
  native-on profiles. No scored fixture awaits a script function.
- Control 5. The pre-sign screen also passed every row, and its
  per-record rows match the final's, all zero.

Final: one complete final, FINAL-v1, ran on
352e491351047547a530434927da2559026017b7 and passed all 107 stages in
3,759.8 s. Notable stages: rune-suite took 2,096.4 s, cross 639.6 s,
fixed-route 240.2 s, root-tests 181.2 s, project-suite 158.7 s and
final-controls 114.2 s. Gate rows passed 32 of 32 per-record and 32 of
32 cumulative on the ordinary bands, with no exemption.
fixed-route/RESULT.json sha256
f6adf7fd641727535891db9e73d21ff4a19f54884883209604b30b2afd62bb20.
RESULT.json sha256:
36336094bfb4ad75e3dd0747349f46d10dabb3b54c8d27094dccb6c9a0c34dda
