# ADR 0520: Packed arrays and access snapshots as values

Status: Proposed

Base: main at 7f3478716 (ADR 0519).

## Problem

An array bound to a local in a file can feed a packed loop. Return
the same array from a function, store it in a list or capture its
iterator and the compiler can lose the proof it needs. The program
then runs on the legacy VM. A snapshot of an access is also missing
from the engine. The path `Type::of_val(x)` works but calling the
same function as a method on a type still causes a refusal.

The proof serves two purposes. It lets a loop use packed storage and
it prevents an arbitrary host value from reaching a library method.
A program must be able to pass an array without losing either
protection.

The free hash function has a second problem. The legacy VM and the
engine initialize two independent random states in the same process.
A replay of `std::ops::hash(1)` in the same process exposed the
difference. A separate process is unsuitable for that comparison.

## Decision

1. Keep the existing instructions for a proven local and a proven
   chain. Give a completed array, an array iterator and a snapshot
   three distinct library types. A value of uncertain origin enters
   the ordinary method table. Check its actual type and the library
   registration before taking a view of its contents. This covers a
   return, argument, container or closure with one rule. Extending
   the local proof to a list with mixed contents would still need
   this check after a write through an alias.
2. Keep one packed buffer per array. Distinguish its owner from an
   opaque host value by its contents. An alias keeps that owner and
   sees writes. Copying a handle does not grant a clone protocol.
   Only the producer can see an unfinished buffer. Publish its result
   to the program after the last charged chunk. Discard the partial
   result on failure. Keep existing length, capacity and byte limits.
3. A method, a path and a stored path use the same body. Evaluate
   arguments in order. Check their count when the call runs. A type
   test, a missing method and a moved value retain the library type.
   Keep the library's rules for clone, Debug and Display, including
   failure where a protocol is absent.
4. Admit `Array::from_i64_vec`, `from_f64_vec`, `from_bool_vec`
   and `filled`. Preserve the first bad element, the kind of a fill
   and the bits of each float. Keep `len`, `to_vec`, indexed reads
   and writes, `sum`, `dot` and `iter`. Check the index, access and
   element kind before a write. A dot product requires two float
   arrays of equal length. It can read the same array twice.
5. `ArrayIter` consumes its receiver. It owns one or two float
   arrays by handle and the stage functions with their captures.
   `zip` pairs a plain iterator with an array or a plain iterator of
   equal length. Its first `map` receives one tuple. A stage returns
   a float. Only `sum`, `sum_if` and `collect` visit rows. A pair
   needs a map first. A second use of a consumed alias fails. A chain
   with a stage or an input that cannot be fused runs through these
   methods as a whole. Decide this before evaluating any input. A
   function passed to `map` or `sum_if` can be used again, as ADR 0514
   says of the other iterators. The legacy VM takes it.
   A chain that is lowered to a loop has no other methods for an
   array's iterator. If its source may be one, test it once, after
   the arguments of the first method that is missing, and report
   that method.
6. Retain the inputs at construction. Borrow them for reading during
   the visit, including the callbacks. A write before the visit is
   visible. A write from a stage conflicts. Run stages in row order
   and check the boolean result of a predicate. Release all leases on
   error, cancellation or exhaustion of the budget. Trace inputs and
   captured functions through suspension and program collection.
7. Preserve the packed sum tree of eight lanes per 4,096 terms.
   Rejected rows of `sum_if` keep their lane positions. No matches
   gives positive zero. Round multiplication and addition separately
   in `dot`. A collection owns an independent packed float array.
8. `std::mem::snapshot(x)` returns None for an inline VM value.
   For a dynamic or Any value it returns Some with the access flags
   and reader count at that instant. Use the VM representation of
   the type to decide this, since an engine handle alone cannot tell
   the two cases apart. A snapshot keeps no source or lease.
   Unit and a type value have no snapshot. A nonempty tuple, a
   closure with or without captures and a named function have one.
   Use the access state of the owner where there is one. A plain
   function reference has no readers, writer or move flag.
   `shared`, `is_exclusive`, `is_readable` and `is_writable` read
   the copy. Preserve the runtime's answers even when there are
   readers. Display uses the move and exclusive flags followed by
   the count. Debug encloses that text in `Snapshot(...)`.
9. For a receiver of type `Type`, `x.of_val()` means
   `Type::of_val(x)`. The receiver supplies the one argument.
   `i64.of_val(1)` reports two arguments where one was expected.
   Other receivers follow ordinary lookup, including a script method
   of the same name.
10. Share the process state for the free function `std::ops::hash`.
    Keep the Rune hasher and raw bytes for strings and byte strings
    from ADR 0517. Preserve the separate random state of each map
    and set.
11. Admit each registered numeric conversion through the same checked
    body for a receiver, a qualified path and a function value. Match
    the full registration including its target. A receiver of unknown
    type selects the provider at the call. The compiler still has to
    certify every possible provider. Do not invent a conversion for
    any other type pair.
12. Give `q.from::<Vec>()` the same argument check as
    `VecDeque::from::<Vec>(q)`. Its receiver supplies argument zero.
    For a deque the file starts and the call fails with
    an argument type error. It expects `std::vec::Vec` and reports
    `std::collections::vec_deque::VecDeque` as the actual type.

## Registered conversions and file coverage

The 0517 registry lists exactly these numeric specializations.
The last column describes the source before this change.

| Source | Target | Registration | Earlier engine body |
| --- | --- | --- | --- |
| i64 | f64 | `std::i64::to::<f64>` in modules/inner_macros.rs | None |
| u64 | f64 | `std::u64::to::<f64>` in modules/inner_macros.rs | None |
| f64 | i64 | `std::f64::to::<i64>` in modules/f64.rs | None |

The language cast and `char::to_i64` are separate operations. A path
first converts argument zero to its declared source type. An integer
of the other sign must fit. A float source requires an f64. Then use
the registered Rust cast, including integer rounding, truncation
toward zero, saturation and the zero result for NaN. A held function
keeps the same arity and argument errors. The qualified vector to
deque constructor already had a body in 0517.

Include the numeric and deque calls by path and receiver in the
file corpus. Keep file results, including the earlier `join` probes,
separate from the embedding ledger. The ledger lacks witnesses for
some receivers and cannot establish complete file coverage.

## Paths targeted in the 0517 inventory

The change targets 22 registered paths. Count each path once even
when several argument lists reach it. Track refusals on an admitted
path separately, including those on `Vec::extend`.

- Nine on `std::num::Array` cover `from_i64_vec`, `from_f64_vec`,
  `from_bool_vec`, `filled`, `len`, `sum`, `dot`, `to_vec` and `iter`.
- Five on `std::num::ArrayIter` cover `zip`, `map`, `sum`, `sum_if`
  and `collect`.
- Four on `std::mem::Snapshot` cover `shared`, `is_exclusive`,
  `is_readable` and `is_writable`.
- The other four are `std::mem::snapshot` and the three numeric
  conversions above.

Six paths wait for their receiver or an owner outside this record.

- `interchange::Dense` supplies `shape`, `names`, `dtype` and
  `__opaque_display`. The adapter owns the native object. Its checked
  methods need the enrolled descriptor or an installed provider token.
  A packed buffer cannot stand in for either. Cover these paths with
  the host bridge and its owner and storage checks.
- `std::fmt::Format::clone` copies a formatting specification together
  with its wrapped value. The engine lowers formatting within a template
  and refuses a standalone Format expression. Cloning requires a stored
  representation that traces the wrapped value and preserves its
  aliasing.
- `std::test::Bencher::iter` stores a function on a mutable benchmark
  object for later invocation by the harness. It needs a benchmark owner
  and rules for retaining and calling the function after registration.

## Which hash can a program rely on?

A program may rely on a stable `u64` for an unchanged hashable value
within one VM invocation. Equal keys hash alike. The documented pair
`[1, 2]` and `(1, 2)` hashes alike too. Different values may collide.
No particular integer is promised for `hash(1)` or any other input.
Do not store a hash as a persistent ID or compare it between separate
invocations, processes or releases.

Within one process, compare exact results for the two implementations
as a conformance check. A fresh process is free to produce the same
number or a different one. Across processes check the type, the
relations above and the errors. Never require two random numbers to
differ. An unhashable value and a NaN still raise an error.

## Boundary and cost

- Keep the proof of local slots in `lower/packed_array.rs` and of
  chains in `lower/array_iter.rs`. A slot whose proof has been lost
  must use the checked body. Retain checks on native entry for the
  owners, kinds, spans and aliases. No borrowed slice may survive a
  call into the program. Reacquire the view under the lease.
- An unproven call pays for method lookup and a check of the owner
  and kind per operand. These are constant work per call. An index
  through an unknown receiver pays that cost on each access. A
  proven packed loop gains no per-element lookup, tag test, boxing
  or buffer copy. Keep ordinary vector indexing on its current path.
- A held iterator costs one handle per input and per saved stage.
  A visit costs one call per stage per row and one predicate call
  per row for `sum_if`. A snapshot costs constant space. Charge
  storage, stage capacity and output against the existing limits.
- On an integer index try the ordinary list path first. The array
  case belongs on the failed numbered lookup. A vector write must
  return before any array check. Keep error construction in cold
  functions that cannot be inlined. The startup allowance applies
  to the whole change.

## Types and transfer

Before this change only ArrayIter is reserved. It has no ordinary value.
A file binds an array in a private slot outside the ordinary variable
table. Its packed instructions check the owner, and the ordinary
constructor path is refused. A snapshot has no admitted producer.
Neither Array nor Snapshot can therefore supply an ordinary library
receiver. That argument ends when the first value can escape.

Reserve all three hashes against source types and enum parents.
Move ArrayIter into the represented part of the table. Prove the
registered method or its absence for all three before admitting an
unknown receiver. A matching name or host tag cannot give access to
a packed buffer. Only an array owner can supply it.

1. Before a file starts, keep the existing refusals for an opaque host
   value that escapes its proven use, an uncertified provider and a
   forged nominal identity. These are compile decisions. A failure to
   prove a local array alone selects checked dispatch.
2. Before starting a domain entry, keep the existing InvalidHandle
   error for a stale or foreign root or key. A session record in an
   ordinary entry still fails preparation with OpaqueEntry. Check the
   graph, including captured functions, at the existing boundary.
3. A stage with a live owner in the same domain runs in that program.
   A function outside the available programs keeps the existing
   ForeignFunction error. The domain prints "function unavailable".
   A plain executor reports "Function value belongs to another
   program". A file or session never switches engines during a call.
4. At a checked use, report the missing method for an unrelated type,
   the expected type for a bad path argument, the access error for
   a moved or conflicting owner and the index or element error for a
   bad access. A failed operation inside a stage keeps its location.
   A wrong return type is reported at the consuming call. These are
   runtime errors.
5. A waiting iterator retains its arrays and stage functions. The
   collector follows those edges to the defining programs even
   after the original function root is gone. During a visit the
   invocation owns the domain borrow across slices. It keeps the
   program set fixed. After return or cancellation the domain can
   collect again.

## Limits

- In files only the public synchronous entry with one argument may
  use an enrolled file factory. A closure in that function shares
  its expression arena. When lowering the closure the compiler
  scans the factory again without the entry's authority. It refuses
  the file with `OpaqueEntry` even if the closure captures nothing.
  This applies to a local `polars::SortMultipleOptions`. Keep this
  conservative fallback until the host bridge can separate the
  bodies and prove the authority of each use.
- A host object stored in a list or supplied as an ordinary packed
  operand still requires the bridge. An unenrolled constructor such
  as `candle::Tensor::zeros` can stop compilation before either use.
  Compare fallback outcomes with the VM separately.
- A visit cannot be moved to another domain or survive collection
  as a detached stack. The domain accepts collection only outside
  the invocation. Check a stored iterator across collection and
  interrupt the visit while its stage is running.

## Controls

1. Repeat the host boundary cases of ADR 0516 in files and sessions.
   Run the frozen file corpus on the plain, generated Polars and Candle
   builds with native code off and on. Compare each with the forced VM.
   On each adapter also hold a real host value across the packed calls
   and pass it as an operand. Record the route separately from the
   result. A fallback cannot establish that a checked body ran.
   For each route pass a packed array, a plain value, an opaque host
   value and a value with a conflicting registration. Include nested
   containers, aliases, captures, patterns, generators, `await`,
   wrong counts and calls by path. Count entries to the checked body
   and to the packed kernel in tests. Require a local proof or a
   successful owner check on every route to a packed operation.
   For a rejected route require zero kernel entries and no host
   effects. A plain control must still reach its ordinary operation.

2. Run the same helper first on an array and then on a vector or
   opaque value. Replace the element of a list through an alias
   between calls. Try a stale handle, a moved owner, a wrong kind,
   a repeated writer and an unfinished conversion. Reject forged
   packed calls in the ordinary code builder. Interrupt every chunk
   boundary and check that no partial array escapes.

3. Compare every named operation with the forced legacy VM in both
   native modes. Try direct, passed, stored and captured receivers,
   paths as functions, zero to three arguments, `is`, clone and
   both text formats. Include all eight direct and passed cases of
   `of_val` with a Type receiver. Compare the returned types
   by equality. Update the registry and missing-method tests.

4. Exercise zip, five or more maps, failing stages and a predicate
   with effects. Mutate before and during a visit. Drop the original
   root of a captured stage and collect programs. Suspend the
   visit between rows. Finish or cancel it and collect again.
   Check live entries and bytes after every exit. Compare snapshots
   before, during and after a lease, after a move and after the
   source is gone. Reprint earlier snapshots after each change.

5. Use the packed matrix, native write controls and length probes.
   Include empty inputs, lane and chunk boundaries, signed zero,
   NaNs, cancellation and the same input on both sides of a dot.
   Compare the direct and checked paths with the same reduction tree.

6. Measure a proven loop and an unproven call separately on the
   0517 export and the candidate. Compare instructions per element
   and per call.
   Inspect the direct loop for added operations. Keep the gate limit
   of 0.5% per program, 0.2% for startup of `42` and 2% per loop.

7. Freeze a corpus from the packed programs in the repository and
   the escaping cases above. Compare the same inputs on the 0517
   export and the candidate. Count admissions, refusals by reason,
   runtime errors and values. For each case still outside the
   engine, record the source and first refusal. Explain each one
   before signing. Rebuild the registry ledger, save each spelling
   and compare it with the file results. List any missing witnesses
   separately. Exercise every conversion by receiver, unknown
   parameter, path and stored function. Include both integer signs,
   boundary rounding, wrong counts, bad types, moved arguments and
   the two deque spellings. Compare the file route, status, output
   and runtime errors with the forced VM in both native modes.
