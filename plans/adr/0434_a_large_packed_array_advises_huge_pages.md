# ADR 0434: A large packed array advises huge pages

Status: Proposed

Base: published 300f59af (ADR 0433).

## Problem

1. Every `std::num::Array`, F64, I64 or Bool, gets its storage
   from `Array::reserve` in `packed_array.rs`, which reserves an
   exact `Vec` with no advice to the kernel. On a host whose
   transparent huge pages are `madvise`-only, as on strix
   (`enabled` and `defrag` both `madvise`), such a buffer is
   backed by 4 KiB pages: a 100,000,000-element F64 array spans
   about 195,000 of them, each first touched through a fault,
   and each streaming pass walks its 800 MB through 4 KiB
   translations.
2. ADR 0227 already advises `MADV_HUGEPAGE` for column buffers
   of at least 4 MiB through the safe `advise_huge_capacity`
   helper in `experimental_column_primitives.rs`, which cut a
   100M F64 output's faults from 195,313 to about 620–1,140.
   Packed arrays never took that route.
3. During ADR 0433's measurement work, the same e193a506 runner
   with huge-page-backed allocation forced through the C library
   (`GLIBC_TUNABLES=glibc.malloc.hugetlb=1`) used about 6.7%
   fewer user-mode cycles over 88 passes of `fused` at
   10,000,000 elements than in separate default sessions, and a
   mapping witness showed 224 of 229 MiB huge-page backed
   against none by default. Those were separate sessions with a
   different mechanism, so they establish neither the cause nor
   the effect of an engine change. User-mode cycles also exclude
   the kernel time that first-touch faults cost.
4. A first plan for this record (613b4ea1, unpublished) called
   the helper unchanged. Its A/A passed, its prototype 8ee4df96
   ran `100M build only` at a median 0.6379 of the base with all
   seven programs between 0.570 and 0.707, and its witness
   showed the 800 MB array huge-page backed with minor faults
   falling from 196,731 to 2,560. Its candidate 728ea88f failed
   the fixed-route gate: 16 of 32 per-record and 31 of 32
   cumulative rows passed. All 16 failing per-record rows, the T
   rows at both sizes, had a measured loader or dispatch delta
   of 5,145 instructions, and the one failing cumulative row was
   `shared_rows`/on setup, 4,157 instructions against 11
   allowed. The launcher and the engine library of that
   candidate each import exactly two dynamic symbols the base
   lacks, `getpagesize` and `madvise`, both bound eagerly at
   load, and three more relative relocations; the imports are
   the leading explanation of the per-record delta, though that
   pair does not isolate their individual cost. The column
   helper had never been reachable from rnx, so ADR 0227 never
   paid it. Both base objects already import `sysconf` and
   `syscall`.

## Decision

1. In builds with the `execution` feature, where
   `experimental_column_primitives` is compiled,
   `Array::reserve` calls `advise_huge_capacity` on each newly
   reserved buffer, F64, I64 or Bool, before any element is
   written; the threshold applies to the buffer's byte capacity,
   so a Bool array is advised from 4 MiB of bits. Builds without
   `execution`, legacy and no-std included, keep today's
   allocation. The helper's 4 MiB threshold, its platform gate
   (Linux, not Miri, x86, x86_64, arm, aarch64 and riscv64), its
   page-aligned interior, its pointer-range and page-size
   failure checks and its best-effort, result-ignored advice are
   ADR 0227's and are unchanged; every other platform keeps a
   no-op. On Linux GNU x86_64 with 64-bit pointers, the measured
   ABI, the helper takes the page size from
   `sysconf(_SC_PAGESIZE)` and issues the advice through the C
   library's variadic `syscall` with `SYS_madvise`, entry points
   the base already imports, so the launcher and the engine
   library import no dynamic symbol the base lacks; the other
   advised Linux ABIs, x32 included, keep ADR 0227's
   `getpagesize` and `madvise` wrappers, and no hand-maintained
   table of system call numbers is added. The existing `extern`
   declarations and their safety comments are updated to the C
   library's `long` and variadic signatures. No array element,
   length, capacity, kind, error or allocation failure changes,
   and no new unsafe block, `extern` block or dependency is
   added.
2. Nothing else changes: no generated code, region, entry,
   store, staging or tile, and no other allocation. Buffers
   below 4 MiB, including every array below 524,288 F64 or I64
   elements, are not advised.
3. Feasibility comes from the first plan and carries over: its
   frozen comparison and scoring rule (freeze
   `0079c0fb707223777b81e7f546722587cb87eab3d6b79cd4e09bf695851aaf6f`,
   rnx-bench follower f5bc9762), fixed by hash under plan
   613b4ea1 before any engine edit: the whole-process wall time,
   from launch to exit, of the rnx-bench `100M build only`,
   `100M sum`, `100M dot`, `100M filtered sum`, `100M axpy`,
   `100M fused` and `100M cumsum` programs of rnx-bench 9fe62ec,
   with their exact outputs, on idle strix CPU 4 with the
   production-default allocator and no `GLIBC_TUNABLES`, eleven
   balanced paired rounds per program in a frozen workload and
   role order, with both roles' caches warmed equally outside
   timing, the base 300f59af revision and its installed-runner
   SHA-256, the build recipe, the driver, the bands and the stop
   rules; and its A/A of the base against itself over all seven
   programs, whose medians lay between 0.99848 and 1.00132
   against a band of 0.97 to 1.03 (receipt
   `283f1cc5d4edf29f2dd141ff6348156a5bf304daa4cb4ee03d97754cbc7b8b1b`).
   The prototype of Problem 4 is cited as historical feasibility
   of the same advice. The replacement candidate is bound to its
   own revision and installed-runner SHA-256 before its first
   timed observation, and its receipts record both roles and
   every individual ratio. It must pass, in this order: the
   frozen witness on untimed `100M build only` runs of the base
   and the candidate under the same cache and allocator
   settings, in which the array's mapping, sampled while the
   allocation is live, shows its resident and huge-page-backed
   bytes, huge-page backed with the change and not without it,
   and the minor faults of the workload, including its execution
   helper and excluding any tracer, fall, counted in separate
   matched invocations if sampling would disturb them; the
   import check of Control 4; one scored fixed-route gate with
   its bands unchanged; and one fresh comparison session against
   the base that clears the limits, a median paired
   candidate-over-base ratio of at most 0.95 for `100M build
   only` and at most 1.03 for each of the other six programs. A
   failure stops the record with no final. The Results also
   report, unscored, the `fused` user-mode cycle slope at
   10,000,000 elements with ADR 0433's protocol, and the 100M
   rows against Scala's published numbers.
4. No new engine value, payload variant, storage layout, sealed
   entry or dependency. Every fixed-route row keeps its bands,
   and any changed pinned function is confirmed in writing as an
   exact pair before the gate is scored. One candidate, one
   scored gate.

## Controls

1. The carried A/A, the witness, the comparison and the limits
   of Decision 3, in the Results, with the first candidate's
   gate failure.
2. Array contents, lengths, capacities and errors are unchanged:
   the existing packed-array tests pass, and a test reserves F64
   and I64 arrays just below, at and above the 4 MiB threshold,
   and Bool arrays of 8(B−1), 8(B−1)+1, 8B−1, 8B and 8B+1 bits
   for B = 4,194,304 bytes, which request B−1, B, B, B and B+1
   bytes, and checks capacity against the actual reservation,
   length, the last logical bits and zero tail padding after
   advice and after filling.
3. Miri runs the packed-array tests, with small Bool padding
   cases, with the advice compiled out; a build without
   `execution` and a no-std build still compile; and a check
   build for a real non-Linux target with `execution` enabled,
   its target installed before the run, compiles the no-op.
4. For each exact release artifact, the launcher and the engine
   library, the versioned undefined dynamic symbols of the
   candidate equal the base's.
5. The corpus passes in both native modes, and every prefix's
   CLIF and VCode match their published captures.
6. One complete final on strix.
