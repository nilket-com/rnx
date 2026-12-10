# ADR 0430: A file makes a filled packed array

Status: Proposed

Base: published b08a48ad (ADR 0429).

## Problem

1. A script can make a packed array only by packing an ordinary
   vector (ADR 0389). To make an array of n numbers it first
   pushes n tagged values into a vector, then copies them into the
   array, so for a while both exist.
2. In the rnx-bench comparison with Scala 3 at rnx 09d6530f
   (rnx-bench 8bd53bee, strix CPU 4), a program fills 100,000,000
   floats and prints the last one. It takes a median 7,715.9 ms on
   rnx, 566.5 ms with `scala run` warm and 364.9 ms with a
   prebuilt `java -jar`. The Scala program allocates `new
   Array[Double](n)` and assigns into it. Every 100M row of that
   comparison builds its inputs the same way, and the build
   accounts for most of each rnx time: 100M sum takes 8,105.0 ms
   against 7,715.9 for the build alone.
3. A script can already assign an element of a packed array (ADR
   0402). What it lacks is a way to make an array of a given
   length without a vector.

## Decision

1. `std::num::Array::filled(len, value)` returns a new packed
   array of `len` elements, each equal to `value`. The element
   kind comes from the value: a 64-bit integer gives an I64 array,
   a 64-bit float an F64 array and a boolean a Bool array. A float
   fill keeps every bit, signed zero and a NaN's payload included.
   The result is an ordinary packed array: it reads, assigns,
   unpacks and enters native packed loops exactly as an array
   packed from a vector with the same elements does. A length of
   zero gives an empty array of that kind.
2. `len` is converted exactly as `Vec::with_capacity`'s argument
   is, and a negative or wrongly typed length fails with that
   argument's existing diagnostic. The length is checked before
   the value. A value that is not a 64-bit integer, a 64-bit float
   or a boolean, an unsigned integer included, fails as a type
   error naming the found type and the three accepted kinds; no
   existing detail names three alternatives, so one small
   allocation-free detail variant may be added and both engines
   report it. A length whose storage exceeds the allocator's
   `isize::MAX` layout limit fails with the existing `Allocation`
   error and `CapacityOverflow` detail, as `Vec::with_capacity`
   does, without the length; both engines check this before Store
   room is charged, and the legacy module maps it to that error,
   not to a panic. The limit applies to the backing bytes, after
   `len` is converted: checked `len` times 8 for I64 and F64, and
   `len` divided by 8 rounded up for Bool. A length under the
   limit that the Store has no room for fails with the engine's
   existing Store-room error, which the legacy engine does not
   have. These validation failures and the Store-room refusal
   occur after ordinary argument evaluation and before
   backing-buffer or owner allocation, and no array is published.
3. On the execution engine the constructor is an engine intrinsic
   beside the pack constructors, recognized by the same function
   hashes. The storage is charged against Store room before it is
   allocated, through the existing transient and owner accounting.
   Filling is bounded noninterruptible work between fuel checks,
   as packing is, so a long fill can run out of fuel and be
   cancelled like any loop. The charge per filled element is the
   implementer's to choose and the Results state it; it may be
   smaller than packing's, because no element is read or checked.
   Until the fill completes the incomplete array is held only in
   the engine's private state; cancellation and fuel exhaustion
   between chunks restore the Store entries and bytes from before
   the call.
4. The legacy module registers the same function, because the name
   must resolve on both, with the same values and argument errors;
   the test-owned legacy oracle and parity harnesses compare the
   two on those. The legacy fill is one host call with no fuel
   checks inside it. The old engine is being retired, so this
   record does not bound its work.
5. Native admission learns one thing: the kind of a filled array
   whose value's scalar kind is known when the region is compiled,
   such as a literal `0`, `0.0` or `false`, exactly as it knows
   the kind of a packed one today, so a filled array enters every
   existing native packed loop that the equal packed array enters.
   When the value's kind is known only at run time, the array has
   no known kind and its loops run in checked execution with the
   same results. No native loop shape is added. The packed writer
   admission requires a packed source distinct from the
   destination, so the build loop of Problem 2, which reads no
   array, stays in checked execution. A native writer that fills
   from the loop index alone is a later record.
6. No new engine value, payload variant, storage layout, sealed
   entry or dependency; Decision 2's detail variant is the only
   addition. Every fixed-route row keeps its bands.

## Controls

1. The root file harness, with native code requested on and off,
   asserts route, full output and error class, fields and location
   for I64, F64 and Bool fills at lengths 0, 1, 7, 8, 9 and
   65,537, a U64 length, a negative length, a float length, a
   length past the layout limit, a value of another type, a U64
   value, and an invalid length together with an invalid value.
2. Typed execution and legacy fixtures fill with a chosen NaN
   payload and with `-0.0` and read every element back bit for bit
   through indexing and unpacking, as the existing pack tests in
   `heap/packed_array/tests.rs` do.
3. A filled array and an array packed from an equal vector give
   identical output through indexing, assignment, unpacking and
   each native packed loop the corpus already admits, and a filled
   Bool array's tail padding is zero. With a literal fill value
   those loops are admitted and run natively, as with the packed
   array; with a fill value from a parameter they run in checked
   execution.
4. Fuel, cancellation and room: work fuel swept from zero through
   completion on a fill long enough to need several chunks, and an
   explicit cancellation between chunks, each failed or cancelled
   call asserting the error, the fuel and that the Store entries
   and bytes equal those before the call; a completed fill keeps
   the normal owner charge while the array is live; a fill refused
   for Store room allocates nothing.
5. The legacy module and the execution engine agree on every value
   and argument error of Control 1. Store-room refusals are the
   engine's alone and are checked in Control 4.
6. A focused admission control shows that the build loop of
   Control 7 over a filled F64 array stays in checked execution,
   as Decision 5 says.
7. One measurement, reported and not scored. Two frozen sources:
   the Problem 2 build program, and the same program with the
   vector replaced by `filled(n, 0.0)` and the `push` by an
   indexed assignment, with the same 100,000,000 iterations and
   formula. The base runner runs the first and the candidate
   runner the second, both built and hashed, in five shuffled base
   and candidate blocks on idle strix CPU 4 under the same flags
   and budget. Every sample prints `-1.25` on the execution
   engine. Report median wall time and peak resident memory.
8. One complete final.
