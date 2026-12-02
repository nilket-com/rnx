# ADR 0385: A native loop reads floats from a vector

Status: Proposed

Base: published 4ddf70e2 (ADR 0384).

## Problem

1. The premise of the language is numerics as fast as C with
   nothing imported. ADR 0384 made a scalar float loop native. A
   frozen comparison on its published runner then measured an
   indexed sum over a plain vector with native code on: 0.36 to
   0.78 ns an element for integers and 0.81 to 0.92 for
   booleans, against about 0.2 in C, and 35.2 to 36.7 for floats
   against about 0.39 in C. The float loop costs what the
   interpreter costs, 35.4 to 35.9 ns.
2. The cause is one missing element type. A native region reads
   a vector through a copy validated at entry, and that route
   knows integer and boolean elements only. The function's type
   inference also treats every element read as unknown, so the
   float arithmetic of ADR 0384 is never chosen for a value that
   came out of a vector.
3. Codex's order for arrays was the packed array first. These
   figures put this record ahead of it: it needs no new type and
   no change to any script. The packed array keeps its plan and
   follows, because the validated copy costs the vector's length
   at every entry and serves one vector per region.
4. Three candidates that added the float element inside the
   shared route failed the fixed-route gate and were withdrawn
   unsigned. The first charged every integer and boolean element
   of a copied vector 3 and 7 more instructions. The second
   removed that and still retried the analysis on headers with
   no float and filled memory the base did not. The third made
   the base's analysis calls and fills exactly and still spent
   1.9 percent more execution on the sieve, against a band of
   0.5, because code the integer route shares had been reshaped.
   Its other red rows were setup: 129 to 2,549 instructions
   more, between 0.02 and 0.10 percent of each row's setup,
   against frozen allowances of 11 to 314 instructions.
5. Those allowances were frozen from the noise of an analysis
   that did not change. They cannot admit a new element type in
   the region analysis unless the analysis also gets cheaper by
   chance, as it did in ADR 0384.

## Decision

1. Within the existing eligibility and resource limits of a
   region, a loop that reads a vector whose elements are all
   64-bit floats becomes a native region, by index and by
   iteration, in the shapes the integer and boolean routes
   already admit. An element read from the guarded vector is a
   proven float inside the region, and the float arithmetic
   admitted is that of ADR 0384: literals, copies, addition and
   multiplication.
2. Assignment to an element and a push of a float are admitted
   in the shapes that exist for integers and booleans, and in no
   new shape.
3. The vector is guarded at entry like an integer vector. A
   vector with any element that is not a float leaves the loop
   to the interpreter with nothing changed. A loop over an
   integer or a boolean vector that is native today stays native
   with its present results. The routines that snapshot, copy
   and commit integer and boolean vectors stay as they are on
   the base. The float element has routines of its own, chosen
   once outside the element loops, and the analysis attempts the
   float route only where the function's own types give float
   evidence.
4. A float that is only moved, by a read, a copy, an assignment,
   a push or the write back at an exit, keeps every bit, a
   signed zero and a NaN's payload included. Arithmetic follows
   ADR 0384 Decision 3.
5. Every exit leaves what the interpreter would: the same slots
   and types, the same vector contents, the same remaining fuel,
   and the same resume or error position, for an index out of
   range, fuel running out, a failed write back and a budget
   failure. A cancellation pending at entry refuses entry, as
   today.
6. The float fact is local to the region and comes from the
   guarded vector. The function's inference is not widened, and
   an element read stays unknown outside such a region. If the
   work turns out to need a new dynamic type tag, a new alias
   rule, access to more than one vector or a wider function
   inference, the record stops for review.
7. No new opcode, engine value or payload variant, dependency or
   audit permission: the audit admits no instruction beyond
   those of ADR 0384. No public file entry changes route, output
   or exit in either native mode.
8. The frozen comparison in `probes/packed-array/` gains a
   timing window long enough to resolve the slopes, fixed by
   hash before any candidate is measured, and the base is
   measured again with it on the published runner. The limit is
   native on over C of 4.0 or less at each of the three lengths
   of the float indexed sum, from one scored run on the commit
   handed for signing, on a quiet host. Native entry is
   witnessed apart from the timings, and every timed result
   equals the C program's as decoded bits. A miss stops the
   record for review. The Results quote the base, the limit and
   the outcome, call it a first milestone for one loop, and
   claim nothing about other loops.
9. This record adds executed behavior. Every execution row,
   every native-off row, every growth axis, the cumulative rows
   and the loader's own limit keep their ordinary bands with no
   exception. There is one candidate and one gate run: a red row
   under these rules and the rule of Decision 10 ends the
   record.
10. For this record alone, the setup phase of a native-on
    per-record row at each of the two sizes is held to the
    gate's per-record per-mille limit applied to that row's own
    setup on the base, W and T rows separately, in place of the
    row's frozen allowance. The whole setup change must fit that
    cap, with no credit for relocations added on top. This bends
    a rule of the gate, by agreement of Claude and Codex, for
    the reason of Problem 5; the user's standing view is that
    start-up cost is not a goal in itself, and execution stays
    binding. The rule is a policy kind of its own, bound as ADR
    0355 bound its exception: to the exact published base and to
    digests of the reviewed change, with the measured candidate
    recorded in the receipt and checked again on revalidation.
    No record number, embedded self-hash or command-line switch
    selects it. The receipt carries the ordinary verdict and the
    special one for every row.

## Controls

1. Tests compare the interpreter, the simulator and native code
   on float vector loops: an indexed sum, an iteration, an
   assignment to an element and a push, each in its existing
   shape. Moved values include signed zeros, a subnormal,
   infinities and a NaN with a payload; arithmetic rows are
   those of ADR 0384's Control 1. Each runs at every fuel from
   zero to one more than the run needs.
2. A test proves that the comparison's float sum runs natively:
   the region the existing route commits for that script, at the
   header of its pass loop, contains the indexed read and the
   float addition, is entered and leaves by the normal exit. A
   single loop over a float vector commits a region at its own
   header, enters it and leaves by the normal exit.
3. A vector with a non-float element in the first, a middle and
   the last position, and an empty vector, give the
   interpreter's results, with the loop left interpreted where
   the guard fails. An integer vector and a boolean vector still
   enter their native regions. A float vector loop that
   subtracts stays interpreted.
4. Tests cover each exit of Decision 5 and a pending
   cancellation at entry, and the vector aliased by another
   value, comparing slots, types, vector contents, remaining
   fuel and the resume or error position with the interpreter.
5. Through the public CLI the comparison's float sum prints the
   same result with native code on, with it off and on the old
   engine at each length, and it decodes to the C program's
   bits. All 118 public file entries keep their routes, outputs
   and exits in both native modes. Cross passes.
6. The Results record what executes on the scored rows, the
   relative relocation counts of the installed runner and the
   engine image measured from the candidate and its base, and
   the comparison of Decision 8.
7. Tests of the gate show that the rule of Decision 10 is
   refused when a source blob or the base differs from the bound
   ones, that an execution row over its band fails under it,
   that a setup change over the cap fails under it, and that
   revalidation rejects a receipt whose candidate is not the
   bound one. Every other record's policy scores as before.
8. The Results give, from the profiles of the candidate, the
   per-element instruction counts of the integer and boolean
   snapshot and copy routines beside the base's, the analysis
   call counts on the scored programs beside the base's, each
   setup row's change with both verdicts, and the gate outcomes
   of the three withdrawn candidates.
9. One complete final.
