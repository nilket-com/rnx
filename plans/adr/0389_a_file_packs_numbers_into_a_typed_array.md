# ADR 0389: A file packs numbers into a typed array

Status: Proposed

Base: published 74c92392 (ADR 0388).

## Problem

1. The premise of the language is numerics as fast as C with
   nothing imported. Native float loops now run near C: a scalar
   float loop at 1.57 times C (ADR 0384), an indexed sum over
   one plain vector of floats at 2.00 to 2.13 times (ADR 0385),
   and with subtraction, division, negation and comparison a sum
   of squared deviations over one vector at 2.65 to 2.74 times
   and a dividing recurrence at 1.005 times (ADR 0387).
2. A vector stores every element as a tagged value. A native
   region reads one vector at most, through a copy whose
   elements are validated at each entry. A loop over two
   vectors, such as a dot product, therefore stays interpreted,
   and a copy per entry would make a loop nested in another pay
   its vector's length each time it is entered. No measurement
   yet establishes what a loop over two vectors costs today.
3. The engine already owns typed contiguous storage for its
   column kernels: 64-bit integers, 64-bit floats, and booleans
   as bits with a length. It is reachable only from Rust. A
   script has no value that holds numbers that way.
4. Codex's boundary reports put the owner of such storage first,
   as its own record that promises storage behavior and no
   speed. Native reads from two such arrays without a copy at
   entry, a dot product among them, are the next record, with
   its own baseline, and script access to the column kernels and
   reductions follow.

## Decision

1. In a plain file with the default std context, a script packs
   a vector whose elements are all 64-bit integers, all 64-bit
   floats or all booleans into a packed array, reads its length,
   reads an element with the ordinary index expression, and
   unpacks it into a new ordinary vector. An empty array of each
   element type can be made. A packed array is immutable.
2. Element types are exact. Nothing is converted and there is no
   null. Packing a vector with an element of another type fails
   and names the position; the source vector is left as it was
   and no array is published. A float keeps every bit through
   packing, reading and unpacking, signed zero and a NaN's
   payload included.
3. Integers and floats are stored as contiguous 8-byte values
   and booleans as one bit each, eight to a byte, with a
   separate length. The storage reuses the engine's existing
   typed column buffers and views wherever both routes can reach
   them. Values that alias one packed array share its storage,
   and the storage is released once, with the last alias. The
   source vector, and every vector unpacked from an array, stay
   ordinary vectors that can be changed without changing the
   array.
4. Reading an element gives what reading the same position of
   the source vector gave. An index that fails fails as the same
   index expression on a vector does on the same engine, with
   the same kind of failure and the same fields: a negative
   index fails where the vector's fails, which may be in
   converting the index before any length is consulted, and an
   index at or past the end carries the index and the length
   wherever the vector's failure does. A diagnostic that names
   its receiver names the array.
5. The payload of a packed array is 8 bytes an element for
   integers and floats and one bit an element for booleans,
   rounded up to a byte. The budget is charged once, for as long
   as the array is live, for the capacity its buffer actually
   retains plus a fixed amount for the owner. Buffers are
   requested at exactly the payload's size, and the Results
   report any capacity beyond it. While a vector is being packed
   or unpacked the source, the destination and any transient
   allocation are all counted. A budget failure or a
   cancellation during either leaves the source as it was and
   publishes nothing, and the final release refunds the charge
   once.
6. These operations run on the new engine in both native modes
   with no fallback. The old engine gives the same output for
   the same file, including a file that falls back because of an
   unrelated construct, and both engines use one storage
   implementation. Assignment to an element and iteration are
   not part of this record. A use of a packed array that the new
   engine cannot prove, an escape included, is refused by the
   new engine at compile time before any effect, like every
   other operation that is not enrolled. Binding an array to
   another name stays usable.
7. This record is the owner and interpreted reads. It adds no
   native load, no kernel, no reduction and no dependency. A
   packed array is a snapshot with an exact element type of its
   own. It does not rule out giving the ordinary vector a packed
   form later; that form would share the buffer and the borrowed
   views and would keep the vector's identity, mutation and
   aliasing. If it adds an engine value or a store payload, the
   record must still pass the ordinary per-record and cumulative
   bands. A red row stops the record for review; there is no
   tuning loop.
8. The public surface is `std::num::Array` in the default std
   context: the constructors `Array::from_i64_vec`,
   `Array::from_f64_vec` and `Array::from_bool_vec`, each of
   which borrows and validates a whole vector, with an empty
   vector giving the empty array of that type; `len`; the index
   expression; and `to_vec`, which returns a new vector and
   leaves the array usable. Fully qualified paths work without
   an import. Claude and Codex fixed these names in writing
   before the implementation, so that later element types and
   later mutation need no renaming. The comparison lives in
   `probes/packed-array/`, named for its subject and not for a
   record number.
9. The record carries a committed comparison that one command
   reproduces from the commit. For each element type at several
   lengths it reports the bytes charged for the vector and for
   the packed array, the time to pack and to unpack apart from
   the time to build the input, and the time of an indexed sum
   over the packed array beside the same sum over the vector,
   with the sums equal to an equivalent C program's as decoded
   bits. The sum of booleans counts the true ones, the integer
   inputs are chosen so their sum fits, and floats are added in
   order with contraction and reassociation off. The vector and
   C side extends the existing comparison in
   `probes/packed-array/`. Its sources and method are fixed by
   hash before any edit, and the vector sums of all three
   element types are measured on the published base in both
   native modes, with the runner's hash, the matching source and
   the host recorded. Packing and unpacking are measured on the
   candidate, since the base has no array, and apart from the
   indexed sum over an array already built. Sources and method
   are committed; raw timings stay in receipts outside git. The
   comparison is descriptive: no speed relative to C is claimed.
   The single-array figures on this record's candidate are a
   reference for the next record, which still measures its own
   matched baseline for a loop over two arrays.

## Controls

1. For each element type, tests pack a vector, read its length,
   read every position and unpack it, and compare each with the
   source: the empty array, 7, 8 and 9 booleans, the extreme
   integers, signed zeros, infinities and a NaN with a payload.
2. A wrong element in the first, a middle and the last position
   fails the pack naming that position. Afterwards the source
   vector is unchanged, no array exists and the store's
   accounting is what it was before.
3. A negative index, the length and a far index, each given as a
   literal and as a value computed at run time, fail on a packed
   array as the same expression on the vector it was packed
   from, on the new engine in both native modes and on the old
   engine, with the same kind of failure and the same fields.
4. Tests alias an array and release the aliases in each order,
   show that changing the source vector after packing and
   changing an unpacked vector each leave the array unchanged,
   pack and unpack each at a budget one byte short of their peak
   and at the exact peak, and cancel during a pack and during an
   unpack. After each failure the source is still rooted, its
   contents and its live charge are what they were before the
   call, and nothing new is published, and once every root of a
   test is released the store holds no entries and no bytes and
   each buffer was released once.
5. Through the public CLI a file that uses the four operations
   on each element type prints the same with native code on,
   with it off and on the old engine, and reports the new
   engine. A file that assigns to an element, one that iterates
   an array and one that calls an unknown method are each
   refused by the new engine before any effect and give what the
   old engine gives when the file is forced onto it. A file that
   uses an array and also contains an unrelated construct that
   the new engine does not admit runs by the normal fallback and
   forced onto the old engine with the same route and output,
   and its array output equals that of an equivalent admitted
   file on the new engine in both native modes. The refusals
   before any effect are shown by forcing the new engine, so
   that a fallback cannot hide them. If sessions admit the type,
   a session shows the same results and the same accounting. All
   118 public file entries keep their routes, outputs and exits
   in both native modes. Cross passes.
6. The Results record what executes on the scored rows, the
   relative relocation counts of the installed runner and the
   engine image measured from the candidate and its base, and
   the bytes charged per element of Decision 5.
7. The comparison of Decision 9, with its figures in the
   Results.
8. One complete final.
