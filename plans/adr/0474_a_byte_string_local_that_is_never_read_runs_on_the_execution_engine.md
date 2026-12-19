# ADR 0474: A byte string local that is never read runs on the execution engine

Status: Proposed

Base: published e5fdd132 (ADR 0473).

## Problem

1. ADR 0473 completed row 4 of the legacy VM's retirement. After it,
   42 of the 51 core examples select the legacy VM in each native
   request. Row 5 is bytes and byte APIs. Codex's read-only view of
   row 5 on e5fdd132 (`REPORT.md` 7694a600, its `SHA256SUMS`
   e9b519ab) ran the 51 examples as built-in files in both native
   requests and found six byte cases, each refused for a different
   reason:

   | Example | First refusal | Reason |
   |---|---|---|
   | `byte-unused-local` | ByteStr | the local is never read |
   | `byte-discarded-clone` | ByteStr | a statement `clone` |
   | `bytes-into-held-clone` | Method | a `clone` bound to a local |
   | `byte-return-checked-use` | ByteStr | a chained `len` on a return |
   | `byte-push-alias` | ByteStr | the local pushed into itself |
   | `byte-partial-match` | ByteStr | a match arm returns the local |

   Each needs different evidence, so row 5 is split. This record
   takes the first.
2. ADR 0362 let a byte-string literal bound to a local run on the
   execution engine only when the compiler proves the local is read
   at least once and every read is approved; its Decision 2 kept a
   binding never read refused. Later records widened the approved
   reads. `eligible_byte_bindings`
   (`rune/crates/rune/src/execution/lower/literal_bytes.rs:33-117`)
   walks the block once, collects the variables with an approved
   read and removes those with any forbidden use. A binding with no
   use at all is in neither set, so `bind_local_bytes` (139-182)
   finds it ineligible and the initializer refuses `ByteStr`.
3. `byte-unused-local` is a main file and a helper module:

   ```
   mod helper;pub fn main(args){println!("once");helper::value()}
   pub fn value(){let x=b"abc";42}
   ```

   It prints `once` and `42` through the legacy VM with the first
   refusal `ByteStr` in both requests.
4. That shape is the refused module of five tests: the module
   fallback test at lines 203-249 of `tests/routing_paths.rs`, the
   disappearing-helper test at 324-354 of `src/program.rs`, the
   evidence test at 174-202 of `tests/installed_file.rs`, the probe
   macro and effect test at 525-543 of `src/runner/execution.rs`,
   and the census module-tree fixture
   `tools/verify/fixtures/census/module-tree/refused-leaf.rn`, pinned
   at lines 79-83 of `src/verification/census/module_trees.rs`. A
   wildcard binding, `let _=b"abc";`, takes the ordinary initializer
   path and refuses `ByteStr`
   (`rune/crates/rune/src/execution/lower.rs:1945`).

## Decision

1. A byte-string literal bound by `let` to a named local that has no
   use in its block runs on the execution engine, in the contexts
   where a bound byte local with approved reads runs today. It
   materializes and is charged as such a local is, keeps its slot
   until its scope ends and is released on every exit that ADR 0362
   lists. This supersedes ADR 0362's Decision 2 only for a direct
   literal that is never read: a converted `String` keeps the read
   requirement, and a local with any forbidden use stays refused.
   The proof stays keyed by variable and linear in the block; a
   local missing from the eligible set is not taken to be unused.
   The map states whether generic and asynchronous bodies inside
   those contexts take part, and the tests pin it.
2. Nothing else moves. The wildcard binding, the other five row 5
   cases, constants, patterns, sessions and the host keep their
   route and refusal. No opcode is added, and no fixed selector
   changes.
3. Results are the legacy VM's. With ample work, for every program
   the differential covers, the candidate's automatic selection gives
   the forced legacy run's exit, exact output, effects in order and
   located diagnostics, in both native requests. The differential
   covers at least:
   - the example, from a helper module and in the main file;
   - empty, NUL, high-byte and long literals, and two unused locals
     in one block;
   - shadowing, loop re-entry, early return, `?` and a run-time
     error after the binding;
   - negatives, each keeping its base route, located refusal and
     output, with the fallback before any effect: a wildcard binding,
     and a local whose only use is forbidden: an alias, a return, an
     aggregate, a reassignment, a call argument, a closure or async
     capture and an indirect call;
   - mixed cases, an unused local beside a forbidden one, in both
     orders. Where the unused local comes first, the base refuses at
     it and the candidate at the forbidden one, as in
     `let a=b"a"; let b=b"b"; let alias=b; 42`. The map pins both
     first refusals, span and kind; only that refusal at the
     still-forbidden binding may replace the base's, and the route,
     output and fallback before any effect stay the same.

   Fuel halts and interrupts follow 0470's Decision 5.
   `byte-unused-local` moves to execution with the same stdout and
   exit, so 41 select the legacy VM in each request.
4. The five consumers of Problem 4 keep a refused module. Each moves
   to a shape that still refuses, such as the wildcard binding, with
   its assertions intact, and where it checks routes it also shows
   the named shape on execution. The census fixture's source and
   digest stay as a success with its retained sources, and a
   separately pinned refused leaf takes its place. Any change to a
   case count or path is listed in the map.
5. Tests. As in 0473, the deciding test is a live file differential
   at ample work in `tests/routing_paths.rs`, comparing forced legacy
   with the candidate's automatic selection in both native requests,
   with one debug selection of execution per positive and, per
   negative, the base route and, except in the mixed cases of
   Decision 3, the base refusal. Forced legacy cannot supply the
   store's observations, so execution-only tests, on fixed and
   sliced execution, show each unused local's charge while alive and
   zero retained entries and bytes after every exit of Decision 1.
   Where two unused locals charge B bytes together and the store has
   room for both entries, a byte limit of B-1 fails at the second
   binding with `StoreCapacity` before any later effect, and limits
   of B and B+1 succeed. Budget and interrupt boundaries follow
   0470's Decision 5.
6. Identities and gate as in 0473's Decision 6, with two provisions
   written in:
   - before any gate run, the screen of 0473's map supplement: every
     profiled ELF body of the candidate's exports matches the base's
     instruction bytes, masking only verified external branch and
     RIP-relative displacements and, in `launch_bundle`, the four
     engine-size immediates when each equals its side's engine size.
     A changed body stops the record before the gate;
   - native-on setup T that lies wholly in libc string and memory
     routines is attributed as layout, under the conditions of 0473's
     ruling: W, execution W and T, growth and the native-off inner
     counts unchanged, the screen passed, calls equal by caller,
     nothing unattributed and every band passed on its committed
     limits.

   Any other executed difference on a scored route stops the record.
7. Hosts. Nano builds, gates, runs the corpus and runs one complete
   final, the record's only final. The record takes no timing. The
   docs successor runs before publication.
8. The Results place the next record.

## Controls

1. Map. Before any edit, Codex writes, on e5fdd132:
   - the change surface, file by file, with the lines each change
     may touch, and which of them the scored programs execute;
   - how an unused local becomes eligible, and why no local with a
     forbidden use, a conversion or a wildcard can;
   - the contexts of Decision 1, generic and asynchronous bodies
     included;
   - the legacy VM's behavior for each case of Decision 3, from the
     base, and both first refusals of each mixed case;
   - the charges and releases the execution-only tests of Decision 5
     expect, from today's rule for bound byte locals;
   - the differential's cases, each with its forced legacy result on
     the base, its expected candidate route and the reason, and the
     boundary cases with their pass rules;
   - each consumer of Problem 4 and its planned change;
   - the predicted routes of the 51 core examples, the predicted
     identity changes, the naming delta, the Miri pins and the test
     count changes.

   Both reviewers accept it, and the Results cite its hash.
2. Differential. At ample work, every case gives the forced legacy
   result on the candidate's automatic route in both native requests.
   Each positive has a single execution selection and each negative
   keeps its base route and, except in the mixed cases of Decision 3,
   its base refusal. The execution-only tests of Decision 5 pass on
   fixed and sliced execution, and the budget and interrupt cases
   pass the boundary rules of 0470's Decision 5. A lost success, a
   repeated effect, a changed result, an unexplained diagnostic
   change, an unintended route or a retained store entry stops the
   record.
3. Scope. Product changes stay within the map's change surface. Of
   the 51 core examples, 50 keep their engine, stdout and exit in
   both native requests, and `byte-unused-local` moves to execution
   with the same stdout and exit. The corpus passes its 118 programs
   in each mode. The defined dynamic symbols of the engine image and
   the installed client equal e5fdd132's, or the map predicts each
   change.
4. Exclusions. No file under `plans/` changes except this record's
   two documents. `ci/hygiene.py` passes on the candidate and with
   `--revision e5fdd132`.
5. Final. One complete final on nano passes, the record's only
   final. Its export identity checks and gate rows are cited in the
   Results.
