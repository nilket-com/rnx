# ADR 0427: The complete final runs on strix

Status: Proposed

Base: published 22dd8249 (ADR 0426).

## Problem

1. The complete final runs on nano: an i7-14700 with 28 threads
   and 61 GiB. ADR 0407 Decision 1 fixes its jobserver pool at
   exactly 14 tokens (`SCORED_POOL_WIDTH` in
   `tools/final/src/controller.rs`), because memory binds there.
   0426's final took 3,528.1 s against the 5,100 s limit, and
   its longest stages were `rune-suite` (1,857.8 s) and
   `file-adapter-parity` (1,481.7 s).
2. strix has 32 threads and 123 GiB. On 2026-12-07 the user
   directed that finals move there. It has never run a final or
   a measurement build, for these reasons:
   - Its operator Cargo config links through clang and mold 3.
     The final already refuses a build area under a Cargo config
     ancestor, so today it would refuse to start on strix.
   - It lacks Rust 1.100.1, nightly-2026-09-20, Valgrind 3.27.1
     and the Jupyter client environment, and its rustup proxy
     hash differs from the one the clean entry checks.
   - The fixed-route measurement key binds the literal CPU model
     and flags, so the published anchor, captured on nano, does
     not apply there.
   - Receipts, the docs successor and gate publications record
     absolute paths on the host that ran them.
3. strix has a known hardware fault. In October its logical CPU
   8, which shares a core with CPU 9, returned wrong addresses
   under load. `cpu8-offline.service` took CPUs 8 and 9 offline,
   but both were brought back online on 2026-12-02. No segfault
   or machine-check error has been logged since 2026-10-19.

## Decision

1. Qualified host. A strix publication final runs in a service
   whose effective CPU set excludes CPUs 8 and 9, whether they
   are online or not. The final verifies that set from inside
   the service, including children, and records the CPU model,
   microcode and frequency cap. It reads the boot's kernel
   journal (`journalctl -k`) over the run. An unreadable
   journal, an unenforced CPU set, or a new machine-check,
   hardware-error or CPU-fault record fails the run. strix has
   no EDAC memory controller (non-ECC); the receipt records EDAC
   as absent rather than failing.
2. Explicit native recipe. The final builds in a short, private,
   canonical root outside any operator Cargo config ancestor,
   with fresh HOME and CARGO_HOME and a controlled environment
   that refuses linker and flag overrides. It keeps today's
   recipe: rustc's own driver route to its bundled LLD and the C
   helper's `cc` route. It pins and records the exact Rust
   distribution, `cc`, linker and native inputs through
   bootstrap, archive builds, nested Cargo and the C helper.
   Before any explicit linker flag is added, the implementer
   verifies the effective invocations and the 0426 reference
   bytes. No global `linker = rust-lld`.
3. Host verifier. A committed, read-only verifier runs before
   Cargo bootstrap on any host. It checks the exact rustup
   proxy; every toolchain the candidate, the baseline, the
   anchor and the Clippy history select, with their components
   (on today's pins: 1.100.1, 1.98.1, nightly-2026-09-01 and
   nightly-2026-09-20); Valgrind 3.27.1 with callgrind, vgdb and
   preload; the Jupyter client Python and its imports; the
   loader-cache seed; kernel namespace support; the content
   hashes of the measurement tools and native libraries; and the
   run and receipt devices' capacity. It fails on a missing or
   differing input. It builds nothing: the live kernelspec probe
   uses the final's own rnx and rnx-jupyter and stays in
   `jupyter-kernel`. Provisioning strix is a separate, recorded
   operator step, and the verifier installs nothing. Every stage
   runs on the host that runs the final.
4. Anchor per host. The published nano anchor stays as it is for
   nano. A standalone qualification imports the published anchor
   build (48fe3b15 on Rust 1.98.1) through its publication index
   and artifact hashes, captures those exact payloads in the
   qualified strix context with the unchanged frozen measurement
   inputs, and compares the raw accounting of all 32 (kind,
   mode, size) rows, including every setup and execution lane
   and the output and route witnesses, with the frozen nano
   capture, exactly. The existing scorer derives and checks the
   per-record and cumulative values from that evidence. The
   result is proposed evidence. A separately authenticated
   approval then binds the exact strix receipt and artifact
   digests, the original anchor publication, the host profile,
   the tools and the policy, before the first strix publication
   final; the current gate cannot bootstrap a missing approval.
   A mismatch blocks strix publication and goes to the user with
   the affected rows and functions. Exact equality is the
   admission rule, not a promised outcome: glibc picks `memcpy`
   and `memcmp` variants by CPU. Both hosts have AVX2, ERMS,
   FSRM and MOVBE and byte-identical glibc, libm, loader and
   libgcc, but their model strings differ and only nano
   advertises TME. No new CPU masks, no wider bands, no
   automatic recapture after a miss, and no retagging of the
   nano CPU recipe. A rejected qualification leaves the original
   evidence and nano's publication path unchanged.
5. Pool width per host. nano's scored profile stays at exactly
   14. strix derives its width with the existing rule, the
   minimum of the effective CPU set and the memory headroom at
   2.75 GiB per token after a fifth is reserved; that gives 30
   on the qualified CPU set. The strix profile is qualified at
   30 and refuses a service that cannot supply it. The 5,100 s
   and disk limits stay. Wall-time comparisons are made on the
   same host and width.
6. Orchestration. Signing and pushing stay on nano. strix
   receives the signed plan, the implementation and the
   published-main baseline through the authenticated repository
   or a verified bundle, and checks signature, parent and
   current main before it starts. nano starts a dedicated strix
   service over SSH and waits for it to exit. The run-area
   lease, ownership and cleanup stay on strix.
7. Receipts come home. After nano signs the Results, the docs
   successor runs on strix against the retained final. strix
   transfers a digest-bound, immutable receipt set to nano: the
   final, the successor, the host profile and unit, cleanup, and
   all reachable fixed-route and anchor evidence, with the
   original JSON bytes. Readers resolve paths through one
   canonical evidence namespace, or explicit path resolution
   with a relocation test. nano revalidates the transferred
   final and successor before publication. strix keeps its
   next-baseline index.
8. Two-host control. Before strix becomes the publication host,
   the candidate is built from clean targets on both hosts, and
   both finals measure with the same effective paths, path
   lengths and launch context, since a path's length can change
   measured instructions. A committed, versioned comparison
   contract checks them, reusing the existing parsers and scorer
   with a strict comparison. It first validates each host
   profile and the original receipt bindings. Must be equal: the
   engine image, file helper and installed launcher bytes; every
   fixed-route per-record, cumulative and outer-dispatch count
   in both modes, with no tolerance, including
   `numeric_calls`/on/1, where `rnx-final compare` allows 16 Ir;
   the 113 selected stage names, terminal statuses and exits;
   and the retained semantic outcomes, such as test and ignore
   inventories, native contract outcomes, parity outputs and the
   Jupyter probes. Normalized, by field: host and CPU identity,
   pool width and affinity, unit names, run-local paths and IDs,
   timestamps, and resource measurements. A field outside the
   contract, or an unexplained difference, fails the
   qualification. If a required check fails, nano stays the
   publication host.

Bend of "one complete final per candidate", agreed by Claude and
Codex: Decision 8 needs one complete final of the same candidate
on each host. The nano final is the reference for the control;
the strix final is the publication final. Neither is a rerun.

Out of scope: the stage set, the bands and the anchor's counts;
the final's own speed-ups (ADR 0428); any stage split across
hosts. The strix final must finish under 5,100 s
(`plans/impl/0338-final-limits.json`). The Results report both
finals' wall time, CPU time, memory peak and build bytes against
0426 FINAL-v1.

## Controls

1. The CPU-set control, run first on the real strix unit before
   any other provisioning: a service whose CPU set includes CPU
   8 or 9, or that can't read the boot's kernel journal, fails
   before Cargo bootstrap, and an injected hardware-error record
   fails the run. If the real unit can't enforce the set or read
   the journal, that blocker comes back before any tool is
   installed.
2. Hostile configuration: a planted operator Cargo config, a
   `RUSTFLAGS` or linker override and a substituted linker on
   `PATH` each fail the run or leave the recorded invocations
   and output bytes unchanged.
3. The host verifier: each missing or differing input fails
   before Cargo bootstrap, on both hosts.
4. The strix anchor qualification receipt, its exact comparison
   with the frozen nano capture in both native modes, and its
   separate approval. A missing approval refuses a strix
   publication final.
5. Pool width: nano still selects 14; strix selects 30 and
   refuses a narrower service.
6. Receipt transfer: a missing or replaced file, a wrong host or
   baseline, and a wrong prior digest each fail nano's
   revalidation. A relocated receipt set revalidates.
7. The two-host control of Decision 8, with tests showing that
   the contract fails on a one-count difference in any row,
   `numeric_calls`/on/1 included, and on a field it does not
   name.
8. The gate and corpus on the candidate, the nano reference
   final and the strix publication final pass.
