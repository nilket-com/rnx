# Implementation plan 0379: A string parses to a number

Status: Proposed

Paired ADR: ../adr/0379_a_string_parses_to_a_number.md.

1. String parsing of Decisions 1 to 5, and the controls. Run
   rune-suite, rune-clippy, project-suite, root-tests and cross
   by their stage commands, plus fmt, Clippy and preflight, and
   the fixed-route gate. Commit unsigned.
2. Review, signing, one complete final, Results.

## Results

Scope: `parse::<i64>()` and `parse::<f64>()` on a string run on the new
engine; these are the two numeric targets stock's string `parse` has.
The receiver must be a proven string: the existing literal, grouping and
local proofs, plus one added proof, an indexed read from a local Vec
collected from a string split when every use of that local is an indexed
read that feeds a parse. Admission also requires stock's own
registration of the method and of the error types' display and debug
formatting, unmodified. `Ok` holds stock's value. `Err` holds the actual
Rust `ParseIntError` or `ParseFloatError` inside the existing host value
box, formatted through a cold concrete path, so its printed text is
stock's. `parse::<char>()`, `parse::<u64>()`, a missing target, a wrong
argument count and an unproven receiver keep their located Method
refusal. The one protected transition is `Executor::fixed_intrinsic`,
a72325912a020365830131480d9491d1096519b39e63f3b730189ef5360e5843 to
2712f0db77f5c50a442e02b57f395f288f4ed15b986ca3d8d7f6fbe7b3547f72: the
end of the existing cold text-call range moves from 0x8000_007b to
0x8000_007f, still one range test. No opcode or driver changed.

Decision 2 was bent by agreement between Claude and Codex. It says every
other use keeps a compile-time refusal. A use of the error value that
stock itself rejects at run time, such as reading a field of it, instead
runs on the new engine and fails with stock's located diagnostic, exit
status and preceding output. This record adds no compile-time proof of
where a parse error came from. The condition for the bend was a check of
every operation the compiler lowers generically on such a value: 97
source forms on both error types in both native modes, 388 public CLI
runs, each matching forced stock byte for byte in status, output and
diagnostics. 90 forms run on the new engine and 7 keep their earlier
pre-effect fallback. That check found two real differences on an earlier
candidate, a nested comparison that named the enclosing container
instead of the error, and a sort that failed with the wrong error; both
were fixed and a committed CLI test covers them.

Two earlier unsigned candidates stopped at the pre-sign screen and never
had a final. dcb9414e routed the errors through the generic adapter
descriptor, which added 57 relative relocations to the installed runner
and raised shared_rows native-on setup by 706 instructions against an
allowance of 11. 4bbba183 added a heap payload variant, which removed
that cost but raised native-off Sieve and Permute by about 1 percent,
mostly in `Payload::tag`. The signed candidate changes neither the
payload enum nor the descriptor: `Payload::tag`, 168 bytes with 19
switch destinations, and seven other store functions have identical
normalized disassembly to baff4cf2 in both images.

Controls:
- Control 1. Through the public CLI in both native modes, valid, signed,
  overflowing, empty, whitespace-padded and malformed input for both
  targets, an error propagated by `?` out of `main`, and matched,
  unwrapped and formatted errors give stock's output, diagnostics and
  exit status. Engine tests check the results and an empty store after
  completion, a fuel cut and cancellation with a live error, on fixed
  and sliced execution.
- Control 2. A compile test refuses an unproven receiver, `char` and
  `u64` targets, a missing target, an extra argument, and a split Vec
  that is written or aliased. Through the public CLI the other parse
  targets fall back before any effect with stock's outcome. The earlier
  refusal witness for a literal `parse::<i64>()` now uses
  `parse::<char>()`, and four registry expectations for literal and
  local receivers with the two targets changed from refused to admitted.
- Control 3. All 118 public file entries keep their routes, outputs and
  exits in both native modes. The archived reranker of 0151, run with
  file fallback disabled, now first refuses at line 129,
  `polars::col("pid")`, as Native, instead of at its parse on line 125;
  with fallback it still gives stock's output. Cross passed.
- Control 4. No scored fixture parses a string and no parse function is
  charged in any scored profile. In the final, the installed runner's
  relative relocations fell from 31,639 to 31,628, which lowers loader
  work by 154 instructions on every native-on T row. Beside that,
  native-on T setup rose 12 instructions on fib and loops, in libc
  `memcmp`; 24 on numeric_calls, Sieve and vec_iter_bool, 12 each in
  `memcmp` and `memcpy`; and 1,389 on Permute, from +1,449 in `memset`,
  -72 in `memcpy` and +12 in `memcmp`; it is unchanged on shared_rows
  and vec_iter_i64. At the larger size in both native modes,
  `Code::intrinsic` and `Executor::fixed_intrinsic` account for +2,320
  and -1,935 instructions on Sieve, a net rise of 385, and for +1,220
  and -980 on Permute, a net rise of 240; execution is unchanged on the
  other six kinds. Why the libc counts changed is not established. Every
  row is inside its ordinary band.
- Control 5. One complete final. The pre-sign screen ran on 70167352,
  whose production sources equal the signed candidate's; the two commits
  after it changed only test expectations.

Final: one complete final, FINAL-v1, ran on
319c86dd6ca6adc216a8cb71296750689c82f509 and passed all 107 stages in
3,842.8 s. Notable stages: rune-suite took 1,986.1 s, cross 499.4 s,
fixed-route 237.3 s, root-tests 200.6 s, rune-clippy 190.0 s,
project-suite 184.6 s and final-controls 112.1 s. Gate rows passed 32 of
32 per-record and 32 of 32 cumulative on the ordinary bands, with no
exemption. fixed-route/RESULT.json sha256
312944dcb4562317ebae61181aeb4d748fe06fc6ba58f215a59b1c2ddc5036ed.
RESULT.json sha256:
55e155f8a57d02abc4b0de510309bb1f865968c6f1963beca680a7ba11aa9669
