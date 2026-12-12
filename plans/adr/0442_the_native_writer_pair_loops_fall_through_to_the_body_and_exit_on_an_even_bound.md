# ADR 0442: The native writer pair loops fall through to the body and exit on an even bound

Status: Proposed

Base: published c6df33d0 (ADR 0441).

## Problem

1. An unscored attribution on 8d07409b (evidence REPORT.md
   adf2bb64) used a scratch width of 65,536 rows at 100,000,000
   elements. The residual gaps to matched C were 0.559 cycles
   per element for the two-source fused writer and 0.416 for
   AXPY, consistent with standalone reproductions of the emitted
   loops: their stack reloads, the per-pair recheck and
   selection of the clamped index, and the loop shape. These are
   not measurements at the production width of ADR 0441. In
   those reproductions, removing the fused loop's six reloads
   saved 0.161 cycles per element and indexing the proven pair
   directly saved another 0.151, but only as a diagnostic on
   valid arrays, not as a safe replacement for the clamp.
2. On c6df33d0 one successful pair of the 16,384-row live route
   executes 20 machine instructions for fused, six of them stack
   reloads, and 15 for AXPY, one a reload. The loop branches to
   its body on the taken edge and re-evaluates the pair
   condition and clamp every iteration.
3. An unscored calibration on c6df33d0 (evidence REPORT.md
   d19bcfe4, SHA256SUMS 8b02d6a7), in the balanced 24-round
   design of ADR 0441 on strix CPU 4 at 65,536 elements, timed
   three throwaway lowerings against the unmodified runner after
   an A/A of 1.0028 fused, 0.9999 AXPY and 1.0001 `cumsum`.
   Inverting the pair branch so that the body falls through
   removed every reload and gave median paired ratios of 0.714
   fused and 0.991 AXPY. Adding an invariant even bound, end &
   −2 computed once at entry, with the loop exiting on unsigned
   even_end ≤ row and the index selected by the existing
   speculation guard, gave 0.658 fused (0.616 to 0.690) and
   0.917 AXPY (0.878 to 0.967), with 13 instructions per pair in
   both kernels and `cumsum` unchanged at 1.000. Hoisting the
   clamp into the header gave the same speed with a harder
   proof.

## Decision

1. Goal: the pair loops of the AXPY writer prefix (ADRs 0410,
   0419 and 0435, staged and in place) and the two-source fused
   writer prefix (ADRs 0413, 0433 and 0436) execute fewer
   instructions per successful pair. On the frozen fused and
   literal-0.5 AXPY benchmark programs, in both pass windows, a
   successful pair executes fewer than 20 and fewer than 15
   instructions respectively, with no stack reload in the fused
   pair loop. On the four `axpy_regions` listing fixtures (the
   literal, +0, −0 and entry coefficient forms) no form executes
   more instructions per pair than on c6df33d0. The total per
   successful pair is the header (including the conditional
   branch) plus the body plus the latch (the advance and the
   back jump), each instruction counted once, so c6df33d0
   executes 20 for fused and 15 for AXPY. Reloads are a subset
   of this total. Register allocation in other regions is not
   constrained. Every stored value, the operation order, every
   fuel stop and its remaining fuel, every reported error and
   every refusal is exactly what it is today.
2. Scope. Only the native loop shape of those two prefixes
   changes. Their admitted shapes, sealed entries and ABIs, the
   staged and live routes and their tile widths, charges, exit
   validation, Rune source and bytecode are unchanged, and every
   other route, including carried, fill, the scalar prefixes and
   the reductions, keeps its lowering.
3. Safety is kept, not traded. The speculation and short-view
   rules of ADRs 0435, 0436 and 0438 keep their force: each
   guarded base is still the speculation-guarded selection
   between the operand's view and the private initialized
   two-row scratch when the original end is below two, and it
   dominates every wide access; the pair index is selected by
   the speculation guard to zero on the exit side, on entry and
   after every back edge, with the same guard value deciding the
   branch and the selection; every wide access uses the guarded
   base for its role and that selected index scaled by eight. If
   the loop exits on an even bound, the argument is stated and
   audited: even_end = original end & −2; the body is entered if
   and only if unsigned row < even_end, the body is the
   fall-through successor with no other predecessor, and the
   same guard selects zero for the non-admitted pair; the only
   predecessors of the header are the zero seed and the exact +2
   back edge, so a row below the even bound has two available
   elements, the induction cannot wrap, and the loop leaves zero
   or one scalar row under the original end to the unchanged
   scalar continuation and handoff, whose bound remains the
   original end. The min tree over all physical lengths, the
   positive logical limit and floor(initial fuel / 2), the entry
   eligibility and the fuel SSA are unchanged. Only pure
   loop-invariant values whose operands dominate the insertion
   point are hoisted. The separate multiply and add and the
   exact coefficient provenance of ADR 0438 Decision 3 are kept.
4. The IR audits on the original and the optimized IR, the
   Cranelift verifier and the machine-listing checks, each as
   applicable, follow the new form and reject, before any
   timing: a weakened or wrong bound or mask, swapped
   successors, a mismatched guard between branch and selection,
   swapped select arms, a raw unselected index, a short-view
   bypass or wrong scratch base, a wrong induction seed or
   stride, a non-dominating hoist, a wrong operand or row, a
   wrong handoff, a nonzero exit-side index, an extra
   predecessor that bypasses the guard, a scalar tail bounded by
   the even bound instead of the original end (which drops an
   odd last row), a fused multiply-add, every coefficient
   mutation that is rejected today, a listing padded to the
   count limit and a planted fused stack reload. Each rejection
   is shown by a planted mutation.
5. The mechanism is the implementer's, after reading the
   lowering, the audits and the pinned Cranelift's placement of
   pure values; the calibration's arm B is the reference design.
6. The comparison, frozen by hash before any engine edit in an
   rnx-bench follower: on idle strix CPU 4, in the balanced
   design of ADR 0441 (equal-length install paths and distinct
   equal-length cache roots, 24 rounds in adjacent role-reversed
   pairs with each cell in each position equally often, each
   cell the median of three consecutive processes, every order
   and acceptance rule frozen and no sample discarded), the
   user-mode cycle slope per element between 2,048 and 8,192
   passes of the fused, AXPY and `cumsum` writer programs at
   65,536 elements, scored, each run by the installed runner
   built from c6df33d0 and by the candidate runner, native code
   on, with expected checksums. A 24-round A/A of the base
   runner against itself on each scored program, and the record
   stops before any engine edit if any median lies outside 0.98
   to 1.02. The limits, each a median paired candidate-over-base
   ratio at 65,536: fused at most 0.80, AXPY at most 0.95 and
   `cumsum` at most 1.02. Fused and AXPY at 1,048,576 and
   100,000,000 elements are frozen and timed unscored in the
   same session, the 100,000,000 rows descriptive under ADR
   0441's qualification. Then one bounded prototype, measured in
   one fresh session, clears every limit before the candidate.
7. No new engine value, payload variant, storage layout, sealed
   entry or dependency. Every fixed-route row keeps its bands,
   and any changed pinned function is confirmed in writing as an
   exact pair before the gate is scored. One candidate, one
   scored gate.

## Controls

1. The A/A, the comparison, the limits and the unscored measures
   of Decision 6, in the Results.
2. The header, body, latch and reload counts of Decision 1 from
   the emitted listings on c6df33d0 and on the candidate, for
   the two benchmark programs in both pass windows and the four
   `axpy_regions` fixtures, in the Results. One compiled loop
   per fixture serves both the staged and the live calls, and
   both are executed with that listing. A separate untimed
   observer, never in the timed binaries, confirms that both
   benchmark windows take four 16,384-row live calls at 65,536
   elements, executing the listing counted. Coefficient behavior
   tests, including a runtime zero and a nonzero literal other
   than 0.5, keep their outcomes.
3. Exact outputs against the checked interpreter: at both tile
   widths, every offset from −5 through +5 around the first,
   middle and last interior seam of an 81,921-row interval,
   forcing the width where needed; at 65,535, 65,536, 65,537 and
   81,921 rows on default dispatch; every length from 1 to 9
   exhaustively, with every fuel value up to the completion
   cost; and, for representative first, middle and last tiles,
   every fuel value within two charges of the charge at the
   first, middle and last pairs and at the scalar handoff. A
   zero length keeps its existing refusal or skip outcome, with
   no native call required. For failed checked calls the error
   and remaining work match, and the visible destination bits
   match the full checked output's prefix with the original
   suffix. Cancellation at entry and at the test-only seam
   checkpoints; aliases and active-reader refusals; partial and
   malformed exits keep their existing outcomes.
4. The planted mutations of Decision 4, each rejected by the IR
   audit, the Cranelift verifier or the machine-listing check,
   on the original and the optimized IR where both apply.
5. Every published prefix capture other than the AXPY and fused
   writers matches its CLIF and VCode byte for byte; the changed
   captures are regenerated, and the change is listed in the
   Results.
6. Every existing refusal, malformed-exit and writer control
   keeps its outcome.
7. One complete final on strix.

