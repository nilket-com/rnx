# Implementation plan 0368: A for loop drives a script generator

Status: Proposed

Paired ADR: ../adr/0368_a_for_loop_drives_a_script_generator.md.

1. The suspension and the loop consumer of Decisions 1 to 6 and
   the controls. Run rune-suite, rune-clippy, project-suite,
   root-tests and cross by their stage commands, plus fmt,
   Clippy and preflight, and the fixed-route gate. Commit
   unsigned.
2. Review, signing, one complete final, Results.

## Results

Scope: a script function containing `yield` compiles to a private,
interpreted step function whose slot zero holds a compiler-owned tuple,
the next resume point and the saved frame slots. At each `yield` the
step saves every occupied slot into a tuple, records the resume point
and returns the item. On the next call it dispatches on the saved point,
restores the slots, clears the saved tuple and marks the generator
complete until the next `yield`, so a normal return ends the loop. Only
a local `for` loop over a call to a directly resolved script generator
drives the step. The loop builds the initial tuple from the call's
arguments without running the body, calls the step once per iteration,
and binds each item. A `break`, `return`, error, fuel halt or
cancellation releases the tuple through ordinary frame cleanup. No new
opcode, frame field, executor field, value payload or store payload is
added, and no protected selector changes. Hosts cannot enter the step. A
program that contains a step is interpreted as a whole when native code
is on, a stronger rule than Decision 3 needs, which also interprets
ordinary sibling functions; none of the eight scored fixtures contains a
generator, and a later record can narrow it to the suspended body. Every
other generator form keeps its located compile-time refusal.

Controls:
- Control 1. Tests cover a live local changing across a `yield`,
  interleaved producer and consumer effects, a created but never
  iterated generator running nothing, a `break` leaving the body's later
  effects unexecuted, independent invocations and a body that reaches no
  `yield`. Release, cancellation, abandoned slices, error locations and
  matching hard fuel boundaries after a `yield` are covered on complete
  and sliced execution in both native modes, with the store empty
  afterwards.
- Control 2. Generator values outside the direct loop refuse at compile
  time before any effect. l1-00335 to l1-00337 keep their fallback,
  output and exit, but their shared module's first refusal is now Yield
  rather than Condition, because a direct non-loop reference to a
  resolved generator is refused before the surrounding condition. On
  29a20849 the refusal was Condition at line 27, column 5, spanning the
  whole `if let GeneratorState::Yielded(value) = gen.resume(())`
  expression; on the candidate it is Yield at line 10, column 16,
  spanning exactly the `count_numbers(None)` call that receives
  `.iter()`. The new location names a distinct, earlier unsupported use
  and is more specific, in both native modes. The two committed gap-hunt
  Yield dispositions, for generator methods, still refuse.
- Control 3. Over the 118 public file entries in each native mode,
  exactly l1-00258 to l1-00262 moved to the new engine, each with
  stock's empty stdout and stderr and exit 0; no other route label
  changed except the refusal label above. Legacy-only cases fall from 51
  to 46. Cross passed.
- Control 4. Native-on T setup rose at both sizes by 33 on fib, 29 on
  loops, 31 on numeric_calls, 31 on shared_rows, 35 on Sieve, 44 on
  Permute, 29 on vec_iter_i64 and 29 on vec_iter_bool. Two added
  relative relocations account for 24 of each, and the residuals of 5 to
  20 sit within every allowance, 7 against 11 on shared_rows. Compile
  and native setup now inspect generator metadata, and
  `region::cache::build` rose from 28,860 to 28,998 instructions across
  the sixteen native-on profiles. No scored fixture creates or resumes a
  generator, and execution did not change.
- Control 5. The pre-sign screen gave the same per-record and cumulative
  scored rows as the final.

Final: one complete final, FINAL-v1, ran on
2d39404b7213e315c16e09b1f85c9ec88c970949 and passed all 107 stages in
3,679.4 s. Notable stages: rune-suite took 1,818.0 s, cross 518.3 s,
fixed-route 240.0 s, root-tests 187.4 s, project-suite 124.9 s and
final-controls 111.0 s. Gate rows passed 32 of 32 per-record and 32 of
32 cumulative on the ordinary bands, with no exemption.
fixed-route/RESULT.json sha256
3cf9ff6b938d60d046557b79e9967760298083d1f88091d3edc0fa967fdf581f.
RESULT.json sha256:
67e514cfa6941907c8948c9f6e36efc781816d949db1ffa7ffb61fab3fa9fb0d
