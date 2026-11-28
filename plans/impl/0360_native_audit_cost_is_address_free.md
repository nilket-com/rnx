# Implementation plan 0360: Native audit cost is address-free

Status: Proposed

Paired ADR: ../adr/0360_native_audit_cost_is_address_free.md.

1. The searches of Decisions 1 and 2 and the controls. Run
   rune-suite, root-tests and cross by their stage commands,
   plus fmt, Clippy, preflight and the fixed-route gate. Commit
   unsigned.
2. Review, signing, one complete final, Results.

## Results

Scope: `experimental_native/audit.rs` hands the VCode listing to a new
`audit/listing.rs`. The new scanner walks the listing's bytes once and
splits lines on LF; it finds the `(%rip)`, `(%rsp)` and `(%rbp)` markers
by checking the six bytes after each `(`, and compares mnemonics as
fixed-size arrays while folding ASCII case. It replaces the per-line
`contains`, `starts_with`, `ends_with` and lowercase copy. The machine
trap, relocation and call checks still run first. Line counts, register
counts, the order of checks within a line, the empty-listing refusal and
each finding's original spelling are unchanged. No protected source
transition.

Controls:
- Control 1. In test builds every listing the audit sees is also checked
  by the original code, and the two must agree. All 24 listings captured
  at the machine audit across the 16 native-on fixture and size pairs
  agreed, and the base and candidate produced identical listing bytes
  and order. A unit test pins refusal order, original spelling and line
  endings.
- Control 2. In the optimized build the scanner executed 2,305
  instructions at each of five page-offset placements of the listing and
  the literals, including both at offset 4095.
- Control 3. Fourteen of 32 per-record rows changed, every one native-on
  and every change a drop in setup; execution and every native-off row
  did not change. Size-1 total deltas: Permute -3,531,710, fib
  -1,307,873, Sieve -783,648, vec_iter_i64 -540,650, vec_iter_bool
  -452,969, numeric_calls -401,143 and loops -224,997; the W rows fell
  by roughly half as much. Codex's pre-sign attribution places the drop
  in the audit: on vec_iter_i64 its inclusive cost fell from 765,365 to
  232,858 instructions, and its 9,363 `memcmp` calls are gone.
- Control 4. One complete final, below.

Final: one complete final, FINAL-v1, ran on
d797aefa696c46ee2229b2a67a2a75a20d544ba9 and passed all 107 stages in
3,807.8 s. Notable stages: rune-suite took 1,778.5 s, cross 519.6 s,
root-tests 313.0 s, fixed-route 272.5 s and final-controls 113.1 s. Gate
rows passed 32 of 32 per-record and 32 of 32 cumulative on the ordinary
bands, with no layout drift claimed. fixed-route/RESULT.json sha256
68e5c1d8ec79898f379d6e3d0d617ac3ebc488f89f323b7bd32b4b85d0c25ffc.
RESULT.json sha256:
ab22cf5d3c26c6bfb639d569a78367a4a053011657e3f2021063029f39666ad7
