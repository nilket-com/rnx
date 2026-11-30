# Implementation plan 0376: An async closure is awaited once

Status: Proposed

Paired ADR: ../adr/0376_an_async_closure_is_awaited_once.md.

1. The immediately called async closure of Decisions 1 to 6, and
   the controls. Run rune-suite, rune-clippy, project-suite,
   root-tests and cross by their stage commands, plus fmt,
   Clippy and preflight, and the fixed-route gate. Commit
   unsigned.
2. Review, signing, one complete final, Results.

## Results

Scope: a capture-free async closure literal that is called immediately,
with its result bound by `let` to a local and awaited exactly once, runs
on the new engine. Its arguments are evaluated at the call and its body
runs only at the await, under the existing script call, frame and fuel
rules. The body is compiled as a private proof entry: it is reachable
only through that call and await, a host cannot enter it, and it never
becomes an ordinary function value, callback or capture. A second await,
an aliased or escaping result, a capturing closure, a closure stored
before its call and a closure passed as an argument each still refuse as
CallClosure at the closure literal. A body that awaits a host operation
now refuses as Await, located at that await inside the closure body. No
opcode, driver or protected selector was added or changed.

Controls:
- Control 1. Through the public CLI in both native modes, l1-00289's
  shape, `(async || {11})()` bound and awaited once, returns 11 with
  stock's output, exit and diagnostics. A second test prints its two
  argument effects at the call and the body's effect only at the await,
  giving `4\n7\nbetween\nbody\n11\n`; when the result is never awaited
  the body never runs and the output is `4\n7\nbetween\n9\n`. Release
  tests cover completion, an unawaited result, an error in the body, an
  error while the result is held, hard fuel exhaustion and frame
  exhaustion in both native modes. Each runs complete and sliced, cut at
  every one-instruction boundary with both abandonment and cancellation,
  and the store is empty afterwards.
- Control 2. The six refused forms of the scope each refuse at compile
  time with their kind and source span pinned by a frontend test.
  Through the public CLI in both native modes each falls back to the old
  engine on the automatic route, printing an earlier effect once, with
  the exit, output and diagnostics of the forced old engine.
- Control 3. The debug and release replays matched all 118 public
  entries with stock's output and exits in both native modes, and no
  entry changed route. All eleven closures.rn entries, l1-00280 to
  l1-00290, keep their first refusal byte for byte: CallClosure at
  `async |n| n + value`, closures.rn 145:19. The other two async closure
  shapes in that file keep it on the old engine, so eleven entries
  remain legacy-only. Cross passed.
- Control 4. No scored fixture drives an async closure. In the final,
  every per-record row's candidate values equal its base values at both
  sizes, and the pre-sign screen found every profiled instruction total
  and recorded function count equal between candidate and base on all 32
  profiles.
- Control 5. The first complete final, FINAL-v1, ran on
  4729ba25da2b72d083f8859aeccb7e15423134fc, the candidate signed on the
  plan's first base, and failed in 4,258.0 s: in final-controls both
  recovery tests missed a ten-second readiness wait while that stage
  overlapped thirteen others, and the unreaped nested controllers
  stretched the stage to 1,133.5 s. 95 stages passed and 11 never
  started, among them fixed-route. RESULT.json sha256
  e54055e0ec95717d5399658e63a8abf10ca9f7ee4717380217f6d32e3201aa5a. It
  was not rerun. b66b1887 replaced the wait with a readiness pipe and
  reaped the test's process tree, and was published after its own
  complete final passed all 107 stages. This plan was then re-signed on
  b66b1887, and the implementation was rebased onto it with a
  byte-identical patch and screened again; every pre-sign check passed.

Final: one complete final on the rebased candidate, FINAL-v2, ran on
de4023b0ea856cbb89e5ec9ee98f0cf63cae21a9 and passed all 107 stages in
3,757.6 s. Notable stages: rune-suite took 2,105.3 s, cross 642.2 s,
fixed-route 240.4 s, rune-clippy 204.6 s, root-tests 196.5 s,
project-suite 182.3 s and final-controls 150.8 s. Gate rows passed 32 of
32 per-record and 32 of 32 cumulative on the ordinary bands, with no
exemption. fixed-route/RESULT.json sha256
bcda2397909553ebe61656e5e89eb81e05d0cb2ed48a5c99031282797fa6e730.
RESULT.json sha256:
1f70d36565b88d4ea26a53c625ead45547a4df24f0a6a93527eabe46b9709230
