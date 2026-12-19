# ADR 0470: Numeric conditionals receive shared number methods on the execution engine

Status: Proposed

Base: published 914484a2 (ADR 0469).

## Problem

1. The retirement of the legacy VM resumes at row 4 of the early
   view that 0463 cited, as 0469's Decision 8 set: common method,
   iterator and function-value gaps. Codex's read-only view of row 4
   on 914484a2 (`REPORT.md` 41d37c3a, its `SHA256SUMS` 3a8d712d) ran
   the 51 core examples as built-in files in both native requests.
   In each request, 48 select the legacy VM, with the same first
   refusal and output in both, and six of them belong to row 4:

   | Example | First refusal | Missing evidence |
   |---|---|---|
   | `method-conditional-max` | Method | a conditional receiver |
   | `method-indexed-partial-cmp` | Method | an indexed receiver |
   | `qualified-iterator-source` | Method | a held adapter chain |
   | `qualified-vec-insert` | Native | a certified `Vec` body |
   | `qualified-vec-remove` | Native | a certified `Vec` body |
   | `qualified-vec-token` | Native | a certified `Vec` body |

   Each needs different evidence, so row 4 is split. This record
   takes the first: a full conditional as the receiver of a shared
   number method.
2. `call_number_method`
   (`rune/crates/rune/src/execution/lower/number_methods.rs:174-219`)
   refuses a method turbofish and a wrong arity, then asks
   `number_receiver` (lines 50-168) for the receiver's type. That
   proof covers numeric literals, groups, some blocks, constants,
   arithmetic, calls and locals whose writes keep their type. It has
   no case for a conditional or an index.
   - With a proven type, the call compiles to its exact pair when
     `context.number_pair`
     (`rune/crates/rune/src/compile/context.rs:1440`) holds it.
   - Without one, it needs the method's dynamic ID. `min`, `max` and
     `partial_cmp` have none, because receivers outside the numeric
     types also provide these names
     (`rune/crates/rune/src/function/number.rs:161-165` and
     `198-204`), so lowering refuses with `Method`, and a built-in
     file run selects the legacy VM.
3. So `pub fn main(_){(if true{1}else{2}).max(1)}`, the example
   `method-conditional-max`, prints 1 through the legacy VM. Line 46
   of `rune/crates/rune/src/execution/frontend/number_method_tests.rs`
   pins that refusal, beside the indexed `partial_cmp` at line 47.
   The execution heap already runs all seven shared pairs: `min` and
   `max` on `i64`, `u64` and `f64`, and `partial_cmp` on `f64`
   (`rune/crates/rune/src/execution/heap/number_methods.rs:166-174`).
4. A conditional without `else` can give unit even when its guard is
   true (`rune/crates/rune/src/execution/lower.rs:1231-1289`), so arm
   values alone cannot prove its type. Script receivers have their
   own branch join, at lines 828-840 of
   `rune/crates/rune/src/execution/frontend/receiver_proofs.rs`, but
   its method set comes from script instances and is empty here.
5. `number_methods.rs` is an RE identity input
   (`tools/identity/inputs.tsv:375`), so changing it changes all four
   source identities.

## Decision

1. A conditional proves the receiver type of a shared number method
   when all of these hold:
   - it has an explicit `else`, and every arm, each `else if`
     included, is an unlabeled block whose normal value tail is a
     numeric literal: one that lowers to HIR `Lit::Signed`,
     `Lit::Unsigned` or `Lit::Float`. Groups may wrap each tail and
     the whole conditional;
   - every such literal has the same HIR kind. Scalar byte literals
     such as `b'A'` and suffixed literals such as `1u8` lower to
     `Lit::Unsigned`, as `2u64` does
     (`rune/crates/rune/src/hir/lowering2.rs:5954-5999`), so they
     count as unsigned. Byte strings and `Bytes` operations stay
     out. The proof reads HIR kinds, never source tokens;
   - every guard is an ordinary expression, not a pattern, and every
     arm is checked even when a guard is constant;
   - one budget bounds the whole walk through arms and groups, and
     reaching it gives no proof.

   Anything else gives no proof and keeps today's path: a pattern
   guard, a missing tail or `else`, mixed types, labels, indexing, a
   local as the proof's root, or an unknown form.
2. The proof is a bounded extra check that runs only after
   `number_receiver` misses, and only for the shared names. It does
   not extend `number_receiver`, which also feeds arithmetic, locals,
   chains and `proven_number_method`. Closed script names keep their
   path (`method_script.closed`), even where the dynamic-ID check
   would have fallen through. The turbofish and arity checks keep
   their order. A proven pair still needs `Pair::new`
   (`rune/crates/rune/src/function/number.rs:348-352`) and
   `context.number_pair`, and a missing pair still refuses
   `Method`.
3. Evaluation order and effects don't change. The receiver is
   evaluated first and once, through the existing conditional
   lowering, then the arguments, then the call. No arm is folded
   away or evaluated twice, and a constant guard still lowers every
   arm.
4. Results are the legacy VM's. With ample work, for every program
   the differential covers, the candidate's automatic selection gives
   the forced legacy run's exit, exact output, effects in order and
   located diagnostics, in both native requests. Ordinary error
   cases keep their exact output and location. `method-conditional-max`
   moves to execution and still prints 1. The other five row 4
   examples and the other core examples keep their engine, output
   and exit, so 47 select the legacy VM in each request.
5. Tests. The deciding test is a live file differential at ample
   work in `tests/routing_paths.rs`, on its `run` helper (lines
   25-120), comparing forced legacy with the candidate's automatic
   selection in both native requests:
   - positives, each with a single debug selection of execution: all
     seven pairs, both guard results, `else if`, an unused function
     body, a skipped panic in the arm not taken, a bad argument, and
     `Ordering` compared by value; and a case whose guard, arm and
     argument print g, b and r before the result 3, each once and in
     that order; a scalar byte literal arm such as `b'A'` against a
     `u64` arm;
   - negatives, frozen at their base refusal and route: mixed arm
     types, a byte string arm, a missing `else`, indexed and held
     receivers, unknown or mutated locals, a method turbofish, a
     wrong arity and a script method that shadows the name;
   - an unchanged execution control: the existing `sqrt` provider
     conflict, which already runs on execution and prints 2.0 in
     both requests;
   - a missing or substituted provider, at the frontend.

   In `number_method_tests.rs`, line 46 moves to the admitted
   sources. Line 47 stays refused, as do the gap-hunt negatives at
   lines 3154 and 3163 of `cases.json` in
   `rune/crates/rune/src/execution/tests/gap_hunt/numeric_methods/`.
   The tests also cover any change in error precedence where
   lowering now reaches an operand or a function body, and the proof
   walk's own limit on each side, apart from runtime work.

   Budget and interrupt boundaries are separate controls, because
   the engines count different work and may stop at different
   points (`README.md:129-131`):
   - bounded work follows the ordered prefix rule of
     `src/runner/execution.rs:547-600`. The legacy effects at budget
     N are a prefix of the candidate's at N, which are a prefix of
     the legacy effects at 64N; when the legacy run at N completes,
     the candidate's run equals it. Halt diagnostics are checked;
   - a deterministic interrupt ends in terminal cancellation, with
     no effect replayed or repeated.
6. Out of scope: indexed numeric receivers, a local initialized by a
   conditional, held iterator adapters, qualified `Vec` calls and
   tokens, and bytes. Every unsupported form keeps today's route. A
   built-in automatic file run falls back to the legacy VM only after
   an eligible refusal before any effect, and other contexts keep
   their own refusal policies (0421's Decision 1,
   `src/runner/execution/refusal.rs:18-81`). The record removes no
   capability; any proposed loss returns to the user.
7. Identities and gate. The map predicts which identities change,
   expected all four, and the candidate reproduces them
   independently. The gate passes its committed rules, including
   `base_per_mille_v1`, and the Results disclose every row with
   `ordinary_pass_all=false`. Each per-record W or T difference is
   attributed by phase and function from retained profiles before
   hand-off. Loader work that the relocation phase or matched
   dispatch profiles attribute with zero residual is reported, not a
   stop. A native setup difference from a moved inlining boundary is
   reported, not a stop, when all four conditions of 0466's
   exception (seq 53808) hold: execution W and T deltas are zero at
   both sizes, with growth deltas zero and the native-off inner
   counts unchanged; the gate passes its committed rules; the
   function attribution reconciles with zero residual; and the call
   counts of the operations involved match by caller. Any other
   executed difference on a scored route stops the record. The
   fixed-route recipe does not change.
8. Hosts. Nano builds, gates, runs the corpus and runs one complete
   final, the record's only final. The record takes no timing. The
   docs successor runs before publication.
9. The Results place the next record. Codex's view proposes indexed
   numeric receivers next, then held iterator adapters and the shared
   `Vec` path and token work as separate cuts.

## Controls

1. Map. Before any edit, Codex writes, on 914484a2:
   - the change surface, file by file, with the lines each change
     may touch;
   - the proof's grammar: each accepted and refused conditional form,
     with the HIR node and the line that decides it, and the walk's
     budget;
   - the differential's cases, each with its forced legacy result on
     the base, its expected candidate route and the reason, and the
     boundary cases with their pass rules;
   - the predicted routes of the 51 core examples, the predicted
     identity changes, the naming delta, the Miri pins and the test
     count changes.

   Both reviewers accept it, and the Results cite its hash.
2. Differential. At ample work, every case gives the forced legacy
   result on the candidate's automatic route in both native requests.
   Each positive has a single execution selection, each negative
   keeps its base refusal and route, and the execution control keeps
   its route and output. The budget and interrupt cases pass Decision
   5's boundary rules. A lost success, a repeated effect, a changed
   result, an unexplained diagnostic change or an unintended route
   stops the record.
3. Scope. Product changes stay within the map's change surface. Of
   the 51 core examples, 50 keep their engine, stdout and exit in
   both native requests, and `method-conditional-max` moves to
   execution with the same stdout and exit. The corpus passes its 118
   programs in each mode. The defined dynamic symbols of the engine
   image and the installed client equal 914484a2's, or the map
   predicts each change.
4. Exclusions. No file under `plans/` changes except this record's
   two documents. `ci/hygiene.py` passes on the candidate and with
   `--revision 914484a2`.
5. Final. One complete final on nano passes, the record's only
   final. Its export identity checks and gate rows are cited in the
   Results.
