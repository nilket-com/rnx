# ADR 0471: Indexed number vectors receive shared number methods on the execution engine

Status: Proposed

Base: published b20333d8 (ADR 0470).

## Problem

1. ADR 0470 gave the first cut of row 4 of the legacy VM's
   retirement: a full conditional as the receiver of a shared number
   method. Its Decision 9 placed the next cut, indexed numeric
   receivers. After 0470, 47 of the 51 core examples select the
   legacy VM in each native request, and five of them belong to
   row 4. This record takes `method-indexed-partial-cmp`:

   ```
   pub fn main(_){let v=[1.0];v[0].partial_cmp(2.0)}
   ```

   It prints `Some(<::std::cmp::Ordering>)` through the legacy VM
   with the first refusal `Method` in both requests (Codex's row 4
   view, `REPORT.md` 41d37c3a).
2. `call_number_method`
   (`rune/crates/rune/src/execution/lower/number_methods.rs:221-273`)
   asks `number_receiver` (lines 50-169) for the receiver's type and,
   since 0470, `conditional_number_receiver` (lines 171-216) when
   that misses. Neither has a case for an index. `min`, `max` and
   `partial_cmp` have no dynamic ID, so the call refuses `Method`, as
   0470's Problem 2 describes. Line 49 of
   `rune/crates/rune/src/execution/frontend/number_method_tests.rs`
   and the `indexed` case of `tests/routing_paths.rs` (lines
   1678-1682) pin that refusal.
3. The local proof in `number_receiver` (lines 144-166) accepts a
   local when its initializer and every direct write to it keep one
   type. That is sound for numbers, which are copied. A `Vec` is
   shared by reference: an alias, a call, a method such as `push`, or
   a closure that captures it can change its elements without
   naming the local in a write. Closures and async blocks list their
   captures (`rune/crates/rune/src/hir/hir.rs:623`, `682`, `698` and
   `831`). Their bodies lower as separate functions but share the
   enclosing function's expression store
   (`rune/crates/rune/src/compile/compile.rs:305-306` and `462-537`),
   so a scan of that store sees their writes, while a walk of the
   enclosing body alone does not. A capture can also hand the vector
   to code that runs later.
4. An index that is not an integer can return something other than
   an element, for example a range. The index lowering
   (`rune/crates/rune/src/execution/lower.rs:2135-2160`) already runs
   on execution, with its own out-of-range and type errors.
5. `number_methods.rs` is an RE identity input
   (`tools/identity/inputs.tsv:375`), so changing it changes all four
   source identities.

## Decision

1. An index expression proves the receiver type of a shared number
   method when all of these hold:
   - the receiver, under zero or more groups, is HIR `Index` whose
     target is exactly the binding `v`, with no group or other
     wrapper, and whose index `number_receiver` proves to be `I64` or
     `U64`;
   - `v`'s initializer is a nonempty array literal (HIR `Vec`) whose
     elements `number_receiver` proves to be one kind `K`, which is
     `I64`, `U64` or `F64`;
   - in the shared expression store, every occurrence of `v` is the
     direct target of an `Index` whose index `number_receiver` proves
     to be `I64` or `U64`, read or written. Any other occurrence
     gives no proof: a bare read, an assignment to `v`, a call
     through it (`hir::Call::Var`, which need not have a `Variable`
     node), a call or method argument or receiver, a return, a
     template, a loop source, or any other index such as a range. A
     range read would copy, but this cut keeps it out;
   - `v` is in no capture list of a closure, closure call or async
     block, even when the body only reads `v[0]`;
   - every element write, plain `v[i] = e` or compound `v[i] op= e`,
     has an `e` that `number_receiver` proves to be `K`, and every
     compound write uses an operator the local proof accepts
     (`compound_arithmetic`).

   Anything else keeps today's path. The proof reads HIR only. Each
   proof attempt makes one scan of the expression store for `v`'s
   uses, apart from the scans `number_receiver` makes for locals
   (lines 144-166), and runs under the local proof's recursion depth.
   Separate call sites may prove the same vector again. Reaching a
   bound gives no proof.
2. The proof runs only after `number_receiver` and the conditional
   proof miss, at the same site and under the same conditions as
   0470's (lines 242-248): only shared names, and closed script names
   (`method_script.closed`) keep their path. It does not extend
   `number_receiver`, which also feeds arithmetic, locals, chains
   and `proven_number_method`. Turbofish and arity checks keep their
   order. A proven pair still needs `Pair::new` and
   `context.number_pair`.
3. Evaluation order and effects don't change. Through the existing
   index lowering (`rune/crates/rune/src/execution/lower.rs:735-743`
   and `2146-2157`), the local's slot is resolved, the index is
   evaluated once and the element is read; only then are the
   arguments evaluated and the call made. If the read fails, no
   argument runs. Both engines convert signed and unsigned indexes
   to `usize`: a negative index fails the integer conversion and an
   index past the end fails `OutOfRange`, each with the index
   expression's span. The differential decides that stderr matches.
4. Results are the legacy VM's. With ample work, for every program
   the differential covers, the candidate's automatic selection gives
   the forced legacy run's exit, exact output, effects in order and
   located diagnostics, in both native requests.
   `method-indexed-partial-cmp` moves to execution and still prints
   `Some(<::std::cmp::Ordering>)`. The other row 4 examples and the
   other core examples keep their engine, output and exit, so 46
   select the legacy VM in each request.
5. Tests. As in 0470, the deciding test is a live file differential
   at ample work in `tests/routing_paths.rs`, comparing forced legacy
   with the candidate's automatic selection in both native requests:
   - positives, each with a single debug selection of execution: all
     seven pairs on `i64`, `u64` and `f64` vectors; an index given
     by a literal and by a proven integer local; a type-keeping
     element write and a compound element write before the read; an
     index out of range, a negative index and an unsigned index;
     `Ordering` compared by value; a case whose index block,
     argument block and result print i, a and the result, each once
     and in that order; and an index past the end whose argument
     block prints, which must not print;
   - negatives, frozen at their base refusal and route: mixed
     element kinds, an empty vector, an element write of another
     kind, an assignment to the vector, the vector passed to a
     function, `push`, an alias, a call through the vector, a
     closure capture including a read-only one, an async block
     capture, a range index before an integer index, an unproven
     index, a shadowed binding, a parameter, a nested index, an
     object or tuple initializer, a turbofish, a wrong arity and a
     script method that shadows the name;
   - an unchanged execution control: a conditional receiver from
     0470, which keeps its route and output;
   - a missing or substituted provider, at the frontend.

   Line 49 of `number_method_tests.rs` moves to the admitted sources,
   and the `indexed` case at lines 1678-1682 of `routing_paths.rs`
   moves to the positives. The map lists every other pinned test or
   gap-hunt fixture whose route the proof changes, and each moves
   with a reason. The tests cover any change in error precedence
   where lowering now reaches an operand. Budget and interrupt
   boundaries follow 0470's Decision 5.
6. Out of scope: vectors built any other way (`Vec::new`, `collect`,
   a call's result), nested vectors, packed arrays, objects, tuples,
   read-only uses such as `len` or a `for` loop over the vector, held
   iterator adapters, qualified `Vec` calls and tokens, and bytes. A
   later record can admit known read-only uses. Every unsupported
   form keeps today's route and refusal policy (0421's Decision 1).
   The record removes no capability; any proposed loss returns to
   the user.
7. Identities and gate as in 0470's Decision 7: the map predicts
   which identities change, the candidate reproduces them, the gate
   passes its committed rules, and each per-record W or T difference
   is attributed by phase and function before hand-off, with the same
   loader and inlining provisions. Any other executed difference on a
   scored route stops the record.
8. Hosts. Nano builds, gates, runs the corpus and runs one complete
   final, the record's only final. The record takes no timing. The
   docs successor runs before publication.
9. The Results place the next record. Codex's view proposes held
   iterator adapters next, then the shared `Vec` path and token work.

## Controls

1. Map. Before any edit, Codex writes, on b20333d8:
   - the change surface, file by file, with the lines each change
     may touch;
   - the proof's grammar: each accepted and refused form, with the
     HIR node and the line that decides it, the index kinds the
     legacy VM accepts and the errors it gives for the others;
   - the differential's cases, each with its forced legacy result on
     the base, its expected candidate route and the reason, and the
     boundary cases with their pass rules;
   - every pinned test and fixture whose route changes;
   - the predicted routes of the 51 core examples, the predicted
     identity changes, the naming delta, the Miri pins and the test
     count changes.

   Both reviewers accept it, and the Results cite its hash.
2. Differential. At ample work, every case gives the forced legacy
   result on the candidate's automatic route in both native requests.
   Each positive has a single execution selection, each negative
   keeps its base refusal and route, and the execution control keeps
   its route and output. The budget and interrupt cases pass the
   boundary rules of 0470's Decision 5. A lost success, a repeated
   effect, a changed result, an unexplained diagnostic change or an
   unintended route stops the record.
3. Scope. Product changes stay within the map's change surface. Of
   the 51 core examples, 50 keep their engine, stdout and exit in
   both native requests, and `method-indexed-partial-cmp` moves to
   execution with the same stdout and exit. The corpus passes its 118
   programs in each mode. The defined dynamic symbols of the engine
   image and the installed client equal b20333d8's, or the map
   predicts each change.
4. Exclusions. No file under `plans/` changes except this record's
   two documents. `ci/hygiene.py` passes on the candidate and with
   `--revision b20333d8`.
5. Final. One complete final on nano passes, the record's only
   final. Its export identity checks and gate rows are cited in the
   Results.
