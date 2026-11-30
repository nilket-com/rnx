# Implementation plan 0377: An async closure is a callback

Status: Proposed

Paired ADR: ../adr/0377_an_async_closure_is_a_callback.md.

1. The async closure callback of Decisions 1 to 6, and the
   controls. Run rune-suite, rune-clippy, project-suite,
   root-tests and cross by their stage commands, plus fmt,
   Clippy and preflight, and the fixed-route gate. Commit
   unsigned.
2. Review, signing, one complete final, Results.

## Results

Scope: an async closure literal, capturing or not, passed directly as an
argument to a file-local async function runs on the new engine when
every incoming call passes such a literal with the arity the callee
uses, and the callee uses that parameter only as the callee of calls it
awaits at once. The frontend records every incoming argument and seals
the proof for the whole file before publishing code; a caller that
passes anything else, or a parameter used in any other way, refuses the
file at compile time. The closure keeps its existing private environment
and is called through the existing indirect call: captures are taken at
the literal, the callback's arguments at each call and its body runs at
each await. The callee and the closure cannot be entered from the host.
No opcode, driver or protected selector was added or changed. The first
refusal of l1-00280 to l1-00290 moved from CallClosure at closures.rn
145:19, l1-00288's literal, to CallClosure at closures.rn 164:26, the
capturing async closure that l1-00290's stream stores; every other first
refusal kept its kind and span.

Controls:
- Control 1. Through the public CLI in both native modes, a callback
  that captures a local rebound after the call, called twice by its
  callee and awaited each time, prints the callee's entry, each argument
  effect and each body effect in stock's order and returns stock's
  result, and a callback whose parameter is never used never runs its
  body. Codex also ran l1-00288's assertion alone on stock and on the
  new engine in both native modes. Release tests cover completion, an
  error in the body, hard fuel exhaustion and frame exhaustion in both
  native modes, complete and sliced at every one-instruction boundary
  with abandonment and cancellation, with the store empty afterwards.
- Control 2. A frontend test refuses a caller mixing a literal with
  another argument, a non-literal argument in a call held rather than
  awaited, an arity mismatch, a parameter awaited with no literal
  caller, a parameter captured by a closure, and a closure stored before
  it is passed, each with a located CallClosure or Await. A further test
  shows the callee is not entry eligible and that the host's attempt to
  enter it is refused. Through the public CLI in both native modes, a
  callback stored, returned, forwarded to another async function, passed
  to a host function, called without an immediate await, or awaiting a
  host operation falls back on the automatic route, printing an earlier
  effect once, with the exit, output and diagnostics of the forced old
  engine. Before signing, a debug build of the candidate also fell back
  with stock's output when a non-literal reached the callee from a
  stream producer, from an async closure body, through a function-value
  alias and through a forwarding async function.
- Control 3. The debug and release replays matched all 118 public
  entries with stock's output and exits in both native modes, and no
  entry changed route. Eleven entries remain legacy-only, all in
  closures.rn. Cross passed.
- Control 4. No scored fixture drives an async callback. In the final,
  every per-record W row's candidate values equal its base. Native-on T
  rows fell 8 instructions on seven kinds, every kind except
  shared_rows, at both sizes, and shared_rows is unchanged. The pre-sign
  profiles place that change in libc's `__memcmp_avx2_movbe`; no named
  rnx function changed its count, and the cause is not established.

Final: one complete final, FINAL-v1, ran on
4adffce36bcddb2e900a8e87eccbdb0f2699a19d and passed all 107 stages in
3,748.8 s. Notable stages: rune-suite took 1,922.2 s, cross 561.6 s,
fixed-route 239.7 s, root-tests 194.8 s, rune-clippy 184.4 s,
project-suite 129.6 s and final-controls 113.0 s. Gate rows passed 32 of
32 per-record and 32 of 32 cumulative on the ordinary bands, with no
exemption. fixed-route/RESULT.json sha256
1581054da21a8c2c6f2c925b39b95558a5ea9d822865b51f7ae338d91b0b6644.
RESULT.json sha256:
f06df4dd659c64421ea8be77c372ffc6aac15284f769c74bc71f3f04ffdd0c3b
