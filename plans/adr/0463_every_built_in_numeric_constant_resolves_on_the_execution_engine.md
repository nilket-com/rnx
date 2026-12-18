# ADR 0463: Every built-in numeric constant resolves on the execution engine

Status: Proposed

Base: published ae2a19fe (ADR 0462).

## Problem

1. This record opens the retirement of the legacy VM. Codex's
   read-only early view on ae2a19fe (`REPORT.md` 00250ed8, its
   `SHA256SUMS` b8a27d28) found that 50 of the 51 core examples of
   the 0424 classification still select the legacy VM in both
   native requests. Their first refusals fall in thirteen families,
   from generators and async values to byte strings and methods.
   Removing a fallback route first needs each family to run on the
   execution engine. `UnresolvedConstant`, the built-in numeric
   constants, is a small family with a single cause.
2. The default context registers 34 constants in `::std::i64`,
   `::std::u64`, `::std::f64` and `::std::f64::consts`. The
   execution engine admits ten of them: `i64::MIN`, `i64::MAX`,
   `u64::MAX`, `f64::EPSILON`, `f64::MIN`, `f64::MAX`,
   `f64::MIN_POSITIVE`, `f64::NAN`, `f64::INFINITY` and
   `f64::NEG_INFINITY`. It refuses the other 24: `u64::MIN`, the
   19 constants of `f64::consts`, and `f64::MIN_EXP`,
   `f64::MAX_EXP`, `f64::MIN_10_EXP` and `f64::MAX_10_EXP`
   (`constants.json`, from the installed runner of 0462's
   candidate, whose tree is the signed 613cd6df's).
   - A file that names one, in either native request, and a fresh
     `eval` succeed through the legacy VM, with
     `refusal=UnresolvedConstant` in the debug line.
   - An execution REPL refuses the input: "this constant
     expression is not available in an execution session".
   - Two of the 51 core examples select the legacy VM for this
     reason: `pub fn main(_){u64::MIN}` and
     `pub fn main(_){f64::consts::PI}`.
3. The cause is one table. Lowering resolves a script's own
   constants first and then calls `number_constant`
   (`rune/crates/rune/src/execution/lower.rs:1595-1611`). That
   function admits a hash only if `function::number::CONSTANTS`
   lists it and the context holds exactly that typed value, floats
   compared by bits
   (`rune/crates/rune/src/execution/lower/number_methods.rs:28-45`).
   `CONSTANTS` has the ten entries above
   (`rune/crates/rune/src/function/number.rs:417-474`).
   - The same function proves method receivers: `number_receiver`
     types a constant through it (`number_methods.rs:77-82`). On the
     base, `u64::MIN.max(0u64)` and `f64::MAX_EXP.max(1)` select the
     legacy VM with `refusal=Method`, while `u64::MAX.max(0u64)` and
     `i64::MAX.max(1)` run on the execution engine.
   - Three assertions pin the gap: the two refusals, for `u64::MIN`
     and `f64::consts::PI`, in
     `std_constants_are_certified_against_the_context`
     (`rune/crates/rune/src/execution/frontend/number_method_tests.rs:99-115`),
     and `constant(std_item("u64", "MIN")) == None` in
     `constants_are_the_rust_values` (`function/number.rs:653`).
   - A name the context does not register never reaches this check.
     Name resolution fails first, and the execution frontend
     refuses it with `FrontendDiagnostic`
     (`rune/crates/rune/src/hir/lowering2.rs:3344-3376`,
     `rune/crates/rune/src/execution/frontend.rs:1368-1387`).
4. The four exponent limits are `i32` in Rust
   (`rune/crates/rune/src/modules/f64.rs:239-278`); the context
   stores them as whatever value that registration produces.
5. Editing `function/number.rs`, an RE identity input
   (`tools/identity/inputs.tsv:441`), changes all four identities:
   RE files also feed the worker's (`tools/identity/inputs.rs:306-309`),
   and the helper's incorporates the engine's
   (`tools/build_identity.rs:219-225`). The test module
   `execution/frontend/number_method_tests.rs` is outside the
   manifest.

## Decision

1. `CONSTANTS` lists all 34 constants, each with the type and exact
   value the default context registers; floats are kept as bits.
   The map records each one's registered type and value, the
   exponent limits included, and the table follows the map.
2. Certification stays as it is, and the normal resolver does not
   change.
   - A name the context does not register is not admitted, and its
     frontend diagnostic is unchanged.
   - A resolved direct reference whose backing value is absent, or
     holds another type or value, is refused with
     `UnresolvedConstant`, as today.
   - No other constant is admitted: there is no general lookup of
     host constants.
3. A test enumerates the constants the default context registers
   under the four modules and requires them to equal the table's
   items, values and types. A constant added to those modules
   without a table entry fails it.
4. The pinned assertions move with the table.
   - `std_constants_are_certified_against_the_context` asserts that
     all 34 compile, and `constants_are_the_rust_values` that
     `u64::MIN` is `U64(0)`. Each keeps a negative for an item the
     table does not list.
   - The two refusals become genuine negatives in a test-only
     context that keeps a constant's metadata: its value absent;
     a signed zero at `u64::MIN`, the same number with the wrong
     type; and another bit pattern at an `f64` constant. Each is
     refused with `UnresolvedConstant`.
   - Names the context does not register, such as `u64::ABSENT` and
     `f64::consts::ABSENT`, keep their frontend diagnostic.
5. Routes. A route may change only through the admission of these
   constants, as a direct value or as a proven method receiver.
   - For each of the 34, a file in both native requests and a fresh
     `eval` select the execution engine, with the same stdout and
     exit as the legacy reference, and an execution REPL displays
     the value.
   - A method on each constant, such as `u64::MIN.max(0u64)` and
     `f64::MAX_EXP.max(1)`, gives the same value and exit as the
     legacy reference. No receiver is proven beyond the table.
   - In const items, patterns, macro arguments and const functions,
     every success on the base keeps its value and exit, whether or
     not it moves to the execution engine. For inputs that already
     fail, the map records the diagnostic before and after.
6. No other route changes. No fallback route, constructor or
   selector is removed, and `src/routing_inventory.rs` is
   unchanged.
7. Identities. All four identities change. The candidate reproduces
   them independently and shows them where each is exposed. The
   per-record gate rows equal their base in W and T, in every phase
   and in dispatch. The fixed-route recipe does not change.
8. Hosts. Nano builds, gates, runs the corpus and runs one complete
   final, the record's only final. The record takes no timing. The
   docs successor runs before publication.
9. Following records. The early view proposes the rest of the
   retirement as a series, each record with one deciding control.
   This record does not place the next one; its Results do.

## Controls

1. Map. Before any edit, Codex writes, on ae2a19fe:
   - each of the 34 constants with its module, registered type and
     value (bits for floats), and whether execution admits it;
   - each constant's route as a direct expression, as a method
     receiver, and in a const item, a pattern, a macro argument and
     a const function, in a file under both native requests, in a
     fresh `eval` and in an execution REPL, with value, exit and
     diagnostic;
   - every test, ledger, census, witness and fixture that pins the
     refusal or a route that this change moves, the three
     assertions of Problem 3 included, and its planned change;
   - the predicted identity changes, the naming delta and the Miri
     pins.

   Both reviewers accept it, and the Results cite its hash.
2. Table. On the candidate, the enumeration test of Decision 3
   passes, and the table's 34 entries equal the map's types and
   values, floats by bits.
3. Admission. All 34 compile on the execution engine in the default
   context. An unlisted hash returns `None` from `constant()`.
   Resolved direct references to unlisted items, or to listed items
   with absent, mistyped or changed backing values, give
   `UnresolvedConstant`. Unregistered names keep their frontend
   diagnostic.
4. Routes. Every case of Decision 5 holds against the map: the 34
   direct references and the receiver probes on the execution
   engine with the legacy reference's value and exit, and every
   success in the other positions with its value and exit. No
   receiver outside the table is newly proven.
5. Core examples. All 51 core examples of the 0424 classification
   run on the candidate's built-in CLI in both native requests with
   their historical stdout and exit. `pub fn main(_){u64::MIN}` and
   `pub fn main(_){f64::consts::PI}` select the execution engine in
   both. The other 49 keep their engine.
6. Scope. Outside `rune/crates/rune/src`, every changed line is in
   a test, a test helper or a fixture. The corpus passes its 118
   programs in each mode. The engine image's and the installed
   client's defined dynamic symbols equal ae2a19fe's.
7. Exclusions. No file under `plans/` changes except this record's
   two documents. `ci/hygiene.py` passes on the candidate and with
   `--revision ae2a19fe`.
8. Final. One complete final on nano passes, the record's only
   final. Its export identity checks and gate rows are cited in the
   Results.
