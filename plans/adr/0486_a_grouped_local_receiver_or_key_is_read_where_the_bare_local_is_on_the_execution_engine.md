# ADR 0486: A grouped local receiver or key is read where the bare local is on the execution engine

Status: Proposed

Base: published 4d5d664c (ADR 0485).

## Problem

1. On published 4d5d664c, programs that already run on the execution
   engine give a different result from the legacy VM when a local
   wrapped in parentheses is the receiver of an index, the receiver of
   an assignment's target or the key of an indexed assignment, and an
   operand evaluated after it rebinds that local. The legacy VM reads
   such a local when the read or store executes, after its key and
   value, whether or not it is grouped. The execution engine does so for
   the bare local only: `assignment_operand` in
   `rune/crates/rune/src/execution/lower.rs`, which lowers the receiver
   of an index read and the receiver and key of an assignment's target,
   defers a bare `Variable`, and every other expression, a `Group` of
   the same local included, materializes in source order, before the
   operands that follow it. With `let x=[1,1];let y=x;`,
   `(x)[0]={x=[2,2];99};(x,y)` gives `([99, 2], [1, 1])` on the legacy
   VM and `([2, 2], [99, 1])` on execution, in both native requests,
   while the bare `x[0]=...` gives the legacy result on both.
2. Codex's review of a withdrawn draft of this number (seq 56196) found
   the case with the forced legacy oracle, `legacy_file_oracle_stock`.
   Claude's probes with the same oracle on a development build of
   4d5d664c's code (seq 56199) and Codex's and Gemini's reviews of the
   first draft of this plan (seq 56218 and 56221) found it in each of
   these, in both requests, and found every ungrouped form giving the
   legacy result:
   - indexed assignment with the value rebinding the local,
     `(x)[0]={x=[2,2];99}`, doubly grouped `((x))[0]`, compound
     `(x)[0]+={x=[2,2];5}`, and a key that rebinds it,
     `(x)[{x=[3,3];1}]=99`;
   - field assignment `(o).a={o=#{a:2};9}` and compound `(o).a+=...`,
     tuple index assignment `(t).0={t=(2,2);9}`, the same on a script
     struct and a tuple struct, such as `(s).a={s=S{a:2};9}` and
     `(s).0={s=S(2);9}`, and object index assignment
     `(o)["a"]={o=#{a:2};9}`;
   - the index read `(x)[{x=[7,8];1}]`, which gives 8 on the legacy VM
     and 2 on execution;
   - a grouped key: `let x=[1,2];let k=0;x[(k)]={k=1;9};x` gives
     `[1, 9]` on the legacy VM and `[9, 2]` on execution, and
     `(x)[(k)]+={x=[7,8];k=1;99}` after `let y=x` gives
     `([7, 107], [1, 2])` and `([7, 8], [100, 2])`, so a repair of the
     receiver alone would still be wrong; on a packed `std::num::Array`,
     `x[(k)]={k=1;9};x[0]` gives 1 and 9;
   - simple object index assignment, which inserts a missing key:
     `let x=#{a:1};(x)["b"]={x=#{c:2};99};x` gives `{"b": 99, "c": 2}`
     on the legacy VM and `{"c": 2}` on execution.

   Grouped method receivers, such as `(x).push({x=[2];99})`, field and
   tuple reads before an operand that rebinds, binary operators, a
   computed receiver such as `(x)[0][0]=...`, the compound object form,
   which fails with the legacy error for a missing key, and the
   byte-string forms that already run, `(x)[0]` and `(x)[0]=122` on
   `let x=b"abc"`, already give the legacy result. Groups count toward
   the lowering's depth limit: `(...(x)...)[0]` selects execution with
   126 groups and the legacy VM with the refusal `DepthLimit` with 127.
3. The probes that Claude cited in the Results of 0484 and 0485 as run
   against forced legacy were not: the option `--engine=legacy` placed
   after the file is an argument to the script and selects nothing, so
   for each program that selected execution they compared the candidate
   with a second run of itself. The differentials of both records ran
   the forced legacy oracle and are unaffected; rerun with the oracle on
   4d5d664c's code, the 46 of 0484's probes that Claude kept and all 27
   of 0485's give the legacy result in both requests, apart from the
   execution engine's debug line `rnx: result=Unit`, which two of them
   print with `--debug-engine` (seq 56199).
4. The first complete final of this record, on the signed cdac7e26,
   failed one check: the live cache control in
   `tools/column/memory_live.py`, a stage of the final's controls, which
   0469's Decision 9 last changed. Inside its own scope under a 5 GiB
   `memory.high`, the fixture holds 768 MiB of private anonymous memory,
   requires raw headroom of at least 4 GiB, writes and syncs one 512 MiB
   file, and then requires raw headroom below 4 GiB with raw headroom
   plus clean cache at or above it. Before the write, raw headroom was
   4,337.863 MiB. After it, only 232.086 MiB of clean cache stayed
   charged to the scope, leaving raw headroom of 4,099.625 MiB, 3.625
   MiB above the line, so the fixture refused its precondition before
   scoring, as it must. Codex's and Gemini's diagnoses (seq 56297 and
   56304) found the same boot and kernel as 0469's failure and no
   evidence of a limit hit, a kill or proactive reclaim. At the host's
   07:00 CST snapshot, 48.4 GiB was available but only 5.7 GiB was free,
   and its averages over 07:00 to 07:10 show background and direct
   reclaim scanning. Between the fixture's own samples, at 07:03:03 to
   07:03:04, its parent slice lost 1,391.6 MiB of file cache. The loss
   is consistent with ordinary reclaim of single-use clean pages. With
   768 MiB of anonymous memory the fixture needs about half of its file
   to stay resident, a margin that ordinary reclaim during a final can
   take.

## Decision

1. On the execution engine, a local wrapped in any number of parentheses
   is read at the same point as the bare local wherever the bare local's
   read is deferred: as the receiver of an index read, as the receiver
   of the target of an indexed, field, tuple index or object index
   assignment, and as the key of an indexed assignment, compound forms
   included, on vectors, objects, tuples, script structs, tuple structs
   and packed arrays alike. Every program that already runs on execution
   then gives the legacy VM's result for these forms. Peeling the groups
   keeps the depth limit: a form refused with `DepthLimit` today stays
   refused. Nothing is newly admitted and no route changes; byte strings
   keep 0476 to 0485's analysis and routes. No opcode is added, and each
   new private encoding or error detail is disclosed in the Results.
2. Nothing else changes. Ungrouped forms, method receivers, grouped
   reads that are not deferred today, computed receivers and keys,
   ordinary operands and every other expression keep their lowering and
   order. The packed array's private receiver handling keeps its route,
   including its refusal of a bare receiver that an operand rebinds. No
   fixed selector changes.
3. Results are the legacy VM's. With ample work, for every runnable
   program the differential covers, the candidate's automatic selection
   gives the forced legacy run's exit, exact output on stdout and
   stderr, effects in order and located diagnostics, in both native
   requests. The differential covers at least:
   - each form of Decision 1, with one, two and three groups and
     ungrouped, on a vector, an object, a tuple, a script struct, a
     tuple struct and a packed array, with a grouped receiver alone, a
     grouped key alone and both, with the key, the value or both
     rebinding the receiver, the key or both, and with output in the key
     and the value showing their order;
   - the same forms without any rebinding; with a rebinding to a value
     of another type and a shorter vector, giving the legacy error at
     its location; a missing object key, which simple assignment by
     field and by index inserts and the compound and read forms report
     with the legacy error, each object observed field by field in a
     fixed order; and through a second name of a value moved by a `move`
     capture;
   - 126 and 127 groups around a receiver and around a key, the first
     selecting execution and the second keeping `DepthLimit`;
   - each form in a loop, a helper, a closure and an asynchronous
     function that already run on execution;
   - controls that already give the legacy result, each keeping its
     route, output and result: grouped method receivers, grouped field
     and tuple reads, computed receivers and keys, binary operators, and
     the grouped byte-string forms that already run, `(x)[0]` and
     `(x)[0]=v` on a proven byte local;
   - negatives that select the legacy VM, each keeping its route,
     refusal and output: the forms of Decision 1 on byte strings that
     are refused today, such as a receiver or key that an operand
     rebinds and compound assignment, a packed array receiver that an
     operand rebinds, and a form beside a construct that refuses on its
     own.

   Fuel halts follow 0470's Decision 5; interrupts follow 0476. The map
   predicts the route of each core example, all unchanged.
4. The differential adds its cases to `tests/routing_paths.rs`. Every
   test or fixture the map finds that pins today's execution result for
   these forms changes with a reason. Frozen fixtures and corpora do not
   change.
5. Tests. The deciding test is a live file differential at ample work in
   `tests/routing_paths.rs`, comparing forced legacy with the
   candidate's automatic selection in both native requests, with one
   debug selection of execution per positive and, per negative, the base
   route and refusal. Execution-only tests, on fixed and sliced
   execution, show that a deferred grouped receiver retains and releases
   what the bare receiver does, with no retained entry after every exit,
   error, fuel exhaustion and cancellation.
6. Identities and gate as in 0485's Decision 6, with the same screen
   before any gate run, including the client's entry choice, ordinary
   preparation and synchronous closure, and the same libc provision for
   native-on setup. Every setup difference is attributed afresh; no
   earlier record's difference is an allowance. Any other executed
   difference on a scored route stops the record. A test of compilation
   itself shows ordinary assignments and index reads, bare and grouped,
   and the scored workloads, allocating exactly as on 4d5d664c, or the
   map predicts and explains each difference in a grouped form. The
   debug frames of the recursive block lowering, of associated calls and
   of every recursive lowering function the change touches do not grow,
   every nested associated-call depth that succeeds on the base still
   succeeds, and both stack headroom tests pass before the suite.
7. Hosts. Nano builds, gates and runs the corpus. The record has two
   complete finals: the failed first final (Problem 4) and one complete
   final on the signed candidate with Decision 9's repair. The record
   takes no timing. The docs successor runs before publication.
8. The Results correct the sentences of 0484's and 0485's Results that
   point 3 of the Problem names, and place the next record: the result
   trees of the survey's cut (B), byte strings nested in a file's
   result, planned with Codex's and Gemini's reviews of the withdrawn
   draft.
9. The live cache fixture holds a fixed 928 MiB of private, touched
   anonymous memory in its clean phase in place of 768 MiB, and writes
   and syncs one 1 GiB file in place of 512 MiB, so that just over 96
   MiB of the file staying charged to its scope, less than a tenth of
   it, crosses the line before other charges. At full retention the
   clean phase charges about 1.91 GiB plus overhead. The file stays
   until the build exits, so the later 2.5 GiB refusal can carry its
   cache too, about 3.5 GiB plus overhead in all, under the scope's 5
   GiB `memory.high`. Every other rule of 0469's Decision 9 stands: raw
   headroom of at least 4 GiB under the scope's own `memory.high` before
   the write; after it, raw headroom below 4 GiB and raw headroom plus
   independently derived clean cache at or above it; one reading, scored
   once, for one worker; the observations kept; the anonymous memory
   released on every exit before the unchanged 2.5 GiB refusal; and an
   unmet precondition failing closed before scoring, with no retry,
   adaptive size, further write, or change to the scope, policy or
   scheduling. Only `tools/column/memory_live.py` and
   `tools/column/test_memory_resources.py` change for it, and their test
   count is unchanged.

## Controls

1. Map. Before any edit, Codex writes, on 4d5d664c:
   - the change surface, file by file, with the lines each change may
     touch; which functions the scored programs execute, by their labels
     in the retained profiles; and how the change leaves every body they
     execute unchanged, including the client's ordinary file entry and
     the function that chooses the entry;
   - every lowering site that defers a bare local's read, receivers and
     keys alike, the packed array's own receiver and key handling, which
     of them a grouped local misses today, the read and store order of
     each after the change, and how the depth limit is kept;
   - the legacy VM's behavior for each case of Decision 3, from the
     base, with each error's exact message and location and the exact
     bytes of stdout and stderr, and the base's execution result for
     each case that differs;
   - the differential's cases, each with its forced legacy result on the
     base, its expected candidate route and the reason, and the boundary
     cases with their pass rules;
   - every pinned test and fixture whose expected result changes,
     searching Rust tests and fixtures, `.rn` files and the programs
     that shell scripts, C tests and Python tools generate;
   - the compile-time allocation comparison of Decision 6 and its
     inputs;
   - the predicted routes of the 51 core examples, the predicted
     identity changes, the naming delta, the Miri pins and the test
     count changes.

   Both reviewers accept it, and the Results cite its hash.
2. Differential. At ample work, every runnable case gives the forced
   legacy result on the candidate's automatic route in both native
   requests. Each positive has a single execution selection, each
   control keeps its route, output and result, and each negative keeps
   its base route and refusal. The execution-only tests of Decision 5
   pass on fixed and sliced execution, and the budget and interrupt
   cases pass the boundary rules of Decision 3. A changed result outside
   Decision 1's forms, a repeated or lost effect, an unexplained
   diagnostic change, an unintended route, a double release or a
   retained store entry stops the record.
3. Scope. Product changes stay within the map's change surface, and
   Decision 9's repair within its two files. Every core example keeps
   its engine, stdout and exit in both native requests. The corpus
   passes its 118 programs in each mode. The defined dynamic symbols of
   the engine image and the installed client equal 4d5d664c's, or the
   map predicts each change.
4. Exclusions. No file under `plans/` changes except this record's two
   documents. `ci/hygiene.py` passes on the candidate and with
   `--revision 4d5d664c`.
5. Final. One complete final on nano passes on the signed candidate with
   Decision 9's repair, after the failed first final. Its export
   identity checks and gate rows are cited in the Results.
6. The fixture. Its tests replay the first final's readings, which
   refuse before scoring with 768 MiB and pass with 928 MiB, and plant
   128 MiB of retained clean cache, which passes, and none, which
   refuses before scoring, beside the existing boundary, credit,
   binding, worker count, score count and release cases. On nano, in one
   fresh service each, dropping the fixture's own file pages after the
   sync to leave 232 MiB, 128 MiB and none passes, passes and refuses
   before scoring on the repair, and the 232 MiB case refuses on the
   fixture of 4d5d664c. Each case records the clean cache it actually
   retained beside its target, since the drop is advisory.
