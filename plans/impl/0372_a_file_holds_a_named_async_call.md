# Implementation plan 0372: A file holds a named async call

Status: Proposed

Paired ADR: ../adr/0372_a_file_holds_a_named_async_call.md.

1. The held future, its single await and its release of
   Decisions 1 to 5, and the controls. Run rune-suite,
   rune-clippy, project-suite, root-tests and cross by their
   stage commands, plus fmt, Clippy and preflight, and the
   fixed-route gate. Commit unsigned.
2. Review, signing, one complete final, Results.

## Results

Scope: in a file, a `let` binding of a call to a statically resolved
named script async function evaluates the call's arguments at binding,
in source order, into private frame slots and does not run the body. A
walk of the enclosing block finds the binding's uses. If its only use is
one `await` outside any repeated context, that await site calls the
function through the certified script call that ADR 0371 uses, reads the
saved arguments and then releases them. A binding that is never used
keeps only its evaluated arguments, which ordinary scope and frame
cleanup release without running the body. Any other use falls back to
ordinary lowering and its located refusal: a second await, an await that
a loop could repeat, a capture by a closure or async block, a call
through the variable, and every escape. A fresh binding inside a loop
body can be driven once in each iteration. An `await` in a synchronous
file function refuses. No production driver, protected selector or
policy entry changes.

Controls:
- Control 1. Six in-process tests and thirty-seven async CLI tests cover
  argument ownership across intervening work, argument and body
  ordering, a body that has not started before its await, an inner
  failure keeping its location, a host wait inside the callee,
  abandonment without running the body, and dropping or cancelling a
  slice and an interrupt during the pending host wait. They run on
  complete and sliced execution in both native modes, with no live
  entries or payload bytes afterwards.
- Control 2. A second await, an await in a repeated context, a capture,
  an escape and an indirect producer refuse at compile time with a
  located message, and an effect before the refusal prints once on
  forced and automatic routes.
- Control 3. The release and debug public CLI replays each matched all
  118 entries with stock's streams and exits in both native modes, with
  no route or refusal change: sixteen entries still run only on the old
  engine, as Decision 5 expected. The standalone CLI witnesses of
  Control 1 run on the new engine.
- Control 4. Native-on T setup rose 60 instructions at both sizes on all
  eight kinds, all of it five added relative relocations, residual 0.
  Execution and growth did not change, every named function count in the
  thirty-two execution profiles matched the base, and no scored fixture
  holds a call.
- Control 5. The pre-sign screen also passed every row, and its
  per-record rows match the final's.

Final: one complete final, FINAL-v1, ran on
dca057063ef1a8d9faafa4df4104824c2f88a1e7 and passed all 107 stages in
3,661.4 s. Notable stages: rune-suite took 1,969.0 s, cross 678.4 s,
fixed-route 239.9 s, root-tests 186.7 s, final-controls 166.9 s and
project-suite 112.5 s. Gate rows passed 32 of 32 per-record and 32 of 32
cumulative on the ordinary bands, with no exemption.
fixed-route/RESULT.json sha256
79a26d13c9e15252bb1dd91bcfc84e7e1a664e5905f38edb86baeaa21c62bbfb.
RESULT.json sha256:
3cc5a5305ddddac63a6767e853e9cff441dce9635bca178b20c9ddcee7190791
