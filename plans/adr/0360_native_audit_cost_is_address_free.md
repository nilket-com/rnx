# ADR 0360: Native audit cost is address-free

Status: Proposed

Base: published fc1ac579 (ADR 0359).

## Problem

1. The next Bytes record, a local byte string's length, failed
   its final on one cumulative row: native-on vec_iter_i64 total
   setup rose 590 instructions past its allowance. Every
   native-on total row's setup delta was five loader relocations
   (60 instructions) plus the self cost of glibc's `memcmp`;
   nothing else changed. That record is parked unpublished and
   returns after this one.
2. The dominant caller is the existing machine-code audit,
   `experimental_native::audit::machine`, which searches
   Cranelift's VCode listing with string `contains`,
   `starts_with` and `ends_with`. For short inputs glibc's
   `memcmp` takes a slower path when an operand lies near the
   end of a page, so the same searches cost a different number
   of instructions when the audit's literals or the listing move
   in memory.
3. An unrelated edit moves the engine's read-only data. On the
   same measured source, the candidate's setup delta was +2,070
   in the pre-sign screen and +24,403 in the final, and +20,723
   against +125,563 on Permute. The gate measured layout, not
   work, and any record that moves read-only data can pass or
   fail a native-on setup row by chance.

## Decision

1. The audit's searches of fixed short text use comparisons
   whose executed instruction count does not depend on where the
   listing or the literals sit in memory.
2. The audit's observations, ordering, findings, refusals and
   messages do not change. What it checks does not change.
3. The bands, the gate tools and the policy do not change. Each
   protected source transition is confirmed before signing.
4. The record must pass the ordinary per-record and cumulative
   bands and every other check. A red row stops the record for
   review; there is no tuning loop.

## Controls

1. For every listing the audit sees on the scored fixtures and
   in the existing audit tests, including each refusal, the new
   searches give the same report or finding as the old ones.
2. A control runs the audit on one listing placed at several
   page offsets, including within 32 bytes of a page end, with
   the literals moved too, and shows the same executed
   instruction count each time.
3. The Results record the native-on setup deltas, measured from
   the candidate and its base, and attribute them.
4. One complete final.
