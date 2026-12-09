# Implementation plan 0427: The complete final runs on strix

Status: Proposed

Paired ADR:
../adr/0427_the_complete_final_runs_on_strix.md.

1. Before designing, read `tools/final/clean/entry.sh`, the
   controller's pool derivation and environment checks,
   `no_cargo_config`, the fixed-route anchor import, key and
   approval rules, the docs successor and gate publication
   readers, and `engine/launcher/installed/link.sh`. The design
   is the implementer's, within the decisions. Add no Python
   file to rnx.
2. First, prove on the real strix unit that the CPU set excludes
   CPUs 8 and 9 and that the service can read the boot's kernel
   journal (Control 1). If it can't, stop and report the blocker
   before installing anything. Then build the qualified-host
   checks (Decision 1), the explicit native recipe (Decision 2)
   and the host verifier (Decision 3). Verify the effective
   linker invocations and the 0426 reference bytes on nano
   first: nano's engine image and file helper digests must not
   change.
3. Provision strix as a recorded operator step: the approved
   rustup proxy, Rust 1.100.1 and 1.98.1, nightly-2026-09-01 and
   nightly-2026-09-20 with their components, Valgrind 3.27.1,
   the Jupyter client environment and the loader-cache seed. The
   verifier must pass on both hosts. Touch nothing on strix
   outside the user's home and the final's run root, and do not
   change CPU online state.
4. Build the per-host pool profile (Decision 5), the SSH
   orchestration (Decision 6) and the receipt transfer and
   revalidation (Decision 7).
5. Run the standalone strix anchor qualification (Decision 4)
   before either expensive final, and hand in its proposed
   evidence with the candidate. The approval binds the exact
   qualification receipt and artifact digests in a file of the
   implementation. Both reviewers check it against the receipt,
   and my signature on the implementation authenticates it. A
   mismatch stops the record and goes to me for the user, with
   the affected rows and functions.
6. Before hand-off, follow the 0426 order: warm direct
   reproduction, `--quality-only` green, the scoped stages the
   change touches, the final's own tests, preflight on the
   signed plan, and the controls. Start no gate or corpus run
   before those are green. Commit the candidate unsigned, run
   the gate and corpus once on it on nano, and hand in that
   commit.
7. Review and signing. I run the nano reference final, then the
   strix publication final, of the same signed commit, and the
   two-host control of Decision 8 on their receipts. Results.
