# ADR 0366: A native build is not copied

Status: Proposed

Base: published 8b3cb263 (ADR 0365).

## Problem

1. The next Bytes candidate, which returns a byte string clone,
   failed one per-record row: shared_rows native-on T setup rose
   29 instructions at both sizes, 17 of them loader cost,
   leaving a residual of 12 against an allowance of 11. Every
   other row passed, and no Rune function changed its self cost.
2. The whole residual is one existing call: a 272-byte memcpy
   charged to `PreparedInvocation::invoke`, whose alignment loop
   ran once more because its destination moved to a different
   stack alignment. The 272 bytes are `ProgramRegions`, the
   bookkeeping that `cache::build` returns by value on a native
   cache miss and that checkout moves into its publication.
3. Because that copy's cost depends on where a frame happens to
   land, any record that shifts a frame can move setup on
   shared_rows, whose allowance is the smallest. ADR 0355
   rightly keeps setup failures red, so the fix is to remove the
   copy, not to widen an exception.

## Decision

1. A successful native build finishes into the program
   descriptor already reserved for it before `cache::build`
   returns, and checkout's publication hands that existing owner
   on. The 272-byte by-value handoff from build to checkout
   disappears, and no equivalent temporary or copy appears
   elsewhere on the build or publication path.
2. Unchanged: which descriptor variant is chosen, every
   allocation and charge including the unreserve for an empty
   program, the program without regions, cache hits and
   checked-out programs, unwind cleanup, and the layouts of
   `ProgramDescriptor` and `ProgramRegions`. Build and
   compilation stay outside the cache borrow. No new box or
   clone.
3. No change to the executor's entry or to any protected
   selector is expected; if the implementation needs one, it is
   confirmed before signing and declared in the fixed-route
   policy.
4. No case changes its route, output or exit.
5. The record must pass the ordinary per-record and cumulative
   bands, with no exemption, and every other check. A red row
   stops the record for review; there is no tuning loop.

## Controls

1. Tests cover loaded Loops, Recursion and Methods programs and
   an empty one; cold, warm and reentrant checkout; a failed
   reservation; and cleanup on unwind, with allocations and
   charges equal to the base.
2. The paired engine images and call-edge profiles show the
   272-byte handoff gone from its caller, and no new copy of
   comparable size on the build or publication path.
3. The Results record the per-fixture setup and execution deltas
   as measured, not assumed.
4. One complete final.
