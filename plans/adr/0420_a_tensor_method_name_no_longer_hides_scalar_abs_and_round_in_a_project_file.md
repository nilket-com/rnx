# ADR 0420: A Tensor method name no longer hides scalar abs and round in a project file

Status: Proposed

Base: published 03a1cbc6 (ADR 0419).

## Problem

1. The census for cutting the paired project image's legacy
   continuation (withdrawn plan bc8df2f7, Codex seq 43115) found
   one ordinary stock program that would stop working:
   `demos/01_mortgage.rn`. On the Polars and Candle installed
   pair the new engine refuses `balance.abs()` at line 38 as
   `Method`, and the program succeeds today only because the
   pair continues it on the old engine. Bare stock admits the
   same file in both native modes.
2. The cause is the pair's Candle registration, not the receiver
   (Codex seq 43133). The pair registers Tensor `abs` and
   `round` through the file-unary provider path, and
   `Context::install_associated` then closes the scalar numeric
   methods' global names for a non-stock associated receiver.
   `Lower::call_numeric_method` rejects on that closed name
   before it looks at the receiver, so on the pair even
   `(-2.5).abs()` refuses, while the explicit `f64::abs`,
   `i64::abs` and `f64::round` paths run.
3. The measured siblings are `f64.abs`, `i64.abs` and
   `f64.round` on literals, tuple locals, parameters,
   conditional values and loop-carried assignments. The mortgage
   helper `money` also calls `round`, so fixing `abs` alone
   would leave the demo refused. Scalar `powf`, `sqrt`, `floor`,
   `ceil`, `checked_abs`, `wrapping_abs` and numeric `cmp`
   already run on the pair. Indexed corpus copies of the
   mortgage (L1 00179) and the float and integer tests 00309 and
   00348 hit the same closure.

## Decision

1. On the sealed file route, the existing scalar `abs` and
   `round` methods run for a receiver proved plain, so that none
   of the competing opaque receiver types can reach the call
   site, when the only providers that closed the name are
   certified, enrolled file-unary methods. The scalar intrinsic
   then tests the actual numeric tag as it does today. Exact
   Tensor dispatch keeps precedence where the receiver is proved
   to be a Tensor, and a receiver that may be either keeps its
   refusal under Decision 3.
2. The proof reuses what exists: the opaque-flow proof for
   checked bodies, and the sealed plain-ingress, argument and
   capture rules for helpers. No numeric type inference, opcode,
   value, payload variant or sealed entry is added.
3. Every other closure stays closed: a stock pair identity
   mismatch, a pending install, a script shadowing the name and
   any provider that is not a certified file-unary method keep
   today's refusal. Mixed scalar and Tensor joins and Tensor
   `powf` keep their refusals.
4. Scalar results are bit-identical to the old engine and to
   bare stock, including -0.0, NaN and ties in `round`. Terminal
   runtime errors stay runtime errors: on the base, in both
   native modes, bare stock and explicit paired legacy give the
   same located error for `true.abs()` (no method on bool) and
   for `i64::MIN.abs()` (numerical overflow), after a preceding
   marker printed exactly once, with exit 1, and the newly
   admitted paired run does the same, neither refusing before
   invocation nor succeeding. Diagnostics for every
   still-refused form are not weaker than today's.
5. The old engine's continuation is unchanged by this record; it
   removes one reason a paired file needs it. The census for the
   cut reruns in its own record, on the base this record
   publishes.
6. The fixed-route gate keeps all 32 plus 32 rows and their
   bands; any changed pinned function is confirmed in writing as
   an exact pair before the gate is scored. No timing limit
   applies. One candidate, one scored gate, one complete final.

## Controls

1. The unedited `demos/01_mortgage.rn` runs on the new engine,
   with no legacy continuation, through the verified project
   manager and the generated pair in both native modes, and
   matches the old engine's output and its checked-in golden
   byte for byte.
2. The siblings of Problem 3 on each receiver shape, on the pair
   and on bare stock, with the bit controls and the
   runtime-error controls (`true.abs()`, `i64::MIN.abs()`) of
   Decision 4.
3. Tensor `abs`, `round` and `sqrt` on the features fixture
   still dispatch to Tensor and match explicit legacy; a file
   using Tensor `abs` beside a helper using scalar `round`
   admits both correctly; a mixed join and Tensor `powf` still
   refuse.
4. The retained fences of Decision 3, each with a witness.
5. The scoped corpus cases admit on the pair: the mortgage
   00179, a file main, byte-identical, and the test-mode rows
   00309 and 00348, which export no file main, through frozen
   file-entry wrappers of their indexed function bodies on the
   generated pair, while their original IDs stay in the ordinary
   corpus lane; the 118 pinned corpus entries in both modes and
   `file-adapter-parity` are unchanged in outcome.
6. One complete final.
