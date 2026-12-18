# ADR 0464: Column preparation checks its entry without a VM

Status: Proposed

Base: published b4ef5a63 (ADR 0463).

## Problem

1. 0463's Results placed this record second in the retirement of
   the legacy VM. Eight product sites still construct that VM.
   Column preparation is the smallest: it builds one only to check
   the entry function and its argument count, and never runs it.
2. `compile` in `src/column/prepare.rs:77-107` builds the unit and
   runtime, then constructs `Vm::new` and calls `execute` with one,
   two or three dummy `i64` arguments. It passes the bare hash
   `Hash::type_hash([entry])`, drops the execution without resuming
   it, and maps any error to `Cause::Stock`.
   `execute` (`rune/crates/rune/src/runtime/vm.rs:450-459`) does
   two things:
   - `set_entrypoint` (`vm.rs:582-615`) looks the hash up in the
     unit. A miss gives `MissingEntry` with the item when the name
     has one, otherwise `MissingEntryHash`. An entry that is not an
     offset function, such as a struct constructor, gives
     `MissingFunction`, whatever the count. An offset function with
     another argument count gives `BadArgumentCount`. Only on
     success does it set the instruction pointer and clear the stack
     and call frames.
   - It then pushes the arguments onto the stack, a fallible
     allocation inside the preparation's allocation limit
     (`prepare.rs:31-42`). The charge is released when the VM drops,
     before the execution frontend runs.
   A name carries its item and a bare hash does not
   (`rune/crates/rune-core/src/hash/to_type_hash.rs:49-64`), so a
   missing entry is `MissingEntry` by name and `MissingEntryHash` by
   hash. Column preparation, passing a hash, gets the second.
3. The lookup the check needs, `Unit::function`
   (`rune/crates/rune/src/runtime/unit.rs:246`), and the `UnitFn`
   it returns are private to the Rune crate. So rnx has no way to
   check an entry except through a VM.
4. The routing inventory records the site as
   `column-preparation-validation`, blocked, with the need "stock
   entry/arity validation without resuming or executing the
   function body" (`src/routing_inventory.rs:693-700`). Its
   constructor test allows `("src/column/prepare.rs", "compile")`
   (`routing_inventory.rs:929`), and `cross` writes the inventory as
   `R1B-INVENTORY.json` (`src/verification/mod.rs:71-75`). 0463's
   candidate wrote 20 rows (7 blocked, 12 with fallback, 1 direct),
   8 constructor sites and 5 file oracles.
5. Tests pin the outcomes only loosely. The root test
   `preparation_validates_arity_without_executing_body`
   (`src/column/tests.rs:339`) checks only that a wrong arity, a
   malformed name and a zero byte limit fail. The Polars adapter's
   `script_signature_errors_are_explicit_and_preparation_runs_no_body`
   (`adapters/polars/tests/column.rs:84`) checks that an absent entry
   and a wrong arity fail, without their text, which the adapter
   passes through as a string
   (`adapters/polars/src/column/script.rs:50-55`).
6. The other sites stay out of scope. The column scalar fallback
   (`src/column/scalar.rs`) runs rows on the legacy VM, the
   series' row 16. The HTTP function check
   (`src/server.rs:199-218`) uses `Vm::lookup_function_by_hash`
   (`vm.rs:2250`), which also accepts constructors and context
   handlers, and is row 3.
7. `runtime/unit.rs`, `runtime/vm.rs` and `src/column/prepare.rs`
   are RE identity inputs (`tools/identity/inputs.tsv:647`, `:659`
   and `:690`). Editing them changes all four identities.

## Decision

1. Rune checks an entry without a VM. The unit gains one internal
   resolver from an entry name and an argument count to the
   entry's offset, with exactly the outcomes of Problem 2:
   `MissingEntry` or `MissingEntryHash` on a miss, `MissingFunction`
   for a non-offset entry, `BadArgumentCount` with the actual and
   expected counts. It converts the name to an item only on a
   miss, so an allocation failure there stays an error.
   - `set_entrypoint` uses it, and keeps setting the instruction
     pointer and clearing the stack and frames on success only. Its
     five callers do not change.
   - A documented public method of `Unit` takes a hash and a count
     and returns `Result<(), VmError>`, with the resolver's error for
     that hash. It does not expose offsets, `UnitFn` or a constructor
     of `VmErrorKind`.
   - Names and placement are the implementer's.
2. Column preparation calls that method instead of `Vm::new` and
   `execute`, and no longer imports `Vm`. Everything else keeps its
   order: unit, runtime, the check, the execution frontend,
   `PreparedColumn`, and the `Scalar::Stock` fallback. An error
   stays `Cause::Stock` carrying the same `VmError` kind and
   payload, with `row: None`, `remaining_work: 0` and the same
   text.
3. The routing inventory drops `column-preparation-validation`
   and the allowed constructor of `compile` in
   `src/column/prepare.rs`. A positive wiring check requires
   `compile` to call the unit's method. Every other row,
   constructor site and file oracle is unchanged: 19 rows (6
   blocked, 12 with fallback, 1 direct), 7 constructor sites and 5
   file oracles.
4. Allocation limits stay real. The only allocations preparation
   stops making are the VM and its dummy argument push, whose
   charge was released when the VM dropped, before the execution
   frontend ran. All other limit accounting is unchanged, so no
   limit loses a success.
   - A fixed sweep of byte limits runs on base and candidate: zero,
     the default, and each boundary the map finds with its
     neighbors, for every arity and both scalar routes. At each, a
     base success is a candidate success with the same scalar,
     refusal and retained bytes.
   - A tested limit that newly succeeds is reported with its case.
     A tested limit that failed at the dummy push on the base and
     now fails later is reported with both causes.
5. Tests pin the outcomes exactly, each against its own frozen base
   surface.
   - In Rune, the internal resolver and `set_entrypoint` give, for
     every case of Control 1 by name and by hash, the kind and
     payload of base `execute` with the same argument. The public
     method gives those of base `execute` with the hash.
   - A successful `set_entrypoint` sets the instruction pointer to
     the offset the map froze, nonzero for at least one entry, and
     clears a seeded stack and frames. A failed one leaves a seeded
     nonzero instruction pointer, stack and frames as they were.
   - At the root, `Kernel::prepare` gives the map's result for each
     case it can reach: the `Cause`, its text, `row` and
     `remaining_work`, and for a valid entry the same scalar and
     refusal. The Polars adapter's test pins the strings it returns
     and its success observations.
   - Tests added to the Rune library raise the counts pinned in
     `rune/tools/xtask/manifests/native.json` by exactly the tests
     added in each configuration, as the map predicts.
6. No other route or site changes. `src/column/scalar.rs`,
   `src/server.rs` and the other constructor sites keep their VMs.
   Ordinary constant evaluation may still use a VM
   (`rune/crates/rune/src/compile/const_eval.rs:388`); "no VM"
   here means the entry check alone.
7. Identities and gate. All four identities change, and the
   candidate reproduces them independently. The gate passes with
   its ordinary bands. Each per-record difference in W or T is
   attributed by phase and function from retained profiles before
   hand-off. A difference that is executed work beyond
   `set_entrypoint` calling the shared resolver stops the record.
   The fixed-route recipe does not change.
8. Hosts. Nano builds, gates, runs the corpus and runs one complete
   final, the record's only final. The record takes no timing. The
   docs successor runs before publication.
9. The Results place the next record.

## Controls

1. Map. Before any edit, Codex writes, on b4ef5a63:
   - for each case, by name and by hash, the outcome of base
     `Vm::execute`, kind and payload: entries of one, two and three
     arguments, one whose body panics, and one with a calling
     convention other than an immediate function; too few and too
     many arguments; one absent target; an empty struct with zero
     and one argument; a tuple struct whose field count matches;
   - for at least one valid entry with a nonzero offset, the
     instruction pointer `execute` sets, read before resuming;
   - for each case column preparation can reach, an identifier with
     one to three inputs, the base result of `Kernel::prepare`
     (`Cause`, text, `row`, `remaining_work`, and for a valid entry
     the scalar and refusal) and of the Polars adapter (its returned
     strings and success observations);
   - the byte-limit sweep of Decision 4, with its boundaries;
   - the inventory's rows, constructor sites and file oracles;
   - every test that pins these outcomes, and its planned change;
   - the predicted identity changes, the naming delta, the Miri pins
     and the library test counts of
     `rune/tools/xtask/manifests/native.json`.

   Both reviewers accept it, and the Results cite its hash.
2. Rune. On the candidate, the resolver, `set_entrypoint` and the
   unit's method meet Decision 5.
3. Preparation. Every reachable case gives the map's result through
   `Kernel::prepare` and through the Polars adapter.
4. No VM. After constructing the unit and runtime, entry validation
   constructs no VM directly or transitively, pushes no arguments
   and executes no guest body, shown from its call chain as well as
   the inventory. Ordinary compilation, constant evaluation
   included, and the later scalar fallback are outside this check.
   The inventory equals the base's minus exactly the row and
   constructor of Decision 3, with the wiring check added.
5. Limits. The sweep of Decision 4 runs on base and candidate and
   meets it.
6. Scope. Product changes are confined to `runtime/unit.rs`,
   `runtime/vm.rs` and `src/column/prepare.rs`. Every other changed
   line is in a test, a test helper, a fixture,
   `src/routing_inventory.rs` or the counts of Decision 5. The 51
   core examples keep their engine, stdout and exit in both native
   requests. The corpus passes its 118 programs in each mode. The
   engine image's and the installed client's defined dynamic
   symbols equal b4ef5a63's.
7. Exclusions. No file under `plans/` changes except this record's
   two documents. `ci/hygiene.py` passes on the candidate and with
   `--revision b4ef5a63`.
8. Final. One complete final on nano passes, the record's only
   final. Its export identity checks and gate rows are cited in the
   Results.
