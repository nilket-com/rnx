# Implementation plan 0365: A string becomes a local byte string

Status: Proposed

Paired ADR: ../adr/0365_a_string_becomes_a_local_byte_string.md.

1. The conversion and observation of Decisions 1 to 5 and the
   controls. Run rune-suite, root-tests and cross by their stage
   commands, plus fmt, Clippy and preflight, and the fixed-route
   gate. Commit unsigned.
2. Review, signing, one complete final, Results.

## Results

Scope: `let b = s.into_bytes();`, where the compiler proves `s` is a
local String, binds a local byte string on the new engine through the
certified intrinsic `STRING_INTO_LOCAL_BYTES`. At run time the store
moves the string to a fresh handle, so every alias of `s` sees a moved
value, and turns its payload into bytes in place: the allocation, its
capacity and its charge stay together, and nothing is copied or charged
twice. A later read or second `into_bytes` of `s` fails at run time with
stock's located error. Such a local, and a literal one under ADR 0362,
may also be read by `capacity()` through `LOCAL_BYTES_CAPACITY` and
passed whole to `dbg!`, which formats it on its own line as stock's
decimal list within the existing output limits. The proof in
`lower/literal_bytes.rs` counts both as reads and still walks every
other operand. The raw builder refuses the conversion. Both intrinsics
share the cold route of ADRs 0359 and 0362 to 0364. No new opcode, and
no change to string building, general receiver dispatch or `dbg!` for
other values. Protected source transition: `fixed_intrinsic`
9f782780065414d27d82bf2daecfe7c16ad819cdfc203834dec66fbe06ee3153 to
f9591f4aca3fe119c7789090099723454a85c822ea387f6af0aeef58e49436f9,
declared in the fixed-route policy.

Growth correction: with capacity observable, a push that grows a full
byte string now follows stock's `Vec<u8>` rule, doubling with a minimum
of eight, instead of ADR 0364's plain doubling. Capacity equals the
payload's charge, so the change shows only from a full capacity below
four. The table gives the charge after one push on each version and the
budget at which only the old push succeeds:

| Full capacity | cde76356 | 0365 | Old-only budget |
|---:|---:|---:|---:|
| 0 | 1 | 8 | 1 to 7 |
| 1 | 2 | 8 | 2 to 7 |
| 2 | 4 | 8 | 4 to 7 |
| 3 | 6 | 8 | 6 to 7 |

From a full capacity of four or more both double, but a string that
started below four keeps a different sequence: from three, 6, 12 and 24
before, 8, 16 and 32 now. A refused growth fails with StoreCapacity and
leaves the bytes and the previous charge unchanged. In the corpus,
l1-02051 and l1-02053 push onto a full two-byte literal, so their charge
becomes eight instead of four with the same output and exit; l1-02052
refuses its argument before any growth.

Controls:
- Control 1. Store tests pin that the conversion keeps the allocation's
  address, its capacity of 42 and its charge, and leaves an alias of the
  string unreadable. Both drivers print stock's `dbg!` output for an
  empty string, a non-ASCII string, spare capacity, a push into spare
  capacity, a push after `shrink_to_fit` that grows to 8, and a literal;
  each also exceeds the output limit with nothing printed. Converted
  locals release on return, failure, exhaustion and cancellation, with
  the store empty afterwards.
- Control 2. `into_bytes` on a parameter or a literal, an unbound
  conversion, a reassigned source, and a converted local that is
  returned, cloned, captured, placed in an array inside `dbg!` or passed
  to `dbg` as a function value each refuse at compile time with a
  located Unsupported error. Fourteen supplemental CLI probes matched
  stock, including the located errors for reading and converting the
  moved string again.
- Control 3. All 54 public CLI observations passed in both native modes.
  l1-00177, l1-02906 and l1-script-00177 run on the new engine and print
  stock's six lines, `"foo/bar"`, 7, 42, `[102, 111, 111, 47, 98, 97,
  114]`, 7 and 7, with empty stderr and exit 0. l1-02050 still falls
  back, and every other route is unchanged. Legacy-only cases fall from
  55 to 52. Cross passed, with ADR 0356's Bytes substitutions.
- Control 4. Native-on T setup rose by 23 instructions at both sizes on
  all eight kinds: two added relative relocations account for all 23,
  with residual 0, within every allowance after the relocation rule. W
  setup did not change. `fixed_intrinsic` summed over the profiles rose
  from 11,616 to 14,748 instructions, though its only source change is
  the lower bound of the cold Bytes range; `Store::push` stayed at
  19,271,508, and neither new operation records self cost on the scored
  rows. Execution rose at size 5 by 885 instructions on Sieve and 420 on
  Permute, with no other execution change, within both bands. In both
  native modes the profiles attribute all of the added execution
  instructions to `Executor::fixed_intrinsic`: Sieve +177 and +885 at
  sizes 1 and 5, and Permute +84 and +420, which sum to its +3,132 self
  instructions. They locate the cost in the function, not in a
  particular instruction or a compiler cause.
- Control 5. Codex's pre-sign screen gave the same per-record and
  cumulative native-on T setup deltas and the same execution deltas as
  the final on all eight rows.

Final: one complete final, FINAL-v1, ran on
fca4480e00eece27deea57297f4f6206d77377f0 and passed all 107 stages in
3,724.9 s. Notable stages: rune-suite took 2,049.4 s, cross 557.8 s,
fixed-route 240.0 s, root-tests 180.0 s and final-controls 111.0 s. Gate
rows passed 32 of 32 per-record and 32 of 32 cumulative on the ordinary
bands, with no layout drift claimed. fixed-route/RESULT.json sha256
7df8dd3a4f3702ef6b8293b74698b4eb46261332db5f63cda16eab756f9f4442.
RESULT.json sha256:
44b5f33da9afaa5eeab8a4eab246688c889dbcbdee79719c82da6f77a63fc231
