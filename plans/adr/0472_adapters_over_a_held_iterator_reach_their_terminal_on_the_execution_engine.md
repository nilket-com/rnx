# ADR 0472: Adapters over a held iterator reach their terminal on the execution engine

Status: Proposed

Base: published a7930a89 (ADR 0471).

## Problem

1. ADRs 0470 and 0471 took the first two cuts of row 4 of the legacy
   VM's retirement. 0471's Decision 9 placed the next cut, held
   iterator adapters. After 0471, 46 of the 51 core examples select
   the legacy VM in each native request, and four of them belong to
   row 4. This record takes `qualified-iterator-source`, one line in
   its file:

   ```
   pub fn main(_) {let v=[1,2,3]; let n=v.iter();
   n.take(2).collect::<Vec>().len()}
   ```

   It prints 2 through the legacy VM with the first refusal `Method`
   in both requests (Codex's row 4 view, `REPORT.md` 41d37c3a).
2. The outer `len` lowers its target first
   (`rune/crates/rune/src/execution/lower.rs:3351-3353`), and the
   call site tries `chain_site` before ordinary method dispatch
   (lines 2754-2755). In
   `rune/crates/rune/src/execution/lower/iter_terminals.rs`,
   `terminal_site` (lines 311-359) asks for a direct chain first.
   `chain_into` (lines 184-241) peels `take` and then finds a
   variable, which is no direct source. The held check after it
   needs the terminal's own target to be a variable or a group, but
   here that target is the call `n.take(2)`. So no site matches.
   The text lowering finds no split origin either
   (`rune/crates/rune/src/execution/lower/text_methods.rs:173-190`)
   and refuses `Method`, and a built-in file run selects the legacy
   VM. The `held-iter` case of `tests/routing_paths.rs` (lines
   1683-1688) pins that refusal.
3. The pieces already run on execution: the direct
   `v.iter().take(2).collect::<Vec>().len()` and the held
   `n.collect::<Vec>().len()` print 2 and 3. `held_source` (lines
   1438-1489) proves a held local from its initializer and every
   write. `Site::Terminal` passes only the terminal's target, and
   `call_terminal` (lines 1271-1303) rebuilds the chain from it, as
   a direct chain or as a held source with no adapters (lines
   1279-1282), so a site match alone would drop every adapter.
   `chain_setup` reads the binding into a fresh slot and then
   evaluates each adapter's operands in source order.
4. A held iterator is a cursor, not a recipe. After `n.next()`,
   `n.take(1)` yields the second element; replaying the initializer
   would yield the first. A terminal must consume the cursor that
   the binding holds, once, and leave the binding as the legacy VM
   leaves it.
5. A cursor can also be moved, for example when an alias of it is
   passed to `drop`. The bare held terminal reads the cursor before
   collecting into a `Vec`, a tuple or an object (line 1654). The
   legacy VM instead asks the chain for a size hint first, and which
   cursors that hint reads depends on the adapters: `take(0)` stops
   at itself, `filter_map` gives the default hint without reading,
   `flat_map` forwards and `chain` reads its left side, then its
   right (`rune/crates/rune/src/modules/iter.rs:2555`, `79-83`,
   `221`, `2337` and `2051`). Codex probed this on 0471's installed
   export (fa3a17e6), whose product source equals a7930a89's. With
   `n` moved through an alias, `n.take(0).collect::<Vec>()` gives
   `[]` and `n.take(0).chain([9]).collect::<Vec>()` gives `[9]`,
   while `n.take(1)` fails `Cannot read` and a `filter_map` fails
   `Cannot write`. Collecting a `String` reads no hint. Neither
   the bare held read nor no read gives these results. A direct
   chain whose `chain` operand was moved already differs today: it
   gives `[1]` on execution where the legacy VM fails to read.
6. `rev` needs a source the legacy VM iterates from the back. The
   setup checks `reversible_source` (lines 548-581) only when
   adapters sit below the `rev` (line 706), so an innermost `rev`
   over a held source would not be refused there.
7. `iter_terminals.rs` is an RE identity input
   (`tools/identity/inputs.tsv:372`), so changing it changes all
   four source identities.

## Decision

1. A terminal call proves its chain when all of these hold:
   - the terminal is a consumer (`count`, `collect`, `sum`,
     `product`) or a closure consumer (`fold`, `reduce`, `find`,
     `any`, `all`) that a direct chain with the same adapters
     admits, with the terminal's own arity, and with a specialization
     the terminal supports: `i64`, `u64` or `f64` for `sum` and
     `product`, and `Vec`, `Tuple`, `Object` or `String` for
     `collect`. A wrong arity or another specialization, such as
     `count::<i64>()`, gives no proof, so the existing path decides
     the first refusal, `Arity` for some forms and `Method` for
     others;
   - its target, under groups, is one or more adapters that a direct
     chain accepts, `skip`, `take`, `map`, `filter`, `filter_map`,
     `flat_map`, `enumerate` and `chain`, none of them a script
     method, and no `rev` at any position;
   - below the adapters, under groups, is a local that `held_source`
     proves without a text pipeline: a local whose initializer and
     every write are `iter()` on a receiver or a two-argument
     `std::iter::range`, directly or through other such locals.

   Anything else keeps today's path: `rev`, `next`, a `for` loop, a
   held text source, a parameter, a field, a capture, a call's
   result, or an unknown form. The proof reads HIR only, under the
   existing depth and fuel bounds, and reaching a bound gives no
   proof.
2. The proof runs at terminal sites only, after the direct chain
   and the bare held check miss. It does not change `chain`,
   `chain_into` or `adapted`, which also feed `for` loops, `next`
   and the text pipelines. The site carries the proven chain, or
   names a held-adapted form whose rebuild is bounded, and
   `call_terminal` lowers that chain; the bare held and direct sites
   keep their rebuild. A proven chain lowers through `chain_proof`,
   `chain_setup` and `terminal_body` with a held source and its
   adapters, so the provider transaction and later refusals keep
   their order.
3. Evaluation order and effects don't change. The binding is read
   once, then each adapter's operands in source order, then the
   terminal's arguments; closures run lazily, element by element, as
   the legacy VM runs them. The terminal consumes the cursor the
   binding holds, never its initializer. After the terminal, a read
   of the binding or of an alias of it gives the legacy VM's value or
   error, including a cursor that an earlier `next` advanced.

   At the newly admitted sites, a collection into a `Vec`, a tuple or
   an object reads exactly the cursors that the legacy size hint
   reads for the admitted adapters, in its order, so a cursor moved
   before or during setup, held or supplied by a `chain` operand,
   fails or succeeds as on the legacy VM. A `String` keeps its
   character path and reads no hint. The bare held and direct sites
   keep their lowering; the direct `chain` difference of Problem 5
   is recorded for a later record, neither inherited nor changed.
4. Results are the legacy VM's. With ample work, for every program
   the differential covers, the candidate's automatic selection gives
   the forced legacy run's exit, exact output, effects in order and
   located diagnostics, in both native requests.
   `qualified-iterator-source` moves to execution and still prints 2.
   The other row 4 examples and the other core examples keep their
   engine, output and exit, so 45 select the legacy VM in each
   request.
5. Tests. As in 0471, the deciding test is a live file differential
   at ample work in `tests/routing_paths.rs`, comparing forced legacy
   with the candidate's automatic selection in both native requests:
   - positives, each with a single debug selection of execution:
     every adapter over a held `iter()` and a held range; every
     admitted terminal; two or more adapters; a held local
     reassigned to another iterator; a cursor advanced by `next`
     before the adapters, then read through the terminal, an alias
     and the binding, which gives `[2]`, `Some(3)` and `None`; a
     binding reassigned inside the `take` argument, which gives
     `[1]`, `Some(2)` and `Some(7)` with the same reads; a cursor
     moved through an alias under `take(0)`, `take(1)`, `filter_map`
     and either side of `chain`, collected into each collection; a
     `chain` operand moved during a later operand, which fails
     `Cannot read` before yielding; a case whose source, adapter
     argument and closure print s, a and c in the legacy order; a
     closure that panics; and a bad `take` argument;
   - negatives, frozen at their base refusal and route: an innermost
     and an outer `rev`, `next`, a `for` loop over the adapters, a
     held text source, a parameter, a field, a capture, a local
     reassigned to something other than an iterator, a script method
     that shadows an adapter or the terminal, an unsupported
     specialization such as `count::<i64>()`, wrong terminal arities
     that refuse `Arity` today, such as `count(1)` and
     `collect::<Vec>(1)`, and ones that refuse `Method`, such as
     `sum::<i64>(1)`, `reduce()` and `fold(0)`, `any(1)` and
     `chain([8].iter())`;
   - unchanged execution controls: the direct chain and the bare
     held terminal of Problem 3, which keep their route and output;
   - a missing or substituted provider, at the frontend.

   The `held-iter` case at lines 1683-1688 of `routing_paths.rs`
   moves to the positives. The map lists every other pinned test or
   gap-hunt fixture whose route the proof changes, and each moves
   with a reason. Where an admitted site now reaches an operand or a
   callback, a changed first refusal is allowed only if the map
   lists it and the legacy route and result stay the same, as in
   0471. One such case is a callback of the wrong arity on a
   terminal of the right one, `fold(0,|x|x)`
   (`rune/crates/rune/src/function/iter_terminal.rs:474-500`), which
   may move from `Method` to `Arity` as on the direct chain, with
   the legacy selection and exact diagnostics. Budget and interrupt
   boundaries follow 0470's Decision 5.
6. Out of scope: held text sources, `next` and `rev` over a held
   source, sources other than `iter()` and ranges, adapters stored
   in a local and then consumed (`let t=n.take(2); t.count()`), the
   qualified `Vec` path and token work, and bytes. Every unsupported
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
9. The Results place the next record. Codex's view proposes the
   qualified `Vec` path and token work next.

## Controls

1. Map. Before any edit, Codex writes, on a7930a89:
   - the change surface, file by file, with the lines each change
     may touch;
   - the proof's grammar: each accepted and refused form, with the
     HIR node and the line that decides it, and the bounds;
   - how the legacy VM consumes and leaves a held cursor under each
     admitted adapter and terminal, and which cursors its size hint
     reads for each admitted adapter and collection, with the base
     results that show it;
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
   keeps its base refusal and route, and the execution controls keep
   their route and output. The budget and interrupt cases pass the
   boundary rules of 0470's Decision 5. A lost success, a repeated
   effect, a changed result, an unexplained diagnostic change or an
   unintended route stops the record.
3. Scope. Product changes stay within the map's change surface. Of
   the 51 core examples, 50 keep their engine, stdout and exit in
   both native requests, and `qualified-iterator-source` moves to
   execution with the same stdout and exit. The corpus passes its 118
   programs in each mode. The defined dynamic symbols of the engine
   image and the installed client equal a7930a89's, or the map
   predicts each change.
4. Exclusions. No file under `plans/` changes except this record's
   two documents. `ci/hygiene.py` passes on the candidate and with
   `--revision a7930a89`.
5. Final. One complete final on nano passes, the record's only
   final. Its export identity checks and gate rows are cited in the
   Results.
