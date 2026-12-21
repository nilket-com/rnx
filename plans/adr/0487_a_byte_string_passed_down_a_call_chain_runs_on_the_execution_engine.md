# ADR 0487: A byte string passed down a call chain runs on the execution engine

Status: Proposed

Base: published 72c29817 (ADR 0486).

## Problem

1. ADR 0485 took the first cut of the byte family that Claude, Codex and
   Gemini surveyed after 0484: on the execution engine, `let y = x`
   gives a proven byte local a second name for the same bytes. ADR 0486
   then made execution read a grouped local receiver or key where it
   reads the bare local, as the legacy VM does. A byte value still never
   enters a script function: 0475 to 0480 seal only return chains, which
   hand a byte value up from a producer to a synchronous file's result
   through forwarding helpers, and a byte-string literal, or a local
   bound by one, passed as an argument refuses with the first refusal
   `ByteStr`; a conversion passed as an argument can refuse with
   `Method` first. In each native request, 15 of the 51 core examples
   select execution and 36 select the legacy VM; none of the 36 is held
   back by bytes. Their first refusals are `Yield` 13, `AwaitRequired`
   10, `CallClosure` 5, `AsyncBlock` 2, `Await` 2 and one each of
   `Select`, `FutureValue`, `Arity` and `SourceLimit`. The rest of row 5
   of the legacy VM's retirement still takes byte values and their API,
   constants and sessions, the host boundary and a binary round trip off
   the legacy VM.
2. On the legacy VM, an argument is the caller's value: the parameter
   names the same bytes, and a mutation through it is seen by the
   caller. Codex's read-only survey on 72c29817 (seq 56517 and 56524)
   ran 95 files through the forced legacy oracle
   `legacy_file_oracle_stock`, built from 0486's code, and through
   0486's automatic selection, in both native requests. Both agree on
   every file: 92 fall back with the first refusal `ByteStr` and 3 run
   on execution. Each of these files, except the two C16g equivalents,
   prints `once` first:
   - `fn f(a){a.len()}` called as `f(b"abc")` prints `3`. With `a[0]`
     the result is `97`, with `a.push(100);a.len()` it is `4`, and
     `fn f(a){a}` prints `b"abc"`, the whole byte result.
   - `a[9]` fails with `Panicked: missing bytes slice`, `a[-1]` with
     ``Failed to convert value `-1` to integer `usize` `` and
     `a.push(256)` with
     ``Failed to convert value `256` to integer `u8` ``. Each fails at
     the helper's expression and exits 1 after `once`.
   - With `fn f(a){a.push(100)}`, `let x=b"abc";f(x);x.len()` prints
     `4`: the caller sees the push. Binding the result,
     `let z=f(x);z.push(100);x.len()`, prints `4` when `f` returns `a`
     and `3` when it returns `a.clone()`.
   - In the equivalent file of the C16g case `chain/index`,
     `fn outer(a){inner(a)}fn inner(a){a[9]}` called as `outer(b"a")`
     fails at `inner`'s index, column 56, with nothing printed before.
     `chain/mutation` fails the same way at `a.push(256)`. Of the 109
     C16g byte-string cases, the survey expects these two equivalent
     files to move, and no other.
   - A helper called once with a vector and once with bytes,
     `(f([1]),f(x))`, prints `(1, 3)`. A dead call of the helper with a
     vector does not change the live call's `3`.
3. Gemini's survey (seq 56514) agrees with Codex's on the constraints:
   - Execution compiles a file's functions one at a time, in no fixed
     order, so a helper may compile before or after its caller. An
     untyped parameter's `len`, `push` and index compile to generic
     operations that do not take bytes on execution. A proof must
     therefore see the whole file, every call of each helper and each
     argument matched to the emitted call, before it specializes any
     operation.
   - A helper specialized for bytes must receive bytes from every
     caller. A helper also called with another value, or used as a
     function value, keeps its route.
   - Execution's call, copy and return already retain and release a byte
     value's store entry as they do any other heap value's, so this
     change is to compilation only.
   - Indexed writes, `clear`, `extend` and assignment to the parameter
     follow order and conflict rules that later cuts take.
     `a.extend(y)`, with `y` a share of `a`, fails with
     `Cannot read argument 1: it is being written`. An assignment to `a`
     inside a push's argument pushes onto the old bytes.
4. The plan first drafted under this number took bytes nested in a
   file's result instead (plan 4afd5cc2, not published). Its two
   candidates stopped before the gate under Decision 6. A read-only
   study (REPORT.md 6ddda171) found the cause. The release build splits
   the client's root crate into 16 codegen units. Code added to that
   crate moves unrelated client bodies, such as command-line parsing and
   the ordinary result renderer. That holds even for a thin match arm
   that calls a renderer in the Rune library. The Rune library, with
   8,192 units, kept every body. Rendering nested bytes needs a change
   to the client, so that work waits for a record that sets the root
   crate's codegen policy. This record changes no file under `src/`.

## Decision

1. In a synchronous file, the program runs on the execution engine when
   a byte value reaches script helpers through one call chain:
   - The chain starts at a call `h(e)` in the body block of the resolved
     `main`, either as an expression statement or as `main`'s tail. The
     call is not inside a branch, a loop, a nested block or a closure.
     Its argument `e` is a byte-string literal, or the bare name of a
     proven byte local bound by one or of a share of such a local under
     0485.
   - `main` is not called or used as a value anywhere in the file.
   - Each helper of the chain meets all of these:
     - it is a synchronous script function of the file, other than
       `main`;
     - it has exactly one parameter, a plain name;
     - it is called from that one place only, with no other call in live
       or dead code;
     - no other use of its name reaches it, such as a function value;
     - its body has no `return`, `?`, `yield` or label;
     - it holds no other byte value: no byte-string literal, conversion
       or other call that produces bytes.
   - The chain has no cycle.
   - A body's tail is its final expression, not grouped. A final
     `return` is not a tail.
   - A forwarding helper uses its parameter only as the bare, sole
     argument of a call of the next helper. That call is its body's
     tail, so the helper returns the next helper's result unchanged.
     Code before it may run, if it does not use the parameter.
   - In the last helper, every use of the parameter, in live or dead
     code, is one of these, each naming the parameter bare, as `a` does
     here:
     - the receiver of `len()`;
     - the receiver of an index read `a[k]` whose key is an integer
       literal;
     - the receiver of `push(v)` whose argument is an integer literal;
     - the whole tail of its body, which returns the bytes.

     An integer literal here is a signed or unsigned integer literal,
     suffixed or not, or a byte literal such as `b'd'`, with at most one
     minus sign directly before it. `-(1)`, constants, locals and
     arithmetic are not integer literals here. The results of `len()`
     and of a read are ordinary integers and may flow anywhere.
   - When the last helper returns the bytes, the chain's first call is
     `main`'s tail, and `main` has no `return`, `?`, `yield` or label.
     As 0479 and 0480 seal a returned byte value, the last helper is the
     one producer, and only the file entry of the resolved `main` runs
     the chain. The bytes are the file's whole result, rendered by
     0475's byte observer as today.
   - When the chain's first call is a statement, `main` keeps the rules
     of 0476 to 0486, their sealed returns of the local included.

   Each call passes the caller's bytes, not a copy. The parameter names
   the same store entry, charged once by capacity: growth through the
   parameter grows that entry once, and the caller sees every mutation
   made through it, through each name of a share. An error in a helper
   is the legacy VM's, located at the helper's expression, with the
   output before it printed once. After a statement call, `main` keeps
   using the local as one more name of the same bytes. Results are the
   legacy VM's.

   The proof covers the whole file. It matches each call of a chain, and
   its argument, to the emitted call, in whatever order the functions
   compile. It specializes no operation until the whole chain is proven.
   A helper of a chain can't be entered directly, by the generic or the
   host entry. A chain the proof can't close keeps the base route and
   first refusal. Whether the whole program runs on execution still
   depends on all of its other constructs. No opcode is added. The
   Results disclose each new private encoding or error detail.
2. Nothing else is newly admitted. Each of these keeps its existing
   route and treatment, subject to Decision 3's first-refusal rule:
   - Calls and chains: a second call of a helper; a call with any other
     argument; a helper used as a value; recursion; a second chain in
     the file; a chain started anywhere else, such as in a branch, a
     loop, an expression or another helper; and a call or value use of
     `main` in the file.
   - Helpers and arguments: a helper with more parameters or a pattern
     parameter; a `return`, `?`, `yield` or label in a helper, a final
     `return` and a grouped tail; another byte value in a helper, such
     as `fn f(a){b"def"}`; a file whose script types define a method
     named `len` or `push`, since the parameter's call then compiles to
     a dynamic method call; and an argument that is a conversion, a
     named clone or a share of one, a grouped name, a clone expression
     or any other expression.
   - The parameter inside a helper: `clear`, `x[k] = v`, `extend` and
     `pop`; a key or push argument other than an integer literal, such
     as `-(1)`, a constant, a local or arithmetic; a grouped receiver,
     such as `(a).len()`; a self-push; a local alias of the parameter;
     assignment to it; its capture, a container holding it and a clone
     of it; and any use in a forwarding helper other than the tail call.
   - Results: binding a helper's result or consuming it, such as
     `let z=f(x)` and `f(x).len()`; a byte result nested in another
     value or returned to a statement call; and a `return`, `?`, `yield`
     or label in `main` when the chain returns the bytes.
   - Contexts and other features: asynchronous files and functions;
     generic compilation, checked files, sessions and a context without
     the default modules; constants and the host.

   Every other local keeps today's analysis, and 0476 to 0486 keep their
   behavior. Calls without bytes keep their routes and lowering. No
   fixed selector changes.
3. Results are the legacy VM's. With ample work, for every runnable
   program the differential covers, the candidate's automatic selection
   gives the forced legacy run's results, in both native requests: the
   exit, the exact output on stdout and stderr, the effects in order and
   the located diagnostics. The differential covers at least:
   - The survey's matrix, which crosses each argument form with the last
     helper called directly and through one forwarding helper, with
     helpers declared before and after `main`, and with each leaf:
     `len()`; an index read within range and past the end; a push that
     grows the bytes, then `len()`; a push of 256; and returning the
     bytes. Each case runs after output.
   - Longer and fuller chains:
     - a chain of three helpers;
     - a forwarding helper that prints before its call;
     - a last helper that runs several operations in sequence, among
       them a push that grows the bytes from 3 to 8 and a second push
       into the spare capacity;
     - repeated sites in a loop and in a branch, beside another effect
       and beside a `format!`;
     - `b""`, grown from capacity 0 to 8;
     - keys and push values `b'x'`, `-9223372036854775808`,
       `18446744073709551615u64`, `-1i8` and `256u64`; `-1u8`, `256u8`
       and an unsuffixed `18446744073709551615`, which fail in the
       frontend before any output, are frontend controls with their base
       selection recorded;
     - a last helper that never uses its parameter, and one whose later
       `let a` shadows it.
   - Statement calls:
     - a statement call followed by `main`'s reads, through the local
       and through another name of its share, with each admitted read
       and each sealed return of the local;
     - a push in the helper seen by the caller's `len()` and
       `capacity()`;
     - an error in the helper after a statement call, with no later
       output.
   - The equivalent files of C16g's `chain/index` and `chain/mutation`.
   - Controls that already run, each keeping its route, output and
     result:
     - the same chains with a vector, a string or a number argument;
     - the whole-result forms of 0475 to 0480;
     - ordinary one-argument helpers.
   - Negatives, each keeping its base route, located refusal and output,
     with the fallback before any effect:
     - each form of Decision 2, among them a call in a branch, a loop or
       an expression, two calls of one helper, a helper used as a value,
       recursion, a two-parameter helper, a final `return`, a grouped
       tail and receiver, another byte value in a helper, a script
       method named `len`, a call of `main` from the file and a call
       from an asynchronous `main`;
     - the survey's `mixed`, `dead`, `returned-len`, `return-share`,
       `return-clone`, `caller-set`, `caller-clear`, `caller-argclone`,
       `rebind-push`, `rebind-set`, `extend-share` and `push-self`;
     - an alternate return in the last helper, in a forwarder and in
       `main`, such as `fn f(a){if a.len()>0 {return false;}a}`, which
       prints `false` on the legacy VM.

     Where such a negative has no runnable legacy program, it is a
     frontend negative pinned to its first diagnostic instead.
   - Contexts, each pinned separately: generic compilation, checked
     files, synchronous and asynchronous files, sessions and a context
     without the default modules.

   Admitting a chain can expose a construct that refuses on its own, so
   that the base and the candidate refuse at different places. For each
   such case of the differential, the map pins both first refusals, with
   span and kind. That shift is the only one allowed: the route, the
   output and the fallback before any effect stay unchanged. Fuel halts
   follow 0470's Decision 5. Interrupts follow 0476: an asynchronous
   negative carries the live signal, and injected cancellation covers
   the admitted path. The map predicts the route of each core example.
   One that moves gives its forced legacy exit and output; the rest keep
   their routes.
4. The differential adds its cases to `tests/routing_paths.rs`, and
   every pinned route the map finds for these programs moves with a
   reason. The survey predicts five such routes: `direct-arg`,
   `literal-arg`, `pass`, `c16g-chain-index` and `c16g-chain-mutation`.
   A test that uses a byte argument as its real refusal keeps its name
   and selector, and takes another construct that still refuses. Frozen
   fixtures and corpora do not change. The C16g byte-string cases and
   their freeze stay as they are, because their stock oracle has no
   automatic route. The map names the case shapes this record affects,
   and probes them separately as equivalent files.
5. Tests. As in 0474 to 0486, the deciding test is a live file
   differential at ample work in `tests/routing_paths.rs`. It compares
   the forced legacy oracle with the candidate's automatic selection in
   both native requests. It adds one debug selection of execution per
   positive. Each negative keeps its base route and, except as Decision
   3 allows, its base refusal. Execution-only tests, on fixed and sliced
   execution, show what forced legacy can't:
   - Sharing. The parameter's slot holds the caller's store entry, with
     no copy and no second charge. A push through the parameter beyond
     the capacity grows that entry once, and the caller's name sees the
     new length and capacity.
   - Release. A literal argument's entry is released once the call's
     result is no longer needed, or with the file's result when it is
     returned. After every exit, no entry or byte remains.
   - Halts. A fuel or cancellation boundary before the call, in each
     helper or after the return releases everything on a terminal halt,
     with no double release. Resuming a slice paused at each of those
     points completes with each operation run once. This holds at the
     frame limit too.
   - Entry. A helper of a chain refuses a direct entry, a guessed
     function ID and a sliced entry.
   - Seal. A missing, duplicate or stale call site, or a mismatched
     argument slot, refuses compilation, and nothing is specialized.
   - Errors. Cleanup is complete on each run-time error.
6. Identities and the gate are as in 0485's Decision 6. No file under
   `src/` changes. The same screen runs before any gate run, and it
   covers:
   - the client's entry choice, its ordinary preparation and its
     synchronous closure;
   - the call machinery the scored programs execute: call and frame
     setup, return and intrinsic dispatch;
   - the store's retain, release, length, get, set and push.

   The same libc provision applies to native-on setup. Every setup
   difference is attributed afresh. No earlier record's difference is an
   allowance, and loader work follows the rule 0486 applied. Any other
   executed difference on a scored route stops the record.

   Each hook this record adds on an ordinary lowering path recognizes a
   possible byte chain before any allocation, proof work or state
   change. A test of compilation itself shows ordinary calls with zero,
   one and several arguments, helpers called from several places,
   ordinary `let` bindings and the scored workloads allocating exactly
   as on 72c29817.

   The debug frames of the recursive block lowering, of associated calls
   and of every recursive lowering function the change touches do not
   grow. Every nested associated-call depth that succeeds on the base
   still succeeds. Both stack headroom tests pass before the suite.
7. Hosts. Nano builds, gates, runs the corpus and runs one complete
   final, the record's only final. The record takes no timing. The docs
   successor runs before publication.
8. The Results place the next record. Candidates are the rest of the
   survey's cut (B), its cuts (C) and (D), and bytes nested in a file's
   result. The rest of cut (B) covers more parameters, `clear` and
   indexed writes in a helper, conversions and clones as arguments, an
   alias in a helper, binding a returned value, containers, captures and
   computed receivers, and assignment to a byte name with the order
   rules of point 3 of the Problem. Bytes nested in a file's result come
   after the record on the root crate's codegen policy that Problem 4
   requires.

## Controls

1. Map. Before any edit, Codex writes, on 72c29817:
   - The change surface: each file, with the lines each change may
     touch; which functions the scored programs execute, by their labels
     in the retained profiles; and how the change leaves every body they
     execute unchanged, including call and frame setup, return,
     intrinsic dispatch, the store's operations and the client's entry
     choice.
   - How the proof finds each chain over the whole file, whatever the
     compile order:
     - how a call is matched to its emitted call, argument slot and
       callee binding;
     - how a second call, a function value, a dead call and a cycle are
       found;
     - how a helper's `len`, `push` and index are specialized only after
       the chain is proven;
     - how a refused chain keeps its first refusal;
     - how helpers are closed to direct entry;
     - how the parameter holds the caller's entry, and how each entry is
       released;
     - why no form of Decision 2 is newly admitted.
   - The legacy VM's behavior for each case of Decision 3, from the
     base: each error's exact message and location, the exact bytes of
     stdout and stderr, and both first refusals of each shifted case.
   - The entries, owners and releases the execution-only tests of
     Decision 5 expect.
   - The differential's cases, each with its forced legacy result on the
     base, or for a frontend negative its first diagnostic, and its
     expected candidate route with the reason; the budget and interrupt
     cases come with their pass rules.
   - Every pinned test and fixture whose route changes. The search
     covers Rust tests and fixtures, `.rn` files, and the programs that
     shell scripts, C tests and Python tools generate.
   - The compile-time allocation comparison of Decision 6 and its
     inputs.
   - The predicted routes of the 51 core examples, the predicted
     identity changes, the naming delta, the Miri pins and the test
     count changes.

   Both reviewers accept the map, and the Results cite its hash.
2. Differential. At ample work, every runnable case gives the forced
   legacy result on the candidate's automatic route in both native
   requests:
   - each positive has a single execution selection;
   - each control keeps its route, output and result;
   - each negative keeps its base route and, except as Decision 3
     allows, its base refusal;
   - each frontend negative gives its pinned first diagnostic.

   The execution-only tests of Decision 5 pass on fixed and sliced
   execution, and the budget and interrupt cases pass the boundary rules
   of Decision 3. Any of these stops the record: a lost success, a
   repeated effect, a repeated or lost mutation, a copy where the legacy
   VM shares, a changed result, an unexplained diagnostic change, an
   unintended route, a double release or a retained store entry.
3. Scope. Product changes stay within the map's change surface, and no
   file under `src/` changes. Every core example keeps its engine,
   stdout and exit in both native requests, except a move the map
   predicts, which gives its forced legacy stdout and exit. The corpus
   passes its 118 programs in each mode. The defined dynamic symbols of
   the engine image and the installed client equal 72c29817's, or the
   map predicts each change.
4. Exclusions. No file under `plans/` changes except this record's two
   documents. `ci/hygiene.py` passes on the candidate and with
   `--revision 72c29817`.
5. Final. One complete final on nano passes, the record's only final.
   The Results cite its export identity checks and gate rows.
