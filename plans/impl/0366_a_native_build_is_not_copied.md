# Implementation plan 0366: A native build is not copied

Status: Proposed

Paired ADR: ../adr/0366_a_native_build_is_not_copied.md.

1. The build and checkout change of Decisions 1 to 4 and the
   controls. Run rune-suite, root-tests and cross by their stage
   commands, plus fmt, Clippy and preflight, and the fixed-route
   gate. Commit unsigned.
2. Review, signing, one complete final, Results.

## Results

Scope: `cache::build` now takes the build guard and returns the checkout
itself. After a successful load it constructs the program descriptor in
the one-element allocation that was reserved and charged before any
mapping, boxes it, and publishes `Resident::CheckedOut` through
`BuildGuard::publish`, which reborrows the cache only after analysis,
compilation and loading finish; checkout hands the existing owner to its
guard. An empty build publishes `Resident::Empty(summary)` from the same
frame. The by-value `Built` return, whose first 272 bytes were
`ProgramRegions`, is gone. The descriptor variant chosen, every
allocation and charge, the program without regions, cache hits,
checked-out and vanished entries, and unwind cleanup are unchanged. Only
`region/cache.rs` and one native test change; no protected selector,
policy entry or executor entry changes.

Copy evidence: in the paired engine images the 272-byte copy at the
baseline's `PreparedInvocation::invoke` call site is gone. shared_rows
takes the empty route, and its publication also lost the baseline's 400-
and 192-byte copies. Loaded programs keep one 368-byte store into the
reserved descriptor slot, now in `build`, where the baseline made it in
checkout's closure. The other builder copies keep their widths and call
counts. The first unsigned attempt introduced a 200-byte copy in invoke.
The second removed that copy but moved the 184-byte empty summary twice
in the publication closure. Both passed the numeric bands and were
withdrawn under Control 2.

Controls:
- Control 1. Allocator call counts and sizes, and the cache and process
  reservations, match the base in all ten paired observations: cold and
  warm Loops, Recursion, Methods and Empty programs, and a failed
  descriptor reservation. A committed native test pins the same
  descriptor address and charges across reentrant and warm checkout, and
  marker cleanup on unwind. The 54 public CLI observations keep their
  route, output and exit.
- Control 2. The copy evidence above.
- Control 3. Native-on T setup fell at both sizes by 322 on fib, 286 on
  loops, 272 on numeric_calls, 316 on shared_rows, 301 on Sieve, 307 on
  vec_iter_i64 and 301 on vec_iter_bool, each with one relative
  relocation fewer. It rose 1,054 on Permute: `methods::analyze` makes
  the same 207 calls clearing 1,024 stack bytes at the same site, and
  each costs 7 more instructions in libc's memset (+1,449), consistent
  with a change in the destination's stack alignment; other setup fell
  by 395. Execution changed by one instruction, −1 on shared_rows at
  size 5, and growth by none. All per-record rows and all cumulative
  phase scores and verdicts matched the pre-sign screen. The unscored
  historical whole-run B1 and B5 fields differed on seven cumulative
  native-on T rows.

Final: three attempts preceded the passing run. FINAL-v1 and FINAL-v2 on
9000dc2b were refused at bootstrap disk admission, 151,124,590,592 bytes
free against the published limit of 151,152,450,560, with no stage run
(BOOTSTRAP-FAIL.json sha256
e3d441d01a9a211295aeab9d55788e20e61588b67d2e16d98475f0c4a4fce2b9 and
937a36cfb0b3a9ed00857090c8de5017cee5788aeab69977ab749225e252ecb8).
FINAL-v3 on 9000dc2b failed rune-clippy after 2,536.2 s: with the
native-code features, two `panic!` calls in the new native test were
ambiguous imports, denied by `-D warnings` (RESULT.json sha256
bd83044efbd7a59a69d496800f0a3fc100cb041427c1acffae719feff8caf3ab). The
successor qualifies them as `std::panic!` and changes nothing else.
FINAL-v4 ran on fd76f99073ec04cb0cdfc0e31dc4447bc10ab370 and passed all
107 stages in 3,705.9 s. Notable stages: rune-suite took 1,992.8 s,
cross 608.7 s, fixed-route 238.4 s, root-tests 211.6 s, rune-clippy
129.7 s and final-controls 113.3 s. Gate rows passed 32 of 32 per-record
and 32 of 32 cumulative on the ordinary bands, with no exemption.
fixed-route/RESULT.json sha256
7cf23c89070d63d1c8652f151bcb4594fa25c57a72a51709fa6349b2794511fd.
RESULT.json sha256:
dfc720d947f8428972d6ed6690c0be530417d2cd1c99fd4dc7363184708cd1a1
