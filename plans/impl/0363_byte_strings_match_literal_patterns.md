# Implementation plan 0363: Byte strings match literal patterns

Status: Proposed

Paired ADR: ../adr/0363_byte_strings_match_literal_patterns.md.

1. The match of Decisions 1 to 5 and the controls. Run
   rune-suite, root-tests and cross by their stage commands,
   plus fmt, Clippy and preflight, and the fixed-route gate.
   Commit unsigned.
2. Review, signing, one complete final, Results.

## Results

Scope: a `match` whose scrutinee is a byte-string literal, or a local
admitted under ADR 0362, lowers on the new engine when every arm is an
unbound byte-string literal or a wildcard. `lower/literal_bytes.rs`
applies one arm predicate in both the HIR proof and lowering: a match on
a proven local counts as a read, only the scrutinee edge is exempt, and
every guard and arm body, including arms never taken, is still walked
for escaping uses. A literal scrutinee is materialized once into an
owned temporary slot; a local scrutinee reuses its slot. Each literal
arm emits the certified intrinsic `MATCH_LITERAL_BYTES`, whose single
slot operand is followed in the argument pool by the packed pattern; the
seal and the executor validate the slot and the pattern separately, and
the raw builder refuses the intrinsic. At run time it borrows the stored
bytes and compares length and content with the pattern, without a second
allocation, and the existing ordered arm, guard, miss and cleanup
lowering consumes the result. It shares the cold route of ADR 0359 and
ADR 0362. No new opcode, and no change to general equality or receiver
dispatch. Protected source transition: `fixed_intrinsic`
7286762c078b65e81a6d9035c91b0b1bd2abfb9a84939006496ac17662a8f9e9 to
463a507f51f0df2cf3f0c67af65ab025d33ff4c566f398d35db95e4841c2d152,
declared in the fixed-route policy.

Controls:
- Control 1. Store tests pin that both scrutinee forms emit the run-time
  comparison, including an empty literal. They cover a non-UTF-8
  scrutinee with a NUL byte against a shorter prefix and an unequal
  byte, guards with effects, a false guard falling through to a later
  arm, the local read by `len()` after the match, a match with no arm
  taken giving unit, a local read only by a wildcard match, and release
  of the scrutinee on early return, `?`, panic, fuel halt and
  cancellation on fixed and sliced execution, with the store empty
  afterwards. A store too small for the scrutinee fails with
  StoreCapacity before any arm runs.
- Control 2. A binding pattern, a non-byte pattern beside a byte one, an
  escape in a later arm body, a guard that passes the local to a call,
  and a closure in an arm after a wildcard each refuse at compile time
  as ByteStr located at the literal. A match on a parameter keeps its
  Match refusal. Sessions and their helpers admit neither form. In
  `tests/routing_paths.rs`, `match x {b"abc"=>42,_=>x}` in a module
  keeps its fallback, and the effect before it prints once.
- Control 3. All 24 ByteStr corpus entries were replayed through the
  public CLI in both native modes. l1-00371 to l1-00379 now run on the
  new engine with stock's output and exit, and l1-00066 keeps exit 1 and
  its missing-main diagnostic. The pattern gap-hunt contract moves its
  byte case from a declared refusal to exact stock parity (271 to 272
  equal, 11 to 10 refused). Cross passed.
- Control 4. `fixed_intrinsic` summed over the profiles rose from 11,340
  to 12,204 instructions, the amount ADR 0362 removed. `Store::push`
  stayed at 19,271,508 instructions, and the new comparison records no
  self cost on the scored rows. Per record, native-on T setup rose by 36
  instructions at both sizes on all eight kinds, from three added
  relative relocations, within every allowance after the relocation
  rule. W setup did not change. Execution rose by 240 instructions at
  size 5 on Sieve and 120 on Permute in both native modes, again the
  amounts ADR 0362 removed, with no other execution change.
- Control 5. Codex's pre-sign screen gave the same per-record and
  cumulative native-on T setup deltas as the final on all eight rows.

Final: one complete final, FINAL-v1, ran on
0149b8c555193030b2f853bcad63890b830ec197 and passed all 107 stages in
3,807.4 s. Notable stages: rune-suite took 2,065.9 s, cross 694.9 s,
fixed-route 240.2 s, root-tests 191.2 s and final-controls 117.4 s. Gate
rows passed 32 of 32 per-record and 32 of 32 cumulative on the ordinary
bands, with no layout drift claimed. fixed-route/RESULT.json sha256
82a48bd50e6922b4553a5fb5a246a20279783219f610c69cc0056a1210f1581a.
RESULT.json sha256:
e6836126350dbbef740a1756f89ad032f6137c060874bbcdec53d4cc9418c71a
