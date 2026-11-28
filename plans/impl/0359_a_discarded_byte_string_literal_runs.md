# Implementation plan 0359: A discarded byte-string literal runs

Status: Proposed

Paired ADR: ../adr/0359_a_discarded_byte_string_literal_runs.md.

1. The literal of Decisions 1 to 4 and the controls. Run
   rune-suite, root-tests and cross by their stage commands,
   plus fmt, Clippy and preflight. Commit unsigned.
2. Review, signing, one complete final, Results.

## Results

Scope: `Lower::effect` lowers a byte-string literal whose value is
discarded to a certified arity-0 `Call` of the new intrinsic
`DISCARD_LITERAL_BYTES`. The literal's bytes are packed as a length and
little-endian words in the function's argument pool, a descriptor
checked when the code is sealed and again by the call. The cold
`Store::discard_literal_bytes` checks admission room, builds the exact
bytes, admits a `Payload::Bytes` leaf and releases it; the call then
writes unit. Escape analysis marks the intrinsic as non-escaping. Value
uses, runtime literal patterns and constant evaluation keep their prior
located compile-time refusals. The heap comment on `Payload::Bytes` and
the routing inventory's Bytes description now name the discarded
literal. No new opcode, and push, indexing and receiver dispatch do not
change.

The guard produced one SHA-256 transition against b87c5a25, declared in
`tools/column/fixed_route_policy.json` with this ADR's path. Preflight
required the policy file's size limit in `ci/data_consumers.json` to
rise from 20,279 to 20,790 bytes.

| Executor method | Published source | Candidate source |
| --- | --- | --- |
| `fixed_intrinsic` | `ea656353f127000eff91976b84199a502804e4f0e2b57bf7c112cb4de6f8196f` | `9757fb9bf2cc6c82191da4b1aa8be61ac06f83dc658e6cde0db0e1cb9e49e6d8` |

Controls:
- Control 1. A two-driver test runs a five-byte literal holding NUL and
  0xff twice through a helper, plus an empty literal, under fixed and
  sliced execution. It checks the exact bytes, the charge and the
  release, and that a four-byte budget refuses. A seal test rejects six
  malformed calls: a missing, truncated or oversized descriptor, a bad
  start, a nonzero operand count and an out-of-range destination. A root
  test runs `b"\0\xff"; 7` through the public CLI on the new engine
  without fallback.
- Control 2. Each remaining use refuses at compile time with its prior
  refusal: a value-producing literal and a `let` binding with ByteStr at
  the literal, a literal pattern with Match over the whole `match`
  expression, and a constant with FrontendDiagnostic at the literal.
  Forced legacy and automatic fallback print an effect before a refused
  literal once.
- Control 3. No case moved. In Codex's pre-sign corpus replay all 13
  cases that succeed only on the old core and the 11 ByteStr
  changed-error cases kept equal exits, output and refusal text in both
  native modes. Cross passed in the final, with ADR 0356's Bytes
  substitutions.
- Control 4. The two new functions are present in the candidate image
  and have no attributed instructions in any scored capture. Eight of 32
  per-record rows changed, all upward: Sieve rose 35 instructions at
  size 1 and 175 at size 5 in all four of its rows, and Permute 16 and
  80. Codex's pre-sign attribution places the rise in `fixed_intrinsic`,
  the new identifier comparison on existing cold intrinsic calls: 11,592
  to 12,204 instructions summed over the matched captures. `Store::push`
  is unchanged at 19,271,508.

Final: one complete final, FINAL-v1, ran on
1426c94c41dcf4ee368e7d8fab2f0610d3847ce0 and passed all 107 stages in
3,716.5 s. Notable stages: rune-suite took 2,004.8 s, cross 724.7 s,
fixed-route 239.2 s, root-tests 191.0 s and final-controls 153.2 s. Gate
rows passed 32 of 32 per-record and 32 of 32 cumulative on the ordinary
bands, with no layout drift claimed. fixed-route/RESULT.json sha256
2992cc956d748c9e125874616459be0b35494c5efa1f7c151fc3834927bb00c9.
RESULT.json sha256:
d6dc2f60bb870b9d0db744128b5593c596bb07410003faedd797cba531b4775e
