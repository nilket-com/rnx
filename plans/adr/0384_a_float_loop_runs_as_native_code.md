# ADR 0384: A float loop runs as native code

Status: Proposed

Base: published ee8da271 (ADR 0383).

## Problem

1. The premise of the language is numerics as fast as C with
   nothing imported. A pilot on the published 0382 runner, one
   run per cell on nano, put a 200-million-step integer loop at
   0.39 s with native code, 8.42 s without and 0.11 s in C built
   with gcc -O2. The same length of float recurrence, `s += x *
   x + 0.5 * x; x += 0.001`, took 12.03 s with native code,
   12.95 s without and 0.10 s in C. These figures show scale and
   are not a measurement protocol.
2. The interpreter already computes float arithmetic, and float
   add and multiply cannot fail. But a native loop region admits
   only integer, boolean and unit values. Its type analysis,
   entry guards, exit commit, simulator, emitter and audit have
   no float, so one float instruction keeps the whole loop
   interpreted.
3. Codex's boundary report puts the scalar float loop first
   among five steps: this record, a packed numeric array in std,
   native indexed loads from two arrays, script access to the
   existing column kernels, and reductions. Each is its own
   record with its own baseline. ADRs 0218 and 0219 were
   withdrawn over column kernels and do not bear on a scalar
   region.

## Decision

1. Within the existing eligibility and resource limits of a
   region, a loop whose control is integer and whose float
   values are all proven floats becomes a native region when its
   float instructions are literals, copies, addition and
   multiplication, including the compound assignments that lower
   to them. The pilot recurrence is such a loop and must enter
   native code at its own loop header and leave by its normal
   exit.
2. Every other float operation, and a slot whose type is a float
   on one path and something else on another, keeps that loop
   interpreted as today. A region of integer, boolean and unit
   values that is native today stays native with its present
   results.
3. Native float results equal the interpreter's. Operations run
   in source order with no fused multiply-add and no
   reassociation. Every result that is not a NaN is equal bit
   for bit, including signed zeros, subnormals and infinities.
   Arithmetic yields a NaN exactly where the interpreter's does,
   compared by class as in ADR 0235. A value that is only
   carried, by a literal, a copy or the write back at an exit,
   keeps every bit, a NaN's payload included.
4. A float slot is guarded at entry like an integer slot: a slot
   holding any other type leaves the loop to the interpreter
   with nothing changed. Every exit, including a zero-trip loop,
   a bailout and fuel running out in the middle, leaves the same
   slots, the same types, the same remaining fuel and the same
   resume or error position as the interpreter would. A
   cancellation pending when the loop is reached refuses entry
   and is taken at the interpreter's charge point, as today. No
   new interrupt mechanism is added.
5. This is region work only. No new opcode, engine value or
   payload variant, and no new dependency. The audit keeps its
   memory, trap and call restrictions and admits only the new
   typed arithmetic and the register and buffer conversions it
   needs; the Results name each admitted instruction. The
   simulator, the emitter and the audit change together.
6. No public file entry changes route, output or exit in either
   native mode.
7. The record carries a committed comparison of the pilot
   recurrence against the equivalent C loop that one command
   reproduces from the commit. It names both sources by hash,
   runs the ordinary installed release runner with an explicit
   work budget, forbids contraction and reassociation on the C
   side, and records the compiler and the CPU. At every loop
   length the two programs' results are equal as decoded float
   bits. Several lengths separate start-up from cost per step,
   and repeats are interleaved on a quiet host. The base and the
   candidate are measured by the same harness. Native entry is
   checked apart from the timed runs. Sources and method are
   committed; raw timings stay in receipts outside git.
8. The loop lengths, the repeat and interleave method and the
   estimator of cost per step are fixed before the baseline is
   measured. Claude and Codex then fix in writing the threshold
   and the ratio it scores, before the candidate is measured.
   The Results quote the threshold, the baseline and the
   outcome. Missing it stops the record for review; no speed
   relative to C is claimed otherwise.
9. This record adds executed behavior, so it must pass the
   ordinary per-record and cumulative bands and every other
   check. A red row stops the record for review; there is no
   tuning loop.

## Controls

1. Tests compare the interpreter, the simulator and native code
   with one another on each admitted float instruction, on
   values that enter the loop and values made inside it:
   operation order, signed zeros, subnormals, infinities, NaN by
   the rule of Decision 3, and an input whose fused multiply-add
   differs from the separate multiply and add.
2. A test proves that the pilot recurrence commits a native
   region at its own loop header, enters it and leaves by the
   normal loop exit. A route printed by the CLI is not enough.
3. Tests cover each exit of Decision 4, a wrong type at entry
   for each guarded float slot and a cancellation pending at
   entry, comparing slots, types, remaining fuel and the resume
   or error position with the interpreter.
4. Another float operation and a slot that is a float on one
   path only each leave their loop interpreted with unchanged
   results. An existing native region of integer, boolean and
   unit values still enters native code and gives its present
   result.
5. Through the public CLI the pilot recurrence prints the same
   result with native code on, with it off and on the old
   engine, at each loop length of the comparison, and that
   result decodes to the C program's bits. All 118 public file
   entries keep their routes, outputs and exits in both native
   modes. Cross passes.
6. The Results record what executes on the scored rows, the
   relative relocation counts of the installed runner and the
   engine image measured from the candidate and its base, and
   the comparison of Decision 7.
7. One complete final.
