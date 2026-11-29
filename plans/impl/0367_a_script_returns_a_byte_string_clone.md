# Implementation plan 0367: A script returns a byte string clone

Status: Proposed

Paired ADR: ../adr/0367_a_script_returns_a_byte_string_clone.md.

1. The clone, the return proof, the internal entry rule and the
   renderer observation of Decisions 1 to 7, and the controls.
   Run rune-suite, root-tests and cross by their stage commands,
   plus fmt, Clippy and preflight, and the fixed-route gate.
   Commit unsigned.
2. Review, signing, one complete final, Results.

## Results

Scope: `clone()` on a local admitted under ADR 0362 runs through the
certified intrinsic `CLONE_LOCAL_BYTES` and gives an independent byte
string whose capacity is its length. A sealing proof in
`frontend/byte_returns.rs` admits the clone only as a function's single
unconditional tail value, in a synchronous file, with no other return,
`?`, `yield` or label in that body. It then follows resolved script
identities from `main` to that one producer through unconditional tail
calls. Every function on the chain must have exactly one source use, its
predecessor's tail call, and `main` none, and every one becomes
entry-ineligible. Any other shape keeps the located ByteStr refusal.
`Executor::prepare` delegates to a private `prepare_entry`, so ordinary
entries pass the same entry policy as before. Only `prepare_byte_file`,
for the program's certified byte-file main, skips the entry-refused
check, and every other admission and formatter check still runs. Its
`PreparedByteFile` enters through the same non-generic dispatcher, keeps
the result rooted while the CLI observes at most its string-byte limit
plus the full length, and releases the root on every exit. The CLI
prints that observation through `file_bytes` with stock's escaped byte
literal. The generic `Executor::invoke` route keeps refusing the
producer. Protected source transitions: `Executor::prepare`
814bc63bb9e045fb60fd79c0f714d7014a62eefcd578986d5ab364efbc37b402 to
2b3c6898012486c3d268f42c7d2d1cab0521d18e83ce67da921fbe1b15d500cb, and
`fixed_intrinsic`
f9591f4aca3fe119c7789090099723454a85c822ea387f6af0aeef58e49436f9 to
ae062e449883003ced077c7f8f1a4460075e3f869c016d4260b78d64b233f027, both
declared in the fixed-route policy.

Controls:
- Control 1. Store tests pin that a clone of a pushed literal drops the
  spare capacity and stays independent of later pushes on the source. A
  forwarded clone reaches only the file observation, and each frame
  releases its values on every byte-return exit in both drivers, with
  the store empty afterwards.
- Control 2. With the two-function chain present, a second caller that
  takes `leaf().len()`, wraps it in an array, passes it to `id`,
  discards it, calls `leaf` or `relay` through a function value, or
  calls `main` each refuses at compile time as ByteStr at a located
  span, and its earlier `println!` does not run. Returning the local
  itself, and returning a clone bound to a second local, keep their
  refusal. In `tests/routing_paths.rs`, a forwarded clone of
  `b"\x00\xff\"\\"` prints stock's escaped literal after its effect
  prints once, and `relay().len()` in `main` keeps its fallback. A
  renderer test pins stock's escaping and the omitted-length form under
  the string-byte limit.
- Control 3. All 54 public CLI observations of the ByteStr corpus passed
  in both native modes. Only l1-02050 changed route: it prints `b"ab"`
  and a newline, with empty stderr, and exits 0. Legacy-only cases fall
  from 52 to 51. Cross passed.
- Control 4. Native-on T setup rose at both sizes by 37 on fib, 28 on
  loops, 14 on numeric_calls, 16 on shared_rows, 32 on Sieve, 38 on
  vec_iter_i64 and 32 on vec_iter_bool, and fell 1,337 on Permute. Each
  row has one relative relocation fewer. On shared_rows the loader
  accounts for all 16, residual 0. Execution fell at size 5 by 720 on
  Sieve and 340 on Permute, and growth by 576 and 272, with no other
  execution change. `fixed_intrinsic` summed over the profiles fell from
  14,748 to 12,204 instructions, and `Store::push` stayed at 19,271,508.
  None of the new helpers records separate self cost on the scored rows.
- Control 5. All 32 per-record rows of the pre-sign screen match the
  final exactly. In seven cumulative native-on T rows only the unscored
  raw B1 and B5 fields differ; every scored phase value and verdict
  matches.

Final: two earlier candidates ran first. The first, on 8b3cb263, never
reached a final: its screen failed shared_rows native-on T setup by one
instruction against an allowance of 11, all in an existing 272-byte copy
whose cost depended on stack alignment. ADR 0366 removed that copy. The
second, bfcf9857 on 88878249, failed FINAL-v1 after 2,844.1 s in
project-suite only. A quiet-capture test bounded `finish` at 8 s of wall
clock and took 9.03 s under the final's load (RESULT.json sha256
df0df5e5e48f634ff80e238a6120d101d573ad1f5111ad55cedc5e099b3bf750). The
fix on 3939a06d made that test observe the writer instead. FINAL-v2 ran
on d6b94075072cf52b636e78e2e1afd197b67e36f3 and passed all 107 stages in
3,669.8 s. Notable stages: rune-suite took 1,999.6 s, cross 645.5 s,
fixed-route 238.5 s, project-suite 184.4 s, root-tests 178.6 s and
final-controls 115.7 s. Gate rows passed 32 of 32 per-record and 32 of
32 cumulative on the ordinary bands, with no exemption.
fixed-route/RESULT.json sha256
f95ac2bdd98110753f8017d108b859cdeaa4bf0b049fdd94f46e1d5f41b3f144.
RESULT.json sha256:
e6d72d5c731f8f45c33875c63b1a3fe7b20ce9ff273023d421400600433849e7
