# Implementation plan 0364: A local byte string accepts push

Status: Proposed

Paired ADR: ../adr/0364_a_local_byte_string_accepts_push.md.

1. The push of Decisions 1 to 5 and the controls. Run
   rune-suite, root-tests and cross by their stage commands,
   plus fmt, Clippy and preflight, and the fixed-route gate.
   Commit unsigned.
2. Review, signing, one complete final, Results.

## Results

Scope: a local admitted under ADR 0362 may be the receiver of
`push(value)` on the new engine. `lower/literal_bytes.rs` counts a
one-argument push on a proven local as a read beside `len()` and a match
scrutinee, and walks the argument like any other expression, so
`x.push(x.len())` stays admitted and `x.push(x)` keeps its refusal. Both
the statement and the value position lower to the certified intrinsic
`LOCAL_BYTES_PUSH`, with the local's slot and the evaluated argument as
operands; the statement shortcut for generic push now leaves a proven
receiver to that intrinsic, and generic push is unchanged. The argument
is evaluated once, before the push. At run time the store converts it to
a byte under stock's rules, computes any growth by doubling capacity,
and charges it against the store's limits before the bytes change, so a
failed charge leaves the local as it was. The raw builder refuses the
intrinsic. It shares the cold route of ADRs 0359, 0362 and 0363. No new
opcode, and no change to dynamic push, indexing, general receiver
dispatch or the byte-free hot paths. Protected source transition:
`fixed_intrinsic`
463a507f51f0df2cf3f0c67af65ab025d33ff4c566f398d35db95e4841c2d152 to
9f782780065414d27d82bf2daecfe7c16ad819cdfc203834dec66fbe06ee3153,
declared in the fixed-route policy.

Stock's behavior was measured on the old engine before the conversion
was written, and Decision 1 binds to it:

| Argument | Stock outcome |
|---|---|
| 0, 255, 1u64, 1u8, b'A' | appends one byte and gives unit |
| -1, 256, 256u64, i64::MAX, u64::MAX | integer conversion error naming u8 |
| 'A', 1.0, true, "A", (), [1], None | "Expected number type" naming the type |

Decision 5 predicted that no case other than l1-02051 and l1-02053 would
move. It missed l1-02052, whose body is `x.push("s")`. Decision 1
requires that case to run and fail at run time with stock's error, so it
moves too, as a changed-error route: on the public CLI in both native
modes its stdout and stderr are byte-identical to stock, "Expected
number type, but found `std::string::String`" at line 2, column 116 with
the same excerpt and caret, and it exits 1.

Controls:
- Control 1. Focused store and lowering tests cover pushes onto empty,
  short and non-UTF-8 literals, repeated pushes read back through
  `len()` and a later match, `x.push(x.len())`, every row of the stock
  table on both drivers, an argument with an effect evaluated once, a
  growth charge that fails and leaves the local unchanged, and release
  on every exit of ADR 0362 Decision 1 on fixed and sliced execution,
  with the store empty afterwards.
- Control 2. `x.push(x)` and every other use outside Decisions 1 and 2
  keep their located ByteStr refusal. The len and clone contract now
  checks the three push rows against stock, and its coverage refusals
  fall from 50 to 47.
- Control 3. All 48 public CLI observations of the ByteStr corpus passed
  in both native modes. l1-02051 and l1-02053 run on the new engine with
  stock's output and exit, and the effect in l1-02053 prints once;
  l1-02052 moves as described above; every other route is unchanged.
  Legacy-only cases fall from 57 to 55. Cross passed.
- Control 4. `fixed_intrinsic` summed over the profiles fell from 12,204
  to 11,616 instructions, and `Store::push` stayed at 19,271,508
  instructions; the new operation records no self cost on the scored
  rows. Per record, native-on T setup rose by 20 instructions at both
  sizes on seven kinds and by 12 on shared_rows. One added relative
  relocation accounts for 12 of each; the residual is 8 on the seven
  kinds and 0 on shared_rows, within every allowance after the
  relocation rule. Execution fell by 165 instructions at size 5 on Sieve
  and 80 on Permute in both native modes, with no other execution
  change.
- Control 5. Codex's pre-sign screen gave the same per-record and
  cumulative native-on T setup deltas as the final on all eight rows.

Final: one complete final, FINAL-v1, ran on
137c2b03b7c6402d3169faf3c15dc1879d75cfa5 and passed all 107 stages in
3,892.4 s. Notable stages: rune-suite took 2,120.2 s, cross 736.3 s,
fixed-route 241.8 s, root-tests 187.5 s and final-controls 155.7 s. Gate
rows passed 32 of 32 per-record and 32 of 32 cumulative on the ordinary
bands, with no layout drift claimed. fixed-route/RESULT.json sha256
abda4326e342e6d60f831699a8d3d0f478f5b0566a3ac04bf2b134ee28114f31.
RESULT.json sha256:
17f45cde0678c34d169fd3f9ea8cec97ed11b81c8bf05e288687e2ca3205a2cf
