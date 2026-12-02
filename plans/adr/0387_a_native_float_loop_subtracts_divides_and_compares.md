# ADR 0387: A native float loop subtracts, divides and compares

Status: Proposed

Base: published 31571a4e (ADR 0386).

## Problem

1. The premise of the language is numerics as fast as C with
   nothing imported. ADR 0384 made a scalar float loop native at
   1.57 times C, and ADR 0385 a loop over a plain vector of
   floats at about 2 times C. Both admit two operations,
   addition and multiplication.
2. A loop that subtracts, divides or negates a float, or
   compares two floats, stays interpreted at about ninety times
   C. That is most numeric loops a script contains: a
   difference, a mean, a threshold, a test for convergence.
3. The interpreter is the oracle. It computes `a - b`, `a / b`
   and `-a` as IEEE operations, so a finite value over a zero is
   an infinity and no division fails. It compares through one
   routine in which a NaN on either side makes only `!=` true
   and the two zeros are equal.
4. ADR 0386 replaced the frozen setup allowances of the
   fixed-route gate with a cap of 5 per mille of each row's own
   setup on the base.

## Decision

1. Within the existing eligibility and resource limits of a
   region, the subtraction, the division and the negation of
   proven floats and the six comparisons of two proven floats
   are admitted in a native region, with the compound
   assignments that lower to them, in a scalar loop and on the
   elements of the one guarded float vector. A comparison yields
   a boolean that the existing branch consumes.
2. Results equal the interpreter's. Operations run in source
   order with no fused form, no reassociation and no reciprocal
   in place of a division. A result that is not a NaN is equal
   bit for bit, the infinity of a division by zero and its sign
   included. Arithmetic yields a NaN exactly where the
   interpreter's does, compared by class as in ADR 0384.
   Negation changes the sign bit and no other, on zeros,
   infinities and a NaN's payload alike. A comparison with a NaN
   on either side is true for `!=` alone, and positive and
   negative zero compare equal.
3. There is no new exit, no new fuel charge and no retry: a
   float division by zero does not fail. A branch on a float
   comparison uses the successors, the resume positions and the
   charged instructions it has today. Every exit leaves the
   slots, the types, the remaining fuel and the resume or error
   position the interpreter would, also when a comparison
   overwrites one of its operands.
4. An operand that is not a proven float does not justify float
   code: the loop stays on the route it has today. The retry on
   float evidence is extended only to the operation that was
   refused. One vector per region, the existing guards and the
   existing alias rule stay. If the work turns out to need a new
   dynamic type tag, a new alias rule, access to more than one
   vector or a wider function inference, the record stops for
   review.
5. No new opcode, engine value or payload variant and no new
   dependency. The audit admits the scalar 64-bit float forms of
   subtraction, division, negation and comparison, the
   comparison with the six predicates that give the
   interpreter's results and no other, and the widening of a
   predicate to the existing boolean. The Results name each
   admitted instruction. Integer division keeps its checks. A
   32-bit float, a vector instruction, any other predicate and a
   call are still refused.
6. The remainder of floats, the method `cmp` and every other
   float method stay as they are.
7. The record carries a committed comparison of two loops
   against C that one command reproduces: a sum over one vector
   of the squared difference of each element from a centre that
   is known only at run time, and a scalar recurrence that
   divides while a comparison holds, with finite inputs that
   give many iterations. Sources, inputs, trip counts, compiler
   flags, timing windows and the estimator are fixed by hash
   before the base is measured on the published runner. Claude
   and Codex then fix the limit in writing, before any candidate
   is measured. One scored run on the commit handed for signing,
   on a quiet host. Decoded results, native entry and the loop's
   termination are established apart from the timings. A miss
   stops the record for review. The Results quote the base, the
   limit and the outcome and claim nothing about other loops.
8. This record passes the ordinary per-record and cumulative
   bands of the gate on its published parent, with no exception.
   A red row stops the record: the cause is attributed from the
   saved profiles before anything is changed. The record takes
   no rule of its own.

## Controls

1. For each of the nine operations, tests compare the
   interpreter, the simulator and native code in a scalar loop
   and on vector elements, at every fuel from zero to one more
   than the run needs. Values include both zeros, subnormals,
   infinities and a NaN with a payload on either side; division
   includes a finite value over each zero, zero over zero and
   infinity over infinity; negation of each is compared bit for
   bit.
2. Tests run a loop whose branch takes a float comparison both
   ways, with no trip, with fuel ending at the comparison, at
   the branch and at the back edge, and with a comparison that
   overwrites its operand, comparing the frame, the position and
   the remaining fuel with the interpreter.
3. A test proves that each loop of the comparison commits a
   native region at the header the existing routes choose for
   it, enters it and leaves by the normal exit.
4. An operand of another type, a remainder of floats and a call
   to `cmp` each leave their loop on its present route with
   unchanged results. Tests of the audit refuse a 32-bit float
   operation, a vector instruction, a predicate outside the six
   and a call. Existing integer, boolean and float regions still
   enter native code with their present results.
5. Through the public CLI each loop of the comparison prints the
   same result with native code on, with it off and on the old
   engine at each size, and it decodes to the C program's bits.
   All 118 public file entries keep their routes, outputs and
   exits in both native modes. Cross passes.
6. The Results record what executes on the scored rows, the
   relative relocation counts of the installed runner and the
   engine image measured from the candidate and its base, the
   instruction counts of the integer, boolean and float vector
   routines beside the base's, the analysis call counts on the
   scored programs beside the base's, and the comparison of
   Decision 7.
7. One complete final.
