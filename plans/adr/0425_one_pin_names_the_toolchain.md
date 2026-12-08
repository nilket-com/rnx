# ADR 0425: One pin names the toolchain

Status: Proposed

Base: published 5807543f (ADR 0424).

## Problem

1. rnx and its Rune fork build with Rust 1.98.1. The current
   stable release is 1.100.1. The user asked to move to 1.100
   at a good time. ADR 0424 has just been published, nothing is
   in flight, and the following records (finals on strix, then
   the final's speed-ups) are best measured on the toolchain
   they will keep, so the move comes now.
2. The version is not named in one place. `rust-toolchain.toml`
   and `rune/rust-toolchain.toml` pin it, but about 70 live
   files spell it again:
   - in the final, `"+1.98.1"` arguments and `TOOLCHAIN`
     constants across `tools/final/src` (bootstrap, catalogue,
     contracts, controller, cross, file-adapter-parity, the
     fixed-route stage and drift check, scheduler, selection,
     stage, suite comparison), `final.sh` and the clean-build
     scripts;
   - the final's tests and their witness fixtures under
     `tools/final/tests/witness`;
   - `rune/tools/xtask` and its column scripts, the launcher's
     export reproduction scripts, `tools/column`,
     `tools/profile_recipes.py`;
   - generated evidence that quotes the standard library by
     version: `tools/polars-gen/releases/0.55.2-joins.toml`,
     `adapters/polars/surface.json`.
   Changing the version today means editing every one of them
   by hand, and a missed one silently builds with the old
   compiler or fails late in a final.
3. The fixed-route gate builds its base with a hard-coded
   1.98.1. Its instruction counts are exact, so a new compiler
   moves them even when the source does not change. The record
   has to say in advance how that shift is judged.

## Decision

1. The root `rust-toolchain.toml` is the one build selector and
   names 1.100.1 with its current components and profile. Every
   live build, test, final stage and script that selects a
   stable toolchain reads the version from it: Rust through one
   function or constant generated or read from the file, shell
   and Python by reading the file. `rune/rust-toolchain.toml`
   stays as a mirror, because the fork is also built on its own,
   and a control requires it to equal the root pin. The
   implementer reads the call sites and designs the mechanism.
2. A selector and a recorded version are different things. A
   selector chooses the compiler and must come from the pin. A
   recorded version is evidence of what ran: a receipt field, a
   generated surface, a citation of standard library source. It
   records the toolchain actually used, read from that toolchain
   or from the pin at generation time; none is edited by hand to
   a new literal.
3. The Polars generator's inputs that cite standard library
   source by version, the `std_facts` citations in
   `tools/polars-gen/releases/0.55.2-joins.toml` and the
   `TrivialClone` citation in
   `tools/polars-gen/src/families/protocols.rs`, are refreshed
   against the verified 1.100.1 standard library source, or
   generated from it, and then the Polars surface is
   regenerated. The compile-time fact checks stay. Any semantic
   change in a cited fact or in the generated surface beyond the
   version text is listed in the Results.
4. A live-file control rejects a hard-coded stable toolchain
   selector anywhere outside the pin. It allows the verified
   Rune mirror; narrowly identified evidence fields of Decision
   2, including the refreshed Polars citations of Decision 3,
   the generated surface and the xtask supplemental manifest if
   it records rather than selects; and an explicit list of
   historical paths (`plans/`, dated receipts, probe evidence
   that documents what was run), each with its reason.
   Historical records keep their text.
5. Unchanged: the dated nightlies (the documentation nightly
   2026-09-20, the no-std nightly 2026-09-01 and Miri's),
   `rust-version` 1.95, edition 2024, `Cargo.lock` and every
   dependency. If a locked dependency fails on 1.100.1, the
   record stops and reports it rather than upgrading it. New
   compiler and Clippy warnings are fixed in the code, not
   allowed wholesale; an `allow` needs a one-line reason at its
   site. Formatting changes from the new rustfmt are applied. No
   behavior changes: every suite, the corpus in both native
   modes and the parity cases keep their outcomes.
6. Each side of a comparison is built with the toolchain its own
   commit pins: the gate's anchor, per-record base and
   candidate, the paired builder, and suite-map and
   suite-compare. Each role is bound in its receipt to its own
   source, compiler, build recipe and image digests. The common
   measurement inputs (meter, policy, kernels, sizes, modes,
   bands) stay checked equal across roles, and the scorer
   accepts unequal build recipes only when each matches its
   role's commit pin. A candidate's pin can neither retag a
   cached base image nor change the anchor.
7. Cumulative scoring stays against the approved anchor capture
   48fe3b15, built with 1.98.1, in both gate runs and in the
   complete final, so every cumulative result after this record
   includes the compiler shift. If the anchor is incompatible
   with the new rules or unavailable, the stage stops; it does
   not recapture the anchor on a cache miss.
8. The gate's codegen policy, declared before measuring. The
   gate runs twice on the candidate:
   - Source-only: 5807543f's build pin is overridden to 1.100.1
     for the per-record comparison only, so per-record isolates
     the source change and must pass all 32 rows under the
     existing bands; any difference beyond the pin, regenerated
     files and warning fixes is a finding. Its cumulative rows,
     against the 1.98.1 anchor, include the compiler shift and
     are reported.
   - Toolchain shift: the ordinary gate, base on its own 1.98.1
     pin and candidate on 1.100.1, under the existing bands. The
     Results report every row's delta.
   If any row of either run fails its band, the record stops and
   goes to the user with the table. No band is widened and no
   anchor is recaptured without the user's ruling.
9. Out of scope: the linker pin, finals on strix and the
   14-token cap (the next record), and the final's speed-ups.
   1.100.1 is installed through rustup with the pin's
   components. 1.98.1 stays installed on every host that runs
   the gate for as long as the anchor's commit pins it, since
   the anchor is built with its own pin. One candidate, the two
   gate runs of Decision 8 and one complete final on 1.100.1
   under the 5,100-second deadline in
   `plans/impl/0338-final-limits.json`. The Results compare the
   final's wall time, CPU time, memory peak and build bytes with
   0424's FINAL-v1.

## Controls

1. The live-file control of Decision 4 with its allowed evidence
   fields and historical list, and a control that the two
   `rust-toolchain.toml` files agree.
2. A selection control on scratch copies, with no second
   toolchain build: varying the base's and the candidate's pins
   independently changes only the toolchain of the matching role
   in the final's bootstrap and stage recipes, the gate, the
   paired builder, suite-map and suite-compare, xtask and the
   scripts; the source-only override applies to the per-record
   base only; a candidate pin change cannot retag a cached base
   image or alter the anchor; an incompatible or missing anchor
   stops the stage.
3. rnx and the Rune fork build with `--locked` on 1.100.1, and
   fmt and Clippy pass as configured today.
4. Both gate runs of Decision 8, with receipts, the source
   commit and the runner's SHA-256.
5. The refreshed citations and regenerated evidence of
   Decisions 2 and 3, and their difference against the base.
6. The Rune suite, the corpus in both native modes and one
   complete final pass.
