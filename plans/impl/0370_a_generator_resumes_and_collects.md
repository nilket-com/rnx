# Implementation plan 0370: A generator resumes and collects

Status: Proposed

Paired ADR: ../adr/0370_a_generator_resumes_and_collects.md.

1. `resume`, its `GeneratorState` patterns and
   `iter().collect()` of Decisions 1 to 7, and the controls. Run
   rune-suite, rune-clippy, project-suite, root-tests and cross
   by their stage commands, plus fmt, Clippy and preflight, and
   the fixed-route gate. Commit unsigned.
2. Review, signing, one complete final, Results.

## Results

Scope: a local generator under ADR 0369 also accepts `resume(input)`.
The call evaluates `input` once and writes it into the private packet,
and the step restores it into the `yield` expression that suspended the
body. `resume` and `next()` advance the same cursor. Implicit
advancement stays sealed conservatively: a producer whose `yield` value
is observed refuses any implicit drive, including a mix with `resume`,
while a producer with only effect-position yields may mix both. The
result of `resume` is matched in place against the resolved
`GeneratorState::Yielded` and `GeneratorState::Complete` variants
through compiler-private yielded, completed and payload slots, binding
the real payload. No first-class state value exists: a stored or
displayed state, a user variant of the same name, and other patterns
keep their fallback. A `resume` on an exhausted cursor fails through one
certified zero-argument intrinsic with stock's `GeneratorComplete`
detail at the call. `iter().collect::<Vec<_>>()`, directly on a local or
a generator call, drains the remaining cursor into an ordinary vector
under the store limits, ignores the body's return, and consumes the
local, so a later use gives stock's moved-value error. Other adapters
keep their fallback. Programs containing a step stay interpreted under
native-on. Protected source transition: `fixed_intrinsic`
ae062e449883003ced077c7f8f1a4460075e3f869c016d4260b78d64b233f027 to
a72325912a020365830131480d9491d1096519b39e63f3b730189ef5360e5843,
declared in the fixed-route policy. The new intrinsic's test sits near
the top of `fixed_intrinsic`, so every certified call makes one more
comparison. Its measured cost still fell, and a later record that
touches `fixed_intrinsic` can move the test into the cold range.

Controls:
- Control 1. A test sends 77, 4 and 0 to a generator that yields 1, then
  the sent value, then returns its local plus the last sent value. It
  confirms that 77 reaches no `yield`, that the `Yielded` and `Complete`
  patterns bind their payloads, and that an effect between the calls
  prints once. Other tests cover a `resume` after completion with
  stock's error, `next()` and `resume` on one handle, a miss falling to
  `else`, a partial `next()` followed by `collect` of the rest,
  collecting an empty generator, a producer error during `collect`, and
  `collect` at the store limit. Release on every exit holds on complete
  and sliced execution in both native modes, with the store empty
  afterwards.
- Control 2. Through the public CLI, a stored or displayed state, a user
  enum variant named `Yielded` and `iter().skip(1)` fall back with
  stock's output, printing the preceding effect once, and a use of a
  consumed handle gives stock's moved-value error. The two gap-hunt
  generator-method dispositions still refuse.
- Control 3. Over the 118 public file entries in each native mode,
  exactly l1-00335 to l1-00337 moved to the new engine, with stock's
  empty stdout and stderr and exit 0; the five cases of ADR 0368 keep
  theirs. Legacy-only cases fall from 46 to 43, all of them async; no
  synchronous generator case remains on the fallback. Cross passed.
- Control 4. Native-on T setup rose 52 instructions at both sizes on
  seven kinds and 48 on shared_rows. Four added relative relocations
  account for 48 of each, leaving residuals of 4 and 0. Execution fell
  at size 5 by 285 on Sieve and 160 on Permute, and growth by 228 and
  128, all in `fixed_intrinsic`, with no other change. Native-off
  whole-run instruction counts are unchanged on the other six kinds. No
  scored fixture creates or drives a generator.
- Control 5. The per-record rows, the cumulative phase scores and every
  verdict of the pre-sign screen match the final.

Final: the first unsigned candidate, d461ddda, stopped at its screen
with 22 of 32 per-record and 30 of 32 cumulative rows. Five native-off
kinds rose by 300,047 to 2,350,372 instructions at size 5. Inserting
`GeneratorComplete` ahead of `Detail::None` had renumbered the default
detail from 0 to 1. Sizes and field offsets were unchanged, but
successful `Store::get` and `Store::len` calls then set up the nonzero
default before their store check. The successor appends the variant and
asserts in the existing layout test that `Detail::None` keeps
discriminant 0, and the regressions disappear. One complete final,
FINAL-v1, ran on 9c8c85838cfb972264a64f719666e5b50a27807c and passed all
107 stages in 3,752.0 s. Notable stages: rune-suite took 1,967.4 s,
cross 562.4 s, fixed-route 240.4 s, project-suite 234.7 s, root-tests
172.2 s and final-controls 111.1 s. Gate rows passed 32 of 32 per-record
and 32 of 32 cumulative on the ordinary bands, with no exemption.
fixed-route/RESULT.json sha256
b93a81d3643b58ad926694c89bec8de3a768113cfdbef2f188bdfa283535d94a.
RESULT.json sha256:
daf5905c5b7c2d4930470d21144292d68a87b7fef9d64a03c7d34ef06bc9465b

Correction to the Results of ADRs 0366, 0367 and 0369: each describes
the cumulative B1 and B5 values that differed between its pre-sign
screen and its final, on seven native-on T rows, as unscored or outside
the scored rows. They are scored: a cumulative row passes only when its
whole level passes, and `whole_level_scored` is true on those rows. Both
runs of each record passed every row, so no verdict changes. The values
differed because each screen built the historical anchor 48fe3b15 on a
cache miss, while each final reused the published anchor capture; the
two compiled images differ, and the only differing recipe field was the
build environment digest. Making the screen bind the same published
anchor capture is a separate tooling change.
