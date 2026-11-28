# ADR 0358: The replay fetches checker crates

Status: Proposed

Base: published bdd5d26e (ADR 0357).

## Problem

1. ADR 0357's final was the first to pass through
   `accepted_layout_drift`, and the public `final.sh
   --revalidate` command could not replay it. Reader mode runs
   with an empty Cargo home. Building the controller fetches
   only the controller's crates, and `build_guard_from_revision`
   then builds the structural checker, which has its own
   lockfile, with `--offline`. The build failed on syn 2.0.119.
2. ADR 0355's Control 4 supplied a prebuilt checker, so no
   control ran the public path. ADR 0357 was revalidated through
   the installed-controller entry point with cached crates, an
   exception its Results record.

## Decision

1. Before the offline build, the replay fetches the locked
   crates of the checker manifest and lockfile it extracted from
   the receipt-bound candidate tree, never from the working
   checkout, which may differ. The fetch is the only network
   step; the build stays `--locked --offline`.
2. A failed fetch refuses the replay with its own message. What
   the replay verifies does not change.
3. This fix lands before any further record claims
   `accepted_layout_drift`.

## Controls

1. A control runs the public `final.sh --revalidate` on a drift
   receipt from an empty Cargo home and passes, with the checker
   built from the candidate's tree.
2. The control refuses when the candidate's checker crates
   cannot be fetched. When the working checkout's checker
   differs from the candidate's, the replay still builds the
   candidate's.
3. Before signing, the public command passes on ADR 0357's
   FINAL-v1.
4. One complete final.
