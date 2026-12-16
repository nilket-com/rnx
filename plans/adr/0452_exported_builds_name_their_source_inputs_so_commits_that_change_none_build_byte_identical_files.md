# ADR 0452: Exported builds name their source inputs, so commits that change none build byte-identical files

Status: Proposed

Base: published 71a663ae (ADR 0451).

## Problem

1. Symptom. ADR 0448 twice tried to carry its scores to an
   amended candidate by comparing the installed runners after
   replacing the revision stamp: from 06fb663f to bda0b3a5,
   which changed only tests and their count pins, and from
   bda0b3a5 to b2651da1, which changed only two files of the
   final tool. Both comparisons failed on 26 LLVM symbol
   suffixes and the build ID, among other bytes, and each
   candidate was scored afresh. As the stamp stands, every new
   commit changes the installed runner, so a docs-only or
   harness-only fix to a candidate forces a new timing session
   on optiplex, and no score can ever carry to another commit.
   The first amendment also changed the visibility of a test
   module declared in
   `rune/crates/rune/src/modules/num/array/iterator.rs`, a file
   the release build compiles, so it would still be scored
   afresh under this record; the second is the case this record
   lets carry.
2. Measured cause in exports (inventory REPORT.md 58501db2,
   nano, 16 December 2026; Gemini accepted it as evidence).
   Exports of 71a663ae and of scratch commit 323dd242, which
   adds one blank line to a plan, were built cold, locked and
   offline with the pinned rustc 1.100.1. The engine image
   (29,319,064 bytes) and the file helper (17,160 bytes) are
   identical. The installed runner (62,993,424 bytes) differs in
   499 bytes: 37 of the 40 commit characters in `.rodata`, 442
   bytes in 26 `.llvm.` symbol suffixes in `.strtab`, and the 20
   build-ID bytes. Nothing else differs, `.text` included.
3. One path. `build.rs` validates the export proof in
   `tools/build_identity.rs` and emits `RNX_ENGINE_IDENTITY`,
   which `src/lib.rs` reads with `env!` for the second line of
   `rnx --version`. That constant sits in one ThinLTO module,
   codegen unit 15 of the rnx library, and the module's hash
   supplies all 26 suffixes. Rebuilding the scratch commit with
   only the base's revision in the build-script environment
   reproduces the base runner byte for byte, build ID included.
   The differences between bda0b3a5 and b2651da1 have the same
   form with no unexplained byte: each of the 26 suffixes is one
   digit longer, and alignment absorbs two of those 26 bytes.
4. Checkout builds. A plain Cargo build from a Git checkout,
   which the 0451 follower used, also embeds the project runtime
   revision (`REV` in the generated coordinates) and, in the
   nested engine, five generated Cranelift paths that include
   the target directory and a random `.stock-file-XXXXXX`
   directory. Changing the stamp alone cannot make those builds
   reproducible.
5. Consumers. The identity is printed by `version`, `--version`
   and `-V`; sent in the worker's ready message and compared
   exactly by the Jupyter kernel before it accepts a worker;
   asserted by `tests/release_metadata.rs` and
   `engine/launcher/tests/export-repro.sh`; checked as commit,
   Rune tree and clean state by the gate's development stage in
   `tools/final/src/fixed_route_stage.rs`; and read by rnx-bench
   followers. The installed-file cache, the project assembly
   cache and image packages key on hashes of their inputs, not
   on the version text.
6. Coverage today. The runner's dep-info lists the export proof,
   the generated coordinates, the engine image, the file helper
   and their digests, but no engine source path and not the
   lockfile; the build script's declarations name the export
   proof and `tools/build_identity.rs`, not the native inputs;
   and the nested engine build deletes its temporary target,
   dep-info included, when it exits. Rust writes dep-info after
   a build script has run, and neither dep-info nor a build
   script's declarations prove every file a build script reads.
7. Scope. This record covers the installed release build and the
   fixed-route builds inside the final, which use the export
   route, and the timing followers that come after it. Other
   builds keep their routes: a Git install as the README
   describes, the final's Jupyter debug builds, the standalone
   Cargo-home fixture of
   `engine/launcher/tests/export-cargo-home-repro.sh` and
   checkout builds, which keep their Git acquisition coordinates
   and their state. Making a plain checkout build reproducible
   is outside this record. Legacy baselines and approved gate
   anchors stay valid.
8. Hosts. Builds, the fixed-route gate, the corpus and the
   complete final run on nano. No kernel changes, so this record
   takes no timing.

## Decision

1. The runner names its inputs. Line two of `rnx --version`
   names two versioned, full-length digests: the source-input ID
   of the installed runner and the source-input ID of the engine
   image, with the provenance state. It no longer names a
   commit. A source-input ID is never printed, parsed or
   accepted as a Git commit, and the exact format is the design
   note's.
2. Provenance is one of three states, each built only by a
   private checked constructor: a verified export, a local
   checkout with its clean or dirty state, or unknown. A failed
   check is never reported as clean. A copy whose identity
   marker is unexpanded and that has no `.git` of its own is
   unknown and dirty. An expanded marker with a missing,
   damaged, crossed or mismatched proof refuses the build.
   Neither case ever starts a search of parent directories.
3. Manifests. Each artifact has a manifest declared in the tree
   before it is built, whose entries are classified. Source
   entries are files and directories whose bytes the build
   reads, native code, headers and scripts included. A generated
   file is covered by its producer and the producer's inputs,
   never by its physical output under `OUT_DIR`. Provenance-only
   entries, such as the export proof, go to the receipt and
   never into an ID. Locked external dependencies and the
   toolchain are bound by the recipe: the lockfile with its
   checksums, the toolchain pin, the target, flags, features and
   configuration.
4. The source-input ID is a domain-separated digest of the
   framed manifest and the recipe: for each entry in a fixed
   order, its normalized relative path, its type and mode where
   they matter, its length and its bytes. The installed runner's
   ID covers its own sources and the IDs of the engine image and
   the file helper, never their built bytes, and no artifact's
   ID covers itself. An ID never includes a random or physical
   path, the enclosing tree or the commit. The identity code is
   hashed in canonical form, with the archive's expanded marker
   restored to its literal token. Files outside every manifest,
   such as plans, integration tests and the final tool's
   sources, change no ID.
5. Coverage is proved in two passes. Before compiling,
   `build.rs` checks the manifests, and a missing, ambiguous or
   escaping entry refuses the build. After compiling and before
   any artifact is accepted, the installed export build checks
   each artifact's observed reads against that artifact's own
   closure: its manifest, the producers its generated entries
   name, the IDs of the components it covers under Decision 4,
   and its separately classified provenance and recipe inputs.
   Reads are observed in the outer compiler's dep-info, the
   nested engine's dep-info, captured before its temporary
   target is removed, and each build script's declared inputs;
   native inputs are observed independently of any manifest, in
   the C compiler's dependency output for sources and headers
   and in the explicit inputs of each invocation and producer. A
   read outside the reading artifact's own closure refuses the
   artifacts, even when another artifact's manifest lists the
   file, and no receipt is written.
6. The build receipt records one build event. Its provenance
   block holds the exact commit, the archive proof (commit, root
   tree and Rune tree) and the archive's hash; the rest holds
   both IDs, the recipe and the length and SHA-256 of every
   artifact. Only the installed build writes it, beside the
   artifacts and outside the measured files; other calls of the
   export wrapper write none. A receipt is trusted only after an
   independent check: the commit and trees match the expected
   Git objects, the archive is the canonical export of that
   commit, both IDs recomputed from the archive's inputs match,
   the artifacts match a build the verifier ran from that
   archive, and the installed runner's version line names the
   recomputed IDs and the verified-export state. Equal bytes
   never prove which commit built a copy.
7. Routes. The installed release build and the fixed-route
   builds inside the final use the export route
   (`tools/export-source.sh`,
   `engine/launcher/installed/build-export.sh` and
   `export-rustc.sh`), whose path mapping applies after Cargo
   chooses its hashes, and so do timing followers from this
   record on. The fixed-route development path's fresh, warm and
   shared builds carry the verified candidate receipt, kept
   outside caches that are deleted, or refuse reuse. The
   measured files stay the installed runner, the file helper and
   the engine image, and the capture rules are unchanged. No
   branch depends on the host name. Checkout builds keep their
   acquisition coordinates and say so.
8. The worker handshake keeps its protocol check and compares
   one worker compatibility ID: a projection of the runner's
   inputs, defined once for both the rnx and the Jupyter
   packages and independent of either package's default
   features. The kernel banner shows it.
9. The gate's development stage stops reading a commit from the
   installed version. It checks the candidate's receipt as
   Decision 6 states. The production gate, its anchor, its
   capture rules, legacy baselines and approved anchors are
   unchanged.
10. Carrying a score. A score carries to a new commit only when
    the scored receipt and a fresh receipt for the new commit
    are both verified as Decision 6 states and have the same
    IDs, the same canonical recipe and the same artifact
    records, differing only in their provenance block; the two
    builds' installed runners, engine images, file helpers and
    every separately used witness or observer are available and
    compared, equal in length and in every byte; and the
    baseline, benchmark and observer inputs, instrumentation,
    workload, host policy, limits and scoring method are
    unchanged. A patched observer is verified as its own input,
    a patch bound to its parent, never as a pristine export. A
    decision receipt links the original signed evidence by hash
    and names the check it reuses; both commits stay in the
    audit trail. Anything missing or different means scoring
    afresh. Carrying a score never skips a correctness check,
    the gate, the corpus or the final. Frozen followers and the
    development stage's inner capture reuse keep their own
    rules.
11. Digests. Zero-dependency std Rust; a persistent ID never
    uses `DefaultHasher`. The design note chooses between an
    in-tree SHA-256 tested against published vectors and
    `sha256sum`, which `build.rs` runs today only for
    verification pins and which would become a build-host
    prerequisite, and names the algorithm in the ID's version
    tag.

## Controls

1. Equality. Built cold on nano through the installed export
   route: the candidate and a scratch commit that changes only a
   plan; the candidate and a scratch commit that changes only a
   source file of the final tool; the candidate and a scratch
   commit that changes only `rune/README.md`; and the candidate
   exported at two physical paths under two enclosing
   repositories. Each pair gives an installed runner, engine
   image and file helper identical in every byte, and verified
   receipts with identical IDs, recipe and artifact records. The
   commit pairs differ only in the provenance block, and the
   same-commit pair may have identical receipts.
2. Change. A source change under `src/`, a Rune engine source
   change, a test-only declaration in a compiled source file, a
   native source, a generator template, a build script, the
   lockfile and a feature flag each change the source-input ID
   they cover; an engine image change changes the engine ID and
   the installed runner's ID.
3. Proof faults. An expanded marker with a missing, damaged,
   crossed or wrong-revision proof refuses the build; an
   unexpanded copy nested in another repository is unknown and
   dirty; no parent directory is searched.
4. Coverage. A planted file that the outer compiler reads and no
   manifest covers, a planted native input and a planted
   nested-build input left out of the manifest, a nested engine
   input covered only by the runner's manifest, an escaping path
   and an ambiguous entry each refuse the artifacts, and no
   receipt is written.
5. Handshake. Built from both packages with their default
   features, equal worker compatibility IDs connect; different
   ones and a protocol mismatch are refused with their errors.
6. The release metadata test asserts the new line and the
   agreement of its aliases. `export-repro.sh` and
   `export-cargo-home-repro.sh` run in full and keep their path,
   repository and fixture cases; `export-repro.sh` splits its
   planted changes, so docs-only equality and a real image
   invalidation are tested separately; the standalone Cargo-home
   fixture writes no receipt.
7. Gate. The development stage accepts a candidate with a
   verified receipt and refuses a forged receipt, a missing one,
   a stale runner whose hash is rewritten in its receipt and a
   source edited under an otherwise valid proof. Fresh, warm and
   shared development builds carry the receipt or refuse reuse.
   The production gate keeps its outcomes, and its headroom is
   checked with the new line.
8. Caches and packages. The installed-file cache, the assembly
   cache, image packages and the file-adapter parity check keep
   their keys and invalidation, with any new shared module or
   manifest added to their input lists.
9. Carrying. A verifier accepts a receipt pair with identical
   IDs, recipe and artifact records and unchanged measurement
   inputs, and refuses one differing byte in any artifact, a
   scored file that is missing even when the receipt fields
   match, a changed recipe, a changed measurement input, an
   unverified receipt and a patched observer presented as a
   pristine export. One complete final runs on nano.

