# ADR 0522: Host values in direct files

Status: Proposed

Base: ADR 0521 at 8ef73cb50.

## Problem

A file can keep a packed array in a local and call its methods.
A frame or tensor can require the legacy VM even when its type,
constructor and Rust handler are already known. The compiler can
also reject a closure because the entry function creates a frame
elsewhere in the same expression arena. Making each name a special
case leaves the next field, alias or generated method unaccounted for.

A host call can consume its first argument and fail on its second.
A frame may grow through one alias while another still refers to
it. Calling the handler again after either event can duplicate an
effect or read a moved value. The engine needs to know the selected
handler, how the wrapper converts values and which changes survived.

## Decision

Use the ordinary synchronous Rust wrapper for a checked direct file
call. Keep existing specialized paths first. The module author opts
in a group whose effects are understood. The compiler and Store
enforce the same rules for the whole group. Registration, successful
selection and an observed return are three separate facts.

### Registration

Capture the argument modes, conversions and result shape before
erasing the handler. Check the selected function, arity and exact
registered native descriptors. A type hash alone grants nothing.
A receiverless call can use a registered native leaf of its output,
including the error arm. Check every other leaf as well. An unknown
conversion leaves just that binding unavailable.

Keep the associated key and ordinary item spelling tied to the
same handler. Apply the checks to field readers, writers, builders
and protocols. An override for an inspected type wins over the
group default. Keep the explicit CPU shape and byte checks for
Candle constructors and the existing grants for CSV and options.

The opt-in requires a trusted wrapper. It must extract native data
without retaining a script value, mutating a temporary argument
container or byte buffer, calling script code or invoking an
ambient VM protocol. A synchronous signature cannot prove these
conditions. Leave callbacks, raw slots and asynchronous handlers
outside this default. An adapter that needs them must supply a
separate checked operation.

### Selection

A checked direct file starts with plain arguments. Start its set of
possible native types with outputs from all its certified producers.
Include every leaf of a tuple, vector, option or result, on both
success and error. For each method or operator used by the program,
add the handlers of those types and their output types until the set
stops growing. A dynamic input slot grants no dynamic output. Reject
a provider with an open output, a callback, an unbound conversion or
a raw slot before the first effect if its receiver is in this set.
An unrelated provider with the same spelling has no bearing on a
script method or an iterator.

Resolve a call on the saved receiver after evaluating its arguments.
Use the exact registered owner, handler and descriptor. Keep the
ordinary builtin and script cases. An absent method gives the VM's
located missing-method error. A local proof may save work. It cannot
decide whether a parameter, capture, return, field or branch may
contain a native value. Apply the same rule to async main, helpers
and values held across suspension. The native wrappers themselves
remain synchronous.

The sealed program owns the file grants. Check generated calls against
the same reader list as explicit calls. When installing a replacement
with a memory allowance, verify the original allocation and bind both
the method table and host call to the replacement. Only the private file domain
installs its protocol registry. A closure has no independent authority.
Keep session and eval entry checks, including rejection of native
descendants on general domain ingress. A snapshot must never export a
native handle. Keep the descriptor and value alive in the Store while
a future, generator or alias holds them. Closing the domain must
release them on success, error, panic and cancellation.

Keep the ordinary engine and fixed instruction space. A typed call
uses a host descriptor and the existing call instruction. Pass
remaining fuel into host dispatch and bound the amount reconciled
by a sliced invocation. Neither a host call nor an ambient scope
may replenish the caller's budget.

### Ownership and limits

Prepare one bounded argument graph for a call. Reuse an identity
across roots and descendants. Check depth, cycles, scratch space,
byte grants and native owners before dispatch. Keep witnesses
through conversion, even when a wrapper consumes its slots. Allow
two readers. A writer needs exclusive access. Report the offending
argument and preserve the distinction between reading, writing and
taking a moved value.

Run the handler once with the ambient VM dispatcher masked. Restore
the caller's environment on every exit. Observe actual takes,
including those before a conversion error or unwind. Invalidate
children before parents and make moves visible through every alias.
Release guards before inspecting a changed receiver. Retain each
native input once while projecting the result, including descendants
of moved containers. Check for escaped aliases after releasing the
temporary result. On failure keep
effects that already happened and release unpublished values.
A failed post-call limit ends execution without replay.

Charge Store bookkeeping and native allocation, including header
and alignment. Use a registered size inspector when available.
Count an allocation only once. Remeasure retained growth after a
write, including an error exit. Charge converted results as they
enter the Store. Fixed charges for uninspected types leave external
buffers unmeasured. This limit does not bound process memory or
temporary allocations inside Rust.

### Builtin operations on native values

* Equality expressions use PARTIAL_EQ. Total equality uses EQ.
  Check nested operands by the same rule. Native storage has no
  script fields to compare structurally.
* Ordering expressions and partial_cmp use PARTIAL_CMP and preserve
  an unordered result. Sorting and std::ops::cmp need CMP. Validate
  two shared operands of the registered type and the exact return
  type. A missing protocol gives the ordinary language error. A
  registered implicit protocol without a checked handler on a
  producible owner refuses the file before entry.
* Display and debug use their own shared protocols with a bounded
  formatter. Invoke each once per value occurrence. A missing debug
  formatter takes the ordinary object marker path.
* Clone uses CLONE on a shared receiver and charges the new owner.
  A second handle to the old value cannot substitute for a clone.
* Keep the standard indexing and iteration semantics of the container.
  Its elements retain identity. Indexing or iterating the native object
  itself requires the corresponding protocol. A missing operation needs
  its located diagnostic. Internal instruction and bare type errors fail
  the control.
* A memory snapshot copies the reader count, exclusive flag and
  moved state. It carries no handle, descriptor or file authority.
  Snapshotting a container reports the container's own access state.

### Keys

Check HASH alongside the other implicit protocols on every reachable
native type, even in a file without a map or set. A registered HASH
requires certified handlers for `HASH(&T, &mut Hasher) -> ()` and
`EQ(&T, &T) -> bool`. Verify both against the installed handlers
before the first effect. This covers direct and held functions,
including iterator collection by path and `std::ops::hash`.

Walk the actual key at run time, including elements of tuples,
vectors and variants. Invoke HASH with the live hasher and use EQ
on matching hashes. A type without HASH gets the ordinary missing
protocol diagnostic when hashing reaches it. A map value alone
needs no hash. Never hash a handle or address. A panic in either
handler must release the argument leases and leave the table intact.

Apply ADR 0517 to native keys too. The engine keeps each insertion
hash during growth. The legacy VM can call HASH again. A later
change through an alias can therefore affect lookups differently.
If a resident key is moved, growth fails when the VM tries to hash
it again. The engine can grow the same table without reading that
key. A later lookup may still need to read it. Remove a key before
changing or moving it.

### Observable differences

A caught host panic ends direct execution with status 1 and a
located diagnostic. The forced VM can unwind out of the process
with status 101. This rule covers all host panics. The two
unimplemented anonymous list builder operations are examples.
The engine displays an error type as `<polars::Error>` where the VM
prints `<::polars::Error>`. Keep the unprefixed path.

When a protocol operand has been moved, the engine reports the move
first. The legacy VM can report that it cannot apply the protocol.
For example, sorting `[ms, ns, us]` after `drop(ns)` reports the
moved operand on the engine and missing CMP on TimeUnit on the VM.

For two tensors, `drop(u)` followed by `println!("{:?}", t + u)`
makes the legacy VM print `Err("Tensor +: expected a number")` and
exit with status 0. Direct execution reports that the value has
been moved and exits with status 1. Check access before converting
the right operand. Count each of these differences in comparisons.

## Scope and remaining work

This record covers the compiler and directly linked file adapters.
Keep the current pre-entry fallback for unsupported uses. A later
record must bind installed operations to the actual provider,
verify its identity, generation, operation and grants, and test
parity before fallback removal. Eval, sessions, wait drivers and
server tasks retain their own authority. No session may acquire
file access merely by installing a module.

The registry records 6,375 names and 6,376 call
shapes. The two CSV arities share a name. Item and associated
aliases also count once. Of the 5,865 names proposed for file
calls, 5,270 have a typed binding, 549 a direct binding and ten a
specialized binding. Thirty-six lack a binding. The implementation plan
preserves the earlier inventory and records added bindings for
DataFrame indexing and native ordering. Use its route comparisons to assess receiver
coverage separately from registration.
