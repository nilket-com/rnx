# ADR 0492: Byte strings run anywhere in a program on the execution engine

Status: Proposed

Base: published 52fcceb6 (ADR 0491).

## Problem

1. A byte string runs on the engine today only where the compiler proves
   every use of it. Any other program with a byte literal goes to the
   legacy VM. The proofs are two files, `frontend/byte_returns.rs` with
   1,403 lines and `lower/literal_bytes.rs` with 1,216, and they need
   private instructions, patched refusals and a sealed way to run a
   file.
2. The proofs were needed while an operation could meet a byte string
   and do the wrong thing. 0489 made it a method receiver, 0490 gave the
   untyped operations its semantics, and 0491 did the same for the host
   functions.
3. Codex surveyed what is left on 52fcceb6 (seq 57699, report
   `4440868e`, 271 programs and 70 comparisons of errors), and Gemini
   what can be deleted (seq 57692). Six things stand between the proofs
   and their removal:
   - 0490 records which `Bytes` functions a context installed, and
     nothing reads the record.
   - A byte string can leave a program, in its result or in a vector
     that the caller passed in, and reach another program whose context
     never had the record checked.
   - `x.clear()` and `x.capacity()` run where `x` is known to be a byte
     string, and are refused with `Method` where it is not. So are
     `x.len()`, `x.push(1)` and `x.clone()` when a script type has a
     method of that name. Without any knowledge of `x`, programs that
     run today would move back to the legacy VM.
   - A byte pattern is an instruction that is valid only on a byte
     string.
   - `x[z]` with a moved vector or string `x` and a key `z` on the heap
     reports the key. The legacy VM reports the moved read. The engine
     is wrong today for a string or a vector as the key. With a byte
     string as the key, the fallback hides it. A moved string as the key
     of a live value is wrong in the same way, for reads and for writes:
     `x[z]` and `x[z] = 1` report the key's type or a missing field
     where the legacy VM reports the moved read.
   - `rnx eval` wraps an input so that it ends in a pair of an object
     with the session's new values and the result. A `return` or a `?`
     at the top level bypasses the pair. The legacy VM checks the pair
     and reports an error. The engine's reader takes the second child
     without a check: `rnx eval 'return (1,2);'` prints 2 and succeeds
     today, and `return (b"a",b"b");`, which fails today on the legacy
     VM, would succeed once byte strings are admitted.
4. Interactive execution sessions refuse every byte literal today.
   `rnx eval` and configuration do not go through a session, and run
   some: `b"ab".len()` runs on the engine in `rnx eval`. Admission for
   files alone would have to keep the proofs for them or lose those
   programs.

## Decision

1. Admission. A byte literal compiles to one general instruction that
   makes a new byte string, wherever an expression may stand, in every
   program that is compiled without a session envelope: files with a
   synchronous or an asynchronous `main`, `rnx eval`, configuration and
   an embedder's programs. `String::into_bytes` stays admitted where its
   receiver is known to be a string. Nothing after the literal is
   proved, and no use of a byte string takes the admission of the
   literal back.
2. What stays refused. Four families of refusals end where this record
   admits the expression, and no others: `ByteStr` at a literal;
   `Method` at `clear`, `capacity`, `len`, `push` and `clone` on a
   receiver that Decision 6 knows, as in `b"a".clear()`; `Match`,
   `Condition` or `Pattern` where a byte literal in a pattern that
   Decision 7 supports is the only cause, as in
   `match 1 { b"a" => 1, _ => 2 }`, `if let b"a" = x` and
   `fn f(b"a") { 1 }`; and `Method` at `into_bytes` on a known string.
   Every other expression that has a refusal of its own keeps it, at its
   own position, and a caller that has the legacy VM to fall back on
   uses it as today. This covers:
   - a method that is refused on a receiver of unknown type, such as
     `pop`, `insert`, `remove`, `extend`, `reserve`, `clear` and
     `capacity`, and `into_bytes` on a receiver that is not known to be
     a string. A script type's own `into_bytes` keeps its route;
   - the constructors and conversions `Bytes::new`,
     `Bytes::with_capacity`, `Bytes::from_vec` and `String::from_utf8`,
     and `std::ops::hash`;
   - the four host functions that return byte strings from outside;
   - byte strings in constants and constant patterns, and as the fill of
     `Vec::resize`;
   - every byte literal in a session.

   These refusals are made while compiling. No program starts on the
   engine and is run again on the legacy VM.
3. The check of the context. A program may make a byte string only if
   its context has the complete record: each of the 29 functions and
   protocols of 0490's record is installed, was never replaced, and has
   the handler that the engine implements, and each key whose absence
   the engine relies on is absent. The named `clone` lies outside the 29
   and is checked as well. `String::into_bytes` has a check of its own
   handler, and without it the call is refused with `Method`. The map
   lists the sets with the reason for each absent key.
   - Without the complete record, the literal is refused with `ByteStr`
     at its own position. A smaller or changed context loses the few
     programs that the proofs admitted there. No context that rnx ships
     is one of them, and the map confirms that for each.
   - Every program carries the result for its context in a form that is
     cheap to compare, one that only consumes included, such as
     `pub fn main(x) { x.len() }`. A runtime carries the result for the
     context it was made from, with the history of a failed or repeated
     installation, which it loses today.
   - A program that makes byte strings is checked against a supplied
     runtime before anything runs. A handler that is missing, replaced
     or added fails that check. A program that only consumes follows
     Decision 4: it is refused if a byte string would reach it, and runs
     as today if none does.
   - The check is made once for a context, not once for a literal or a
     use. A program that makes no byte string, entered on a store
     without the mark, pays the test of the mark and nothing else.
4. Values that cross between programs. The survey proposes to seal a
   file's arguments and its result. This record closes the gap at the
   point where a value enters a program instead:
   - A store remembers that a byte string was ever made in it. The mark
     is set at every point where a payload becomes a byte string, which
     includes `String::into_bytes`, since it changes the string's own
     payload in place. It is never cleared. The map lists every such
     point, and a payload cannot become a byte string elsewhere.
   - When a program is prepared or invoked with arguments, the store has
     the mark, and the program's context or a supplied runtime does not
     have the complete record, or the two do not match, the arguments
     are searched for a byte string. The search follows the edges that
     the check for formatters follows, captures and iterators included,
     and reads the tag of a moved value. One that is found, live or
     moved, at any depth, refuses the call with `Entry`, before any
     effect. A closed store and a foreign root are rejected before the
     search. The search visits each object once and uses fallible
     scratch.
   - Every entry that takes a caller's values makes this check: the
     prepared, the direct and the sliced one, and the one for code
     without a program. The map lists them.
   - Programs that share a domain call each other's functions without a
     new entry: one returns `|| b"a"`, and another calls it with no byte
     string among its arguments and no mark on the store. All members of
     a domain therefore have the same verified result for bytes. A
     member with another result is rejected when it is added, before any
     effect. A search for each internal call is not an option. A
     session's own source keeps its refusal. A byte string or a function
     that a member with the complete record hands to it is an ordinary
     value there. The map lists the ways to add a member and to replace
     a runtime, and shows that no other way crosses programs.
   - The mark is set in the cold code that makes byte strings, not in
     the admission of every payload.

   A result, a caller's vector that received a byte string, and a
   failure after such a change are then ordinary values. The rule
   protects every later program, not only the caller of a file, and it
   needs no second way to run one. `Executor::prepare_file_result`,
   `PreparedFileResult`, `FileObservation`,
   `Program::needs_file_observer` and the file view are deleted.
   `ValueView::byte_prefix` works on every view.
5. Asynchronous files keep today's driver unchanged, with its slices,
   its host waits and its handling of an interrupt. Byte strings need no
   driver of their own once Decision 4 holds. Await, generator and entry
   refusals stay as they are.
6. Known receivers. One small fact replaces the proofs: this expression
   is certainly a byte string. It resembles `proven_string` in
   `lower/string_builder.rs`. A literal, an admitted `into_bytes`, a
   group, a block's value, a clone of a known one, and a local whose
   initializer and every assignment are known have the fact. Nothing
   else does.
   - It selects the byte operation for `clear` and `capacity`, and for
     `len`, `push` and `clone` where a script method of that name
     exists.
   - It never refuses a program. Where it is missing, the ordinary
     resolution of the method decides.
   - A known fact is remembered for each local, and the total work is
     linear in the size of the function. The fixed fuel of
     `proven_string` is not copied: 300 aliases that end in
     `x300.capacity()` run on the engine today and must still. The map
     gives the bound and the compile of a large file with many locals.
7. Patterns. A byte literal in a pattern goes through the ordinary walk
   of patterns, at every place where a string literal may stand. Its
   test is false for a value of another type. A moved byte string
   reports the moved read at the pattern. A form of pattern that is
   refused for a string stays refused.
8. Three errors that this record would otherwise spread to programs that
   are right today, or that such a program already meets.
   - A moved vector or string that is read with a key on the heap
     reports the moved read, as the legacy VM does. A moved string as a
     key reports the moved read as well, in a read and in a write,
     before the receiver is looked at, and for a receiver of any type.
     The new tests sit on paths that already return an error or already
     handle a string as the key. The conversion of an inline key,
     ranges, and a moved key of another type keep their order. This
     changes results of programs that run on the engine today, and the
     map lists the forms.
   - `rnx eval` checks the outer value before it reads the result. An
     outer `Err` keeps today's diagnostic of the engine, which
     `tests/eval_sliced.rs` pins: `Err("control")?` prints
     `error: control`. Anything else must be a tuple of length two whose
     first element is an object that can be read. If it is not, the
     error is the legacy VM's, with its exit and without output of the
     result. This changes only the reader in `src/session/one_shot.rs`.
     Sessions, files and configuration do not use it, and no input runs
     twice. An outer `Err` that holds a byte string follows the rule of
     every outer `Err` and so differs from the legacy VM.
   - `json::stringify` of a moved function without captures names the
     type `a function`. The legacy VM names
     `::std::ops::Function (an external reference)`. The engine does so
     today for any program that runs on it. The cause is how such a
     function is stored, not byte strings. It is not changed here, the
     Results name it, and it gets a record of its own. The map lists the
     forms, and no difference is accepted beyond the outer `Err` and
     this one.
9. Deleted code. None of these stays behind a switch:
   - the two proof files with their rows in the identity list, their
     hooks in `frontend.rs` and `lower.rs`, and the refusals that were
     patched in later;
   - the private instructions that only a proof made safe. The map gives
     the final list. Gemini's survey expects five of the eight to go;
   - the test source of 0491: `rnx_host_fixture` in both manifests, the
     two fixture methods with their `compile_error!`, and
     `prepared_binary_arguments`. The tests of 0491 that used it become
     tests of ordinary source text and always run, its negative controls
     included.

   The rule of 0491 that a host function may return a byte string only
   when it received one stays until the four functions are enrolled.
10. Native code needs no byte representation. A byte string in a slot of
    a compiled region refuses the entry to the region, as any value on
    the heap does, and the interpreter continues at the same instruction
    with the same budget.
11. Cost.
    - No instruction that a program without byte strings runs may become
      more expensive, except when a program is entered. There, a store
      without the mark costs the test of the mark and nothing else. A
      store with the mark may cost the check and the search of Decision
      4, even if neither the program nor its arguments hold a byte
      string. The map names the scored bodies that change, with the
      reason. One that changes without being named stops the record.
    - The gate, its limits and its cumulative cap do not change. The map
      lists the declarations for the 40 items of the gate's inventory,
      with the size of the policy file in `ci/data_consumers.json`, and
      every recorded hash in the tree of a file that changes.
    - Startup is measured as in 0491, once per side. The record stops if
      500 times the candidate's instructions exceed 501 times the
      base's, which is 0.2%. The last count is 31,522,102 Ir.
    - 0491's eight small loops run again before the long suites, with
      three for byte strings that run on the engine on both sides:
      `len`, `push` and an indexed read on a local. A loop that costs
      over 1% more stops the record. The byte loops may need a dispatch
      where the proof chose the operation directly. The map measures
      them on a pilot, and both reviewers decide on a loop over the
      limit before any edit of the product.
12. Tests.
    - The legacy oracle's result decides, frozen before the edit: value,
      output, exit, error text and position.
    - Every program of the survey, of 0474 to 0491 and of the routing
      suites with a byte string: one that has no other refusal runs on
      the engine, and one that has another keeps the legacy VM with that
      refusal and its position. The map gives the expected route of each
      before the edit, and each test asserts the route. A pair of equal
      results alone proves nothing, since both sides may have run on the
      legacy VM.
    - The result of `std::ops::hash` differs between processes, for a
      number as for a byte string, so no value is frozen for any of the
      survey's three hash programs. Each test asserts `Native` at the
      call, a number as the result, and equal results within one
      process.
    - `rnx eval` and configuration have frozen tables of their own,
      since each has its own wrapper, display and error report. For
      `rnx eval` they hold the survey's operations, a refusal of each
      kind, and the outer values of Decision 8: a scalar, unit, `None`,
      `Ok`, a vector, tuples of length one to three, a pair without an
      object, a pair with a moved object, a correct pair, and an outer
      `Err`, each with and without a byte string.
    - Flow: a byte string as an argument, a result, a capture, an
      element, a field, a key, an iterator's item, a callback's argument
      and result, and across an await; empty, shared, moved and dropped;
      with bytes above 127, NUL and invalid UTF-8.
    - Context: each of the 29 functions missing, replaced, failed in
      installation and installed twice; each absent key present; a
      runtime that differs from the compile context in each of these
      ways. The same for the named `clone` and `String::into_bytes`. A
      program that makes byte strings refuses or fails before the first
      effect in each case. A program that only consumes runs unchanged
      on a store without the mark, and on a store with the mark when no
      byte string is reachable from its arguments, for example after one
      was made and released. With a reachable one, live or moved, it is
      refused with `Entry` before the first effect.
    - Crossing: a caller's vector that receives a byte string, also
      nested, shared, and followed by an error, an interrupt and the end
      of the budget; the vector and the result, made by a literal and by
      `into_bytes`, then go to a program without the record, and to a
      complete program under a runtime without it, through each entry,
      and are refused before an effect. The same values go to a program
      with the record and work. A store that never held a byte string is
      not searched. In a domain: a function that returns a byte string
      and one that takes one, each kept and called by another member,
      and a member with another result, which is rejected.
    - Known receivers: each form of Decision 6 with and without a script
      method of the same name, reassigned to another type, reassigned in
      one branch and in a loop, and captured; and the 300 aliases of
      Decision 6.
    - Asynchronous files: an interrupt before and after a host effect, a
      byte string held across a wait, and the store's counts after each.
    - Limits: the last byte that fits and one under it for a literal, a
      copy and a pattern, and the store's counts after a failure.
    - Tests that used `b"..."` only to make a program refuse get another
      refused form. The map lists them with the replacement, and each
      still tests its own subject. An expected refusal is changed only
      with the reason in the map.
13. Sessions, `rnx serve` and the adapters keep their engines and
    refusals, except where such a program is compiled as Decision 1
    says. The map lists every caller of the compiler with its case.
    Checked files keep today's rule for values that cross their entry,
    and no checked file that runs on the engine today may lose it.
14. Hosts. Nano builds, gates, runs the corpus and runs one complete
    final, the record's only final. The docs successor runs before
    publication.
15. Next. The four functions that return byte strings, then the
    remaining byte methods and conversions, constants and sessions, the
    binary round trip and the removal of the legacy VM.

## Controls

1. Map. Before any edit, Codex writes, on 52fcceb6:
   - the 29 functions with their handlers and the absent keys, and where
     the evidence is made, kept and checked;
   - every point where a payload becomes a byte string, every caller of
     the compiler, every entry that takes a caller's values and every
     reader of a view, with what each does with a byte string after this
     record;
   - the expected route, first refusal and position of every program of
     Decision 12, before and after, and the changed forms of Decision 8;
   - the general instruction, the pattern's test and the fact of
     Decision 6, with the bound of its cost;
   - the list of deleted code, the private instructions that stay and
     why each is safe on a value of any type;
   - the change surface, file by file, with the scored bodies expected
     to change, the gate's declarations, the recorded hashes, the
     identity changes, the naming delta, the Miri pins, the test counts
     and the routes of the 51 core examples;
   - the pilot of the byte loops, the base's startup count and its
     counts for the small loops.

   If a part of this record turns out to need more than the map can show
   safe, the map says so and names the smallest part to leave out. Both
   reviewers accept the map, and the Results cite its hash.
2. Differential. Every case of Decision 12 passes in both native
   requests. A program that leaves the engine, a refusal that moves
   outside the map's list, a result that differs from the oracle outside
   Decision 8, or an effect that is lost or repeated stops the record.
3. Compiled code. A program without a byte literal, a byte pattern and
   `into_bytes` compiles to the same instructions, pools and source
   positions as on 52fcceb6, by 0491's digest.
4. Scope. Product changes stay within the map's surface. Every core
   example keeps its engine, stdout and exit in both native requests.
   The corpus passes its 118 programs in each mode. The defined dynamic
   symbols equal 52fcceb6's.
5. Removal. The candidate has no `rnx_host_fixture`, neither proof file,
   and none of the deleted names of Decisions 4 and 9 in a tracked file
   outside `plans/`. The Results give the lines removed and added, tests
   apart.
6. Exclusions. No file under `adapters/` or `engine/image/` changes, and
   none under `plans/` except this record's two documents.
   `ci/hygiene.py` passes on the candidate and with
   `--revision 52fcceb6`.
7. Final. One complete final on nano passes, the record's only final.
   The Results cite its export identity checks and gate rows.
