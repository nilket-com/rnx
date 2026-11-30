# Implementation plan 0373: A select drives ready held calls

Status: Proposed

Paired ADR: ../adr/0373_a_select_drives_ready_held_calls.md.

1. The ready-producer proof, the held bindings' completion state
   and the select of Decisions 1 to 6, and the controls. Run
   rune-suite, rune-clippy, project-suite, root-tests and cross
   by their stage commands, plus fmt, Clippy and preflight, and
   the fixed-route gate. Commit unsigned.
2. Review, signing, one complete final, Results.

## Results

Scope: in an async file function, a `select` whose operands are distinct
held calls under ADR 0372 runs on the new engine when every producer is
a named script async function whose whole body returns a parameter or a
literal, with or without an explicit `return`. The compile transaction
checks each producer by its resolved identity before sealing,
independent of declaration order. The use walk gives each held binding
one use class: a single `await`, one or more selects, or a forbidden
use, so duplicate operands and a binding both selected and awaited fall
back. A selected binding gets one live flag. The select tests its arms
in source order, drives the first live binding through the same saved
arguments and certified script call as an `await`, clears its flag and
binds the result to that arm; a pattern miss drops the result and
continues through the remaining live arms. When no operand is live, the
select evaluates its default arm, or gives unit without one. Source
order is a valid choice only because every admitted producer completes
on its first poll; no tie order is promised. Losing bindings keep their
arguments, and unselected bindings are released by scope and frame
cleanup without running their bodies. No opcode, production driver,
protected selector or policy entry changes.

Controls:
- Control 1. Seven in-process tests and forty async CLI tests cover
  repeated selects at different sites and arm orders, a losing binding
  surviving to win later, a selected binding that owns a vector,
  exhaustion with and without a default, early return and error, and the
  shared fuel budget. They run on complete execution and on
  one-instruction slices, with cancellation and drop at every cut, in
  both native modes, with no live entries or payload bytes afterwards.
- Control 2. A producer that awaits an enrolled host operation, as the
  first arm beside a ready second arm with and without a default,
  refuses at compile time and falls back, printing an earlier effect
  exactly once; so do duplicate and aliased operands, a binding both
  selected and awaited, and an escape.
- Control 3. The debug and release public CLI replays matched all 118
  entries with stock's streams and exits in both native modes. Exactly
  l1-00412 and l1-00413 moved to the new engine, from AwaitRequired,
  each with stock's empty output and exit 0, and the integration suite
  pins both entries' route. Legacy-only cases fall from 16 to 14. Cross
  passed.
- Control 4. Native-on T setup rose 36 instructions at both sizes on all
  eight kinds, all of it three added relative relocations, residual 0.
  Execution and growth did not change, every execution profile has the
  base's totals and named-function counts, and no scored fixture selects
  a held call.
- Control 5. The pre-sign screen also passed every row, and its
  per-record rows match the final's.

Final: one complete final, FINAL-v1, ran on
6992074a8213204b605c17cc834f10a9cecfb22e and passed all 107 stages in
3,671.2 s. Notable stages: rune-suite took 1,833.2 s, cross 538.7 s,
fixed-route 243.5 s, root-tests 186.4 s, project-suite 159.2 s and
final-controls 117.8 s. Gate rows passed 32 of 32 per-record and 32 of
32 cumulative on the ordinary bands, with no exemption.
fixed-route/RESULT.json sha256
71a034b1d6e0e6a9461798cc381485f289fa3d09156be1f1e5a77aec23633bca.
RESULT.json sha256:
a126f21e37399877364d849a98fcbccb4c527acc24afa806a58bc8be96776f27
