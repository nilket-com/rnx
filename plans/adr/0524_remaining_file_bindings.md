# ADR 0524 — Remaining file bindings for Polars and Candle

Status: Proposed

Based on ADR 0523 at `12d92485e`.

## Problem

A script can build a Polars expression on the execution engine and still
send the entire file to the old VM by adding a cast. The wrapper for
`Expr::cast` raises a VM error on a bad argument. Other wrappers take a
second mutable argument, accept a pair of dynamic values, or return a
value whose type belongs to another module. ADR 0522 left 36 names in
the two file groups without a binding.

## Decision

Extend the checked synchronous calls of ADR 0522. Use the wrapper's
conversion plan and the installed reader to select the handler. Keep the
existing specialized handlers first. Admit an ordinary free function or
static predicate at a direct call site, including a helper or closure
in a checked file. A stored function still requires a separate decision
before the file can start.

### Raised errors and returned errors

For a wrapper returning `VmResult<Result<T, E>>`, a VM error stops the
call. On success, import the inner `Result`, preserving its variant.
Use the same success type to infer receiver candidates and validate the
file. Reject unknown conversions before the first effect. No failure
after entry can restart the file on the legacy VM.

### Ownership

Use one graph for dynamic arguments, including an optional pair.
Preserve the identity of repeated values. Let the Rust wrapper take
its guards in parameter order, including mutable arguments beyond
the receiver. A second incompatible borrow must fail. Reconcile all
live owners even if an earlier argument was consumed before failure.

Accept a dynamic success value or a vector of them inside a result
with a string error. Import the owned graph once, preserving aliases
and rejecting borrowed temporaries. Copy a declared byte buffer under
the Store limit. This permission applies only to the declared buffer.

### Installed types

A producer may name a type exported by another module. Its declaration
supplies the expected hash and Rust type identity during registration.
Before direct entry, require the matching installed descriptor and the
original handler allocation for every native argument and result.
Check the reader identity and arity even when the function has no
receiver or native result. Protocols still require a verified receiver.

## Consequences

The production inventory gains 23 typed Polars names and 13 typed
Candle names. Five extra Polars fixtures qualify in test builds.
Registration alone cannot establish that a program runs on the engine.
Compare the actual routes and streams with ADR 0522. Keep the installed
provider ABI and session boundary unchanged. Callback transport belongs
to its own record.

## Limits

A file that can produce a Polars expression can still fall back on
`map`, even when the receiver is an option, a result or an iterator.
The guide examples are g163, g192 through g196 and g198. The compiler
must decide whether to refuse before effects. If the receiver turns
out to need a host callback at run time, the engine must already have
a way to execute it. Resolve these shared names together with the
`SyncFunction` callback support in retirement record 6.

Raised Polars errors still print types such as `::std::i64` through `type_info()` in `adapters/polars/src/generated/functions.rs` (for example, line 8461). Both engines share Rune’s `TypeInfo` display. The output cleanup follows VM retirement.
