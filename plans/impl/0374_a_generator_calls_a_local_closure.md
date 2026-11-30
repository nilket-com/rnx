# Implementation plan 0374: A generator calls a local closure

Status: Proposed

Paired ADR: ../adr/0374_a_generator_calls_a_local_closure.md.

1. The local closure call from a generator step of Decisions 1
   to 4, and the controls. Run rune-suite, rune-clippy,
   project-suite, root-tests and cross by their stage commands,
   plus fmt, Clippy and preflight, and the fixed-route gate.
   Commit unsigned.
2. Review, signing, one complete final, Results.

## Results

Scope: inside a generator step, a call whose callee is a source
variable, parenthesized or not, may now acquire a proof. The lowering
records the call's program counter against the variable. When the body
is sealed, the binding may be used only as a callee: no other read,
assignment or capture anywhere in the body, even on a dead branch. Its
initializer must resolve to a synchronous script closure defined in that
body, with or without captures; an ordinary named function bound to a
local still refuses. The proof then binds that `CallValue` to the
producer and the resolved target, and the generator seal walks the
target and its script callees under the existing rule that nothing
reachable re-enters a generator step. Any `CallValue` in a step without
such a proof still refuses as Yield at the call, and a refusal found
transitively is attributed to the local call that needed it. The runtime
call, the captures, the generator packet, the drivers and every
protected selector are unchanged.

Controls:
- Control 1. Focused tests cover a closure called before the first
  `yield`, between yields and after the last; a captured vector read
  through several suspensions; and release on abandonment, panic, hard
  fuel exhaustion, cancellation and a dropped slice at every cut, on
  complete and sliced execution in both native modes, with no live
  entries or payload bytes afterwards.
- Control 2. An unknown indirect target and a closure that reaches its
  own generator keep the Yield refusal, and an earlier effect prints
  once through the fallback.
- Control 3. The committed public witness, a generator yielding three
  values through a capturing local closure, returns 3 on the new engine
  with stock's bytes in both native modes. The debug and release replays
  matched all 118 public entries with stock's streams and exits in both
  native modes, with no route change; fourteen remain legacy-only, as
  Decision 4 expected. Cross passed.
- Control 4. Native-on T setup rose 36 instructions at both sizes on all
  eight kinds, all of it three added relative relocations, residual 0.
  Execution and growth did not change, every execution profile has the
  base's totals and named-function counts, and no scored fixture calls a
  closure from a generator.
- Control 5. The pre-sign screen also passed every row, and its
  per-record rows match the final's.

Final: the first unsigned candidate, e44d8c11, passed the gate but
failed rune-suite's unoptimized stack-headroom control on 127 nested
ordinary calls, because it lowered indirect-call temporaries in the
frame of every named call. The successor moves them into a separate
lowering function, and the unchanged control passes. One complete final,
FINAL-v1, ran on ef2a98cf42534003453bc1f998ef43bf7fb4f324 and passed all
107 stages in 3,928.5 s. Notable stages: rune-suite took 2,172.6 s,
cross 455.5 s, fixed-route 239.6 s, root-tests 167.6 s, final-controls
116.0 s and project-suite 108.7 s. Gate rows passed 32 of 32 per-record
and 32 of 32 cumulative on the ordinary bands, with no exemption.
fixed-route/RESULT.json sha256
d97f9eb814abecd7f7d7670d1ebe7a8e1c4c3383b37dce4fe280a131f33ee45a.
RESULT.json sha256:
bdf3a401bff239cf1d298804b339ea76efcdd212142dd7d1b463befe2f19f35f
