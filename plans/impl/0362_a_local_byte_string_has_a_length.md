# Implementation plan 0362: A local byte string has a length

Status: Proposed

Paired ADR: ../adr/0362_a_local_byte_string_has_a_length.md.

1. The local and its length of Decisions 1 to 4 and the
   controls. Run rune-suite, root-tests and cross by their stage
   commands, plus fmt, Clippy and preflight, and the fixed-route
   gate. Commit unsigned.
2. Review, signing, one complete final, Results.

## Results

Scope: `lower/literal_bytes.rs` walks the enclosing block's HIR before
the initializer is emitted and admits a `let` binding of a byte-string
literal only when the local is read at least once and every read is the
receiver of a `len()` call; any other edge, including a call argument, a
nested body, a closure or async capture and a call through the variable,
disqualifies it, and a disqualified or never-read binding keeps its
compile-time refusal. An admitted binding lowers to the certified
intrinsic `BIND_LITERAL_BYTES` and each read to `LOCAL_BYTES_LEN`; both
share ADR 0359's cold certified call route in
`execute/literal_bytes.rs`, and the local's slot releases the Bytes
value like any other owned slot. The raw code builder refuses
`BIND_LITERAL_BYTES`, so only the compiler's proof can put a Bytes value
in a slot. No new opcode. Protected source transition: `fixed_intrinsic`
9757fb9bf2cc6c82191da4b1aa8be61ac06f83dc658e6cde0db0e1cb9e49e6d8 to
7286762c078b65e81a6d9035c91b0b1bd2abfb9a84939006496ac17662a8f9e9,
declared in the fixed-route policy; the source carried forward unchanged
from the first candidate.

Controls:
- Control 1. Store tests cover the length of empty, short and non-UTF-8
  literals, repeated evaluation, and release on normal end, early
  return, `?`, a run-time error, a fuel halt and cancellation, on fixed
  and sliced execution, with the store empty afterwards.
- Control 2. Fifteen escapes after a length read, among them a bare
  read, a copy, a call argument, an aggregate, a closure and a move
  capture, a pattern, `clone()`, `len(1)`, indexing, reassignment and a
  call through the variable, each refuse at compile time as ByteStr
  located at the literal, and sessions and their helpers admit no Bytes
  local. A binding never read keeps its fallback (`let x=b"abc";42` in a
  module of `tests/routing_paths.rs`). An effect before a refused use
  prints once on forced and automatic routes.
- Control 3. Of 48 paired CLI observations, only l1-02049 moved: it
  returns 2 on the new engine in both native modes. The rune-suite
  small-forms row `let v = b"abc"; v.len()` now compares against live
  stock and returns 3. Cross passed.
- Control 4. Across 32 profiles per side, `fixed_intrinsic` was active
  in eight, falling from 12,204 to 11,340 instructions; `Store::push`
  was active in ten at 19,271,508 instructions on both sides; the proof
  helpers record no self cost. Per record, native-on T setup rose by 48
  instructions at both sizes, 60 for shared_rows, within every
  allowance, and W setup did not change. Execution fell by 240
  instructions at size 5 on Sieve and 120 on Permute in both native
  modes, with no other execution change.
- Control 5. The first candidate's final failed on the cumulative
  native-on T setup row of vec_iter_i64, +33,686 against an allowance of
  33,096. On the published 0360 and 0361 base, that row is -531,295.
  Codex's pre-sign screen gave the same per-record and cumulative setup
  deltas as the final on all eight native-on T rows, to the instruction.

Final: one complete final, FINAL-v1, ran on
02470e15098600afb2d29463984377db4521a4ef and passed all 107 stages in
3,717.8 s. Notable stages: rune-suite took 2,058.4 s, cross 614.4 s,
fixed-route 238.8 s, root-tests 198.0 s and final-controls 115.8 s. Gate
rows passed 32 of 32 per-record and 32 of 32 cumulative on the ordinary
bands, with no layout drift claimed. fixed-route/RESULT.json sha256
bfe015200fe8d0cc2a0e42be36879c14d2ed8b3c3fd23cad0678b9be54f0fcc8.
RESULT.json sha256:
d342d3e634d74667af8f134992fb395c1c1336b970a1f928ebd94f9ac3b53829
