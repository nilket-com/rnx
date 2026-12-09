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

## Results

Outcome: accepted, with strix not yet qualified. Both complete
finals of the signed implementation 8772c635 passed. The strix
final took 2,164.3 s and the nano reference final 3,444.9 s,
against 3,528.1 s for 0426 FINAL-v1. Every fixed-route
per-record, cumulative and dispatch count was exactly equal on
the two hosts, and equal to 0426's. The two-host control of
Decision 8 failed. After contract v1's exclusions, 310 receipt
fields still differ. Each is explained below, but the contract
does not name them. Decision 8 then keeps nano as the
publication host. This record publishes on the nano final, and
qualifying strix moves to the next record.

What changed, in `tools/final`, `src/verification/enrollment.rs`
and `tests/test_jupyter_execution.py`:
- Qualified host (Decision 1). `tools/final/clean/host.sh`
  checks the service's CPU set in `/proc/self/status` and in the
  cgroup's `cpuset.cpus.effective`, and the frequency cap, and
  records whether EDAC is present. It reads the boot's kernel
  journal from a cursor taken at start, and a hardware-error
  record there fails the run. On strix the set must be
  0-7,10-31.
- Host verifier (Decision 3). Before Cargo bootstrap,
  `tools/final/clean/verify-tools.sh` checks against
  `tools/final/host-tools.json` the native tools and C runtime
  files, with shadowing checks; the four Rust toolchains,
  `rust-lld` and the rustup proxy; Valgrind 3.27.1, the system
  libraries and the loader-cache seed; `bwrap`; and the Jupyter
  client, meaning its Python, packages, imports and every entry
  point's interpreter, plus `jupyter --version` in a read-only
  namespace.
- The bootstrap checks the global Git allowed-signers file
  before the static preflight. A missing caller seed is accepted
  only when the live host cache matches the pinned digest. A
  supplied seed with the wrong digest, or a missing seed whose
  fallback cannot be verified, stops the bootstrap with a named
  error in `LOADER-CACHE-FAIL.log`.
- Anchor (Decision 4). `tools/final/src/strix_anchor.rs`
  compares a strix capture of the published anchor 48fe3b15
  (Rust 1.98.1) with the frozen nano capture. Every counter,
  lane and output witness must be exactly equal; CPU identity is
  the only recipe exclusion.
  `tools/final/strix-anchor-approval.json` binds the
  qualification receipt.
- Pool (Decision 5): 14 on nano and 30 on strix, enforced by the
  controller and by revalidation.
- Orchestration and transfer (Decisions 6 and 7).
  `tools/final/strix.sh launch` starts a collected strix service
  from nano. `strix.sh collect` mirrors the final, the successor
  and the anchor capture by SHA-256 inventory, then revalidates
  them on nano. `rnx-final compare` resolves relocated receipts.
- `rnx-final compare-hosts` (Decision 8) implements contract v1.
- The enrollment namespace check creates its missing parent
  under the namespace's private `/run`, not under `$HOME`. The
  Jupyter execution test reports a failed child's stderr.

Strix qualification, before either final. On the real strix
unit, the CPU set excluded CPUs 8 and 9 and the service read the
kernel journal (Control 1). That was proved before anything was
installed. The standalone anchor capture ran in 36.4 s on CPUs
0-7,10-31 with no hardware-error record. It matched the frozen
nano capture in all 32 rows, in both modes, in every lane and
output witness. Receipt sha256
8e1938b98bce300286a5d28be2181e75febab4d30e07020f4d75771e93513d8b;
capture
b722f38101c6efbe35c945ae5b49e1fd21ea6172ced1cb704cc7118abfd54c8c;
host
4115ade1f2f81544f8e4768214678a05f528d7fdb9c4e01baf03a1f7eb2aa582.
Codex provisioned strix as an operator step without changing CPU
online state.

Candidates. Each is a child of plan 6fba5081. Under the plan's
bend, each candidate had at most one complete final per host. No
final was rerun on an unchanged commit: each failure that ran
stages led to a new candidate. The two bootstrap stops below
measured nothing and are disclosed.
- First, Codex 15f73345, signed as 207a95a3; Gemini accepted it
  (seq 43957). Nano FINAL-v1 stopped at bootstrap in 16 s and
  measured nothing. The fault was mine: the new nano checkout at
  the strix path lacked the loader-cache seed. The bootstrap
  fell back to `/etc/ld.so.cache`, whose digest differs, and a
  silent check exited.
- Nano FINAL-v2 of 207a95a3 failed in `cross` after 1,770.7 s
  (RESULT 816e0279). The enrollment namespace check created its
  missing parent under `$HOME`. The new run root
  `/var/tmp/rnx-finals-me` put `$HOME` on the read-only root of
  a namespace that has a tmpfs only over `/home` and `/run`.
- Second, Codex b6a20bdf, signed as 9dc7fa2b; Gemini accepted it
  (seq 43980). Nano FINAL-v3 passed in 3,519.8 s (RESULT
  c188e93a).
- The first strix launch of 9dc7fa2b stopped at its static
  preflight in 1.35 s: strix had no global Git config naming the
  allowed-signers file. I created a strix `~/.gitconfig` with
  only `gpg.format` and `gpg.ssh.allowedSignersFile`, the
  provisioned file being identical to nano's. The relaunch was
  refused until I reset the failed unit's name.
- Strix FINAL-v3 of 9dc7fa2b failed in `jupyter-kernel` after
  1,578.4 s (RESULT 2cc985e4). The provisioned Jupyter client
  was a copy of nano's, and its entry points named an
  interpreter under nano's development checkout. That path does
  not exist on strix. The nano finals had passed only because
  nano still had that checkout. The verifier never ran an entry
  point.
- Third, Codex a7abccf1, signed as 8772c635; Gemini accepted it
  (seq 44003). Codex reprovisioned the Jupyter client on both
  hosts with its Python runtime inside the tree; the inventories
  before (78837f89…) and after (58388bae…) are identical on both
  hosts. The verifier now checks entry points, the bootstrap
  checks signer configuration, and `strix.sh` collects failed
  units.
- On a7abccf1, the nano gate passed 32 of 32 per-record and 32
  of 32 cumulative rows (sha256
  505b0070da5f135e498fabdecd4a06695f65254e2413e0b8d890aae3323fccb2),
  and the corpus passed 236 of 236 (sha256
  b1b0aadd1200ef82247b869194f5600108a8e6a9b6f88e7c5df1badca498ed83).

Controls:
- Control 1. Shown on the real strix unit before provisioning.
  `tools/final/tests/clean_run.rs` covers the CPU-set and
  journal checks, an injected hardware-error record, and the
  overrides.
- Control 2.
  `host_rejects_build_overrides_and_reports_kernel_errors_after_the_cursor`
  refuses a `RUSTFLAGS`, a target linker and a C compiler
  override. The bootstrap's `no_cargo_config` refuses a planted
  Cargo config. The verifier's shadowing checks refuse a
  substituted tool on `PATH`. Nano's engine image (d9dd5374…)
  and file helper (7fff618d…) are byte-identical to 0426's.
- Control 3. The verifier rejects each missing or differing
  input before Cargo bootstrap, including a dangling or external
  Jupyter interpreter and a missing signer configuration
  (`tools/final/tests/clean_run.rs`,
  `tools/final/tests/toolchain-selection.sh`).
- Control 4. The anchor qualification above. A missing approval
  refuses a strix publication final.
- Control 5. Nano selected 14 tokens and strix 30, in the
  finals' `SCHEDULE.json`.
- Control 6. `tools/final/tests/successor.rs` covers a relocated
  receipt set. In practice, the strix final was mirrored to nano
  by SHA-256 inventory (729 files, and 274 for the anchor
  capture), and both finals revalidate on nano.
- Control 7. The tests reject a one-count difference in any row,
  `numeric_calls`/on/1 included, and an unnamed dispatch field.
  The live result follows.
- Control 8. The gate and corpus above. Both finals passed.

The finals, of 8772c635, against 0426 FINAL-v1 on f1896ac0:

| | 0426 FINAL-v1 | nano FINAL-v4 | strix FINAL-v4 |
| --- | --- | --- | --- |
| Wall time, `RESULT.json` `seconds` | 3,528.1 s | 3,444.9 s | 2,164.3 s |
| CPU, unit "Consumed" | 32,907.5 s | 32,910.3 s | 32,031.3 s |
| Memory peak, unit | 37.9 GiB | 47 GiB | 68.8 GiB |
| Peak build bytes, `CLEANUP.json` | 66,262,286,336 | 66,264,010,752 | 66,269,466,624 |
| Pool tokens | 14 | 14 | 30 |
| Stage span, first ready to last end | 3,385.7 s | 3,300.2 s | 2,045.2 s |

- All 113 stages passed on both hosts. The strix final is within
  the 5,100 s limit, and both build peaks are within
  151,152,450,560 bytes.
- `fixed-route` ended each run. Its own time was 443.9 s, 441.7
  s and 362.1 s.
- Strix ran the longest stages faster: `rune-suite` 1,736.4 to
  1,246.9 s, `file-adapter-parity` 1,421.8 to 1,089.8,
  `inventory` 461.1 to 302.7 and `cross` 579.7 to 526.9. It ran
  a few lint and provider stages slower, for example
  `adapter-clippy` 457.5 to 497.6 and `file-provider-controls`
  378.8 to 436.0.
- Fixed route. Both finals' gates passed 32 of 32 per-record and
  32 of 32 cumulative rows. No count differs from 0426 FINAL-v1,
  although the run root moved from `~/.rnx-finals` to
  `/var/tmp/rnx-finals-me`.
- `rnx-final compare` against 0426 FINAL-v1 reported
  `native_contracts` PASS and FAIL overall, with 4,966
  differences for nano (2,278 in fixed-route) and 5,008 for
  strix (2,320 in fixed-route). The bulk of both are paths under
  the moved run root. The rest are mainly source, candidate and
  executable bindings. None is a count.

Two-host control, `rnx-final compare-hosts NANO-FINAL-v4
FINAL-v4`, run while the strix copy held the canonical path.
Afterward, nano's receipts went back to `FINAL-v4` and the strix
copy to `STRIX-FINAL-v4`, with their bytes unchanged. The output
has sha256
ae5b4819bf1b5d5d0371d4158541132b670e6e31a986617d1cb6005a7ac0f203
and reports FAIL with 310 differences.
- Equal: the candidate's runner, installed launcher and engine
  bytes, and every fixed-route count, cumulative row and
  dispatch row in both modes. `native_contracts` passed.
- Pool width: the `cross` job count, 14 against 30, in two
  fields, the request's `jobs` and its `CARGO_BUILD_JOBS`.
- CPU affinity: `polars_io__pl_async__get_concurrency_limit`
  reports the usable CPUs, 28 against 30. It matched the oracle
  on both hosts.
- Resource measurements: peak child RSS in `file-adapter-parity`
  and elapsed time in `cross`.
- Raw fixed-route identities. Each record's `valgrind_sha256`
  and `config_sha256` (128 fields), the `image_boundary` thread
  IDs, and the `input_threads` sets of `boundary` and
  `image_boundary` (160 fields). These also differed between the
  two nano finals, FINAL-v3 and FINAL-v4.
- Run-varying: the `stderr_sha256` of 11 refusal cases in
  `file-adapter-parity`, and the finalization digest that binds
  them. Each item marked run-varying also varied between nano
  FINAL-v3 and FINAL-v4.
- Run-varying: polars row 1917, `LazyFrame::unique` without
  order, `match` against `row_order_differs`, and with it the
  `match` and `row_order_differs` tallies (2 fields).
- Run-varying: `root-tests` discovery entry 632, where
  interleaved "Running" output corrupts a test name. Between the
  nano finals the corruption fell on entry 541.
- Run-varying: `rune-suite` check 3's `passed`, 2,439 against
  2,440. It is counted from "ok" lines that interleaved output
  breaks, while both libtest summaries report 2,340 passed and
  276 ignored.

The total is 128 + 160 + 2 + 1 + 1 + 1 + 11 + 1 + 1 + 2 + 1 + 1
= 310: identities, thread IDs, job count, concurrency detail,
peak RSS, elapsed time, refusal stderr, finalization digest, row
1917, tallies, discovery and passed count. Contract v1 excludes
CPU identity, timings, resource fields and run-local IDs,
including the fixed-route recipe CPU and the direct boundary
thread. Its exclusions miss the pool and affinity fields, the
`file-adapter-parity` peak RSS, the `cross` host-path elapsed
time, the raw capture-file digests, and the image-boundary and
input-thread IDs above, although Decision 8 lists all of them as
normalized. The run-varying fields are test-inventory and parity
outcomes that Decision 8 requires to be equal, and they also
varied between the two nano finals. Reading the explained
differences as a pass would relax the contract after seeing the
results, which Decision 8 forbids. So strix is not qualified,
and nano stays the publication host. This record publishes on
nano FINAL-v4, a complete pass of the same signed candidate, and
its docs successor runs on nano.

Receipts:
- nano FINAL-v4: `RESULT.json` sha256
  97a193ec8a3cdfe20d3abd294bdae586b09d960d27e036afde9d2dadf05e1b4b;
  fixed-route
  2168f6d41c8748a4a645b6f550ca6826e5f34f2b677fac26ac06656a1ddcd194;
  `SCHEDULE.json`
  ae7bf113abe5854f36cc2daa8133fd54aabb260faaeb1f22854a11fc89928db5.
- strix FINAL-v4: `RESULT.json` sha256
  8419f73327777c3e7d135fe31a46171fe12e355d62f9896b9b753536b206e134;
  fixed-route
  5ba71980cafc74839ca6e13c72de7e3663010e2d7f2d8d428907edce1f684235;
  `SCHEDULE.json`
  e98bcd858c10b4d4ce351793344d50752b768bf979fad193f6c1ea36a1c0e422.
- Compare against 0426: nano
  a77c7d4d87ea7ac892d088cf031e8e0c4c357f8e2f6075185bcbde55ce33e197,
  strix
  7482a4c1cba8440f1acb7cbfbdc9c0471bac16d60a6b9a495ab178eb17240b06.

Not done here: strix qualification. The next record writes
contract v2 with the normalized fields of Decision 8. It fixes
the four run-varying fields at their source: test counts from
the libtest summary, discovery parsing, the ordering of polars
row 1917, and the content of the refusal stderr. It then runs a
new pair of finals. The final's speed-ups follow.
