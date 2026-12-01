# Implementation plan 0378: A stream awaits an async closure

Status: Proposed

Paired ADR: ../adr/0378_a_stream_awaits_an_async_closure.md.

1. The ready producer await and local async closure of Decisions
   1 to 7, the changed dispositions, and the controls. Run
   rune-suite, rune-clippy, project-suite, root-tests and cross
   by their stage commands, plus fmt, Clippy and preflight, and
   the fixed-route gate. Commit unsigned.
2. Review, signing, one complete final, Results.

## Results

Scope: a stream producer step may await a call to a file-local named
async function, and the awaited call runs to completion within the step
as a nested script call. The generator check follows every static and
known closure call reachable from a producer step and refuses a host
wait at its source as Await. An async closure literal bound by `let` to
a local in a file-async function or a stream producer runs on the new
engine when every use of the local is the callee of an immediately
awaited call with the literal's arity. Captures are taken at the
binding, the arguments at each call and the body runs at each await
through the existing indirect call; the closure's slot is not reachable
by ordinary variable lookup and is saved and released with the other
frame slots across a `yield`. Any other use of the local, including
reassignment, an alias, a `yield`, a return, a capture, a call argument,
an aggregate or holding the call's result, refuses as CallClosure at the
literal. In a stream producer, a local closure whose body itself awaits
a script async function is still refused. No opcode, driver or protected
selector was added or changed. Two earlier refusal witnesses that bound
an async closure to a local and awaited one call of it now run, so they
were changed to alias the closure first, which still refuses.

Controls:
- Control 1. Through the public CLI in both native modes, a stream whose
  captured closure reads a parameter rebound after the binding, awaits a
  ready named call as an argument and as a yielded value, and a
  file-async function that awaits a local closure twice return stock's
  results. closures.rn with `closure_nested_async_closure` as the entry
  runs on the new engine with stock's empty output. Release tests cover
  a drained stream, a stream dropped before exhaustion, an error in the
  closure, hard fuel exhaustion and frame exhaustion in both native
  modes, complete and sliced at every one-instruction boundary with
  abandonment and cancellation, with the store empty afterwards.
- Control 2. A frontend test refuses each escaping use of Scope as
  CallClosure located at the literal, and a second refuses a host wait
  two script calls below a producer step as Await located at the host
  call. Through the public CLI in both native modes the same escapes, a
  closure body that awaits a host operation and a producer awaiting a
  script function that waits on the host each fall back on the automatic
  route, printing an earlier effect once, with the exit, output and
  diagnostics of the forced old engine. Before signing, a debug build of
  the candidate also matched stock for a loop-scoped capture read across
  yields and fell back with stock's output for a host wait in a closure,
  in a named helper and directly in a producer. The gap-hunt capture
  case `async/refused` stays refused in the passing rune-suite.
- Control 3. l1-00280 to l1-00290 moved to the new engine in both native
  modes with stock's empty output and exit 0. Before this record every
  one of them first refused as CallClosure at closures.rn 164:26. The
  debug and release replays matched all 118 public file entries with
  stock's output and exits in both native modes, and the other 107 kept
  their routes. No public file entry now runs only on the old engine.
  Cross passed.
- Control 4. No scored fixture drives a stream await of a script call or
  a local async closure. In the final, every per-record row's candidate
  values equal its base values at both sizes, and the pre-sign screen
  found base and candidate instruction totals and every named function's
  count equal on all 32 profiles; on fourteen native-on profiles
  anonymous symbols moved by 0x2000 with unchanged counts.

Final: one complete final, FINAL-v1, ran on
3191ccd9a1aadf8ac08d403c00688c2b986fd151 and passed all 107 stages in
3,595.3 s. Notable stages: rune-suite took 1,903.1 s, cross 544.5 s,
fixed-route 237.9 s, root-tests 180.9 s, rune-clippy 133.8 s,
project-suite 122.7 s and final-controls 110.0 s. Gate rows passed 32 of
32 per-record and 32 of 32 cumulative on the ordinary bands, with no
exemption. fixed-route/RESULT.json sha256
01d1677eb063c6cf0d930924291cbfa87ac36f1a46acfae2b6b4107807e54b2b.
RESULT.json sha256:
d6809e33585ac7c0afb96103bace46c52cede8ce0a66bf9024fa52bd70327ec2
