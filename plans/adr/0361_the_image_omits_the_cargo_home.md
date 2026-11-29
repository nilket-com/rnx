# ADR 0361: The image omits the Cargo home

Status: Proposed

Base: published 11a26320 (ADR 0360).

## Problem

1. The installed engine image is built through
   `engine/launcher/installed/export-rustc.sh`, which remaps the
   source, target, temporary and nested-build roots to fixed
   names. It does not remap the Cargo home, so the physical path
   of every dependency source the image names stays in its
   read-only data. On fc1ac579, 414 strings in the image's
   loaded `.rodata` held that path.
2. A pre-sign screen and a final use different Cargo homes. The
   same revision then builds different image bytes, and ADR
   0360's investigation found the two runs' base images
   differing by 8,192 bytes of `.rodata`. Code whose cost
   depends on layout then measures differently on the same
   source, so a screen cannot predict its final.

## Decision

1. The export build remaps the Cargo home's dependency-source
   roots, registry and git checkouts, to fixed names, as it
   already does for the source, target, temporary and nested
   roots.
2. The bands, gate tools and policy do not change.
3. The record must pass the ordinary per-record and cumulative
   bands and every other check. A red row stops the record for
   review; there is no tuning loop.

## Controls

1. Building one revision's engine image twice, with Cargo homes
   at paths of different lengths and everything else equal,
   gives byte-identical images, and neither contains either
   Cargo home path.
2. The same build with the published wrapper gives different
   images, so the control detects the defect.
3. One complete final.
