# Implementation plan 0369: A local generator advances with next

Status: Proposed

Paired ADR: ../adr/0369_a_local_generator_advances_with_next.md.

1. The implicit-advancement rule, the local handle and `next()`
   of Decisions 1 to 7, and the controls. Run rune-suite,
   rune-clippy, project-suite, root-tests and cross by their
   stage commands, plus fmt, Clippy and preflight, and the
   fixed-route gate. Commit unsigned.
2. Review, signing, one complete final, Results.

## Results

Scope: a `yield` in effect position still lowers to the ADR 0368 step
and discards the value its resumption would supply. A `yield` whose
value is used, as an initializer, an operand or any other value
position, now refuses at compile time as Yield at that expression,
before any effect, so implicit advancement never hands it unit. A `let`
binding to a call of a directly resolved script generator owns the
existing private packet and never enters ordinary variable lookup. Its
only permitted read is the receiver of a plain zero-argument `next()`,
and any other use, including one in a dead branch or a closure capture,
makes the binding ineligible. `next()` advances the step once and gives
`Some(item)` for each `yield`. At completion it discards the body's
return value and gives `None`, and every later call gives `None`.
Aliases, a `for` loop over a stored generator, and every other handle
ingress stay refused. No new opcode, payload, frame field or executor
field is added, no protected selector changes, and programs containing a
step stay interpreted as a whole under native-on.

Correction to Problem 1: for `let sent = yield 1; yield sent;` under a
`dbg!` of each item, stock prints `1` and then the literal text
`<empty>`, not nothing. The candidate refuses that program and falls
back, so the CLI prints the same two lines in both native modes.

Controls:
- Control 1. The feedback witness refuses at its `yield` on both the
  `for` and the `next()` route, before its first effect, and through the
  public CLI the forced and automatic routes each print the effect once
  followed by `1` and `<empty>`. A `yield` in effect position keeps
  running on the new engine. The five cases ADR 0368 moved replay with
  stock's output in both native modes.
- Control 2. Tests cover interleaved producer and consumer effects,
  exhaustion followed by repeated `None`, a generator abandoned before
  its first step, a producer that fails after an effect, hard fuel
  exhaustion after a `yield` at the sliced location, and release on
  cancellation and a dropped slice, on complete and sliced execution in
  both native modes, with the store empty afterwards.
- Control 3. Captures, aliases, a `for` loop over a stored generator and
  every other handle ingress refuse at compile time with a located
  message.
- Control 4. Over the 118 public file entries in each native mode every
  route is unchanged: 46 remain legacy, l1-00335 to l1-00337 among them
  with first refusal Yield, and l1-00258 to l1-00262 still run on the
  new engine. Cross passed.
- Control 5. Native-on T setup rose 36 instructions at both sizes on all
  eight kinds, all of it three added relative relocations, residual 0.
  Native-off instruction counts and all execution are unchanged;
  `region::cache::build` stayed at 28,998 instructions across the
  sixteen native-on profiles. No scored fixture creates or drives a
  generator. The pre-sign screen gave the same scored rows as the final.

Final: the first unsigned candidate, 0bd854b5, passed the gate but
failed rune-suite at `lowering_keeps_stack_headroom_at_the_depth_bound`:
its check for held generators ran in the generic call path, on every
nested ordinary call. The successor moves that check into
`call_associated`, the method-only path, and the unchanged headroom
control passes. One complete final, FINAL-v1, ran on
e227a1e9daefcf94bbba7b518a337bada3e59099 and passed all 107 stages in
3,783.6 s. Notable stages: rune-suite took 1,905.2 s, cross 481.0 s,
fixed-route 240.4 s, project-suite 220.7 s, root-tests 213.1 s and
final-controls 111.4 s. Gate rows passed 32 of 32 per-record and 32 of
32 cumulative on the ordinary bands, with no exemption.
fixed-route/RESULT.json sha256
6d8704743887466610435e46905870ef5c17a6dda93d4616ced56352b78cb37c.
RESULT.json sha256:
41300afd413d16a802b40740faddb3ebae42a8c2cbe7321d8feeea23d4857649
