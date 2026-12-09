# Implementation plan 0428: Strix qualifies as the publication host

Status: Proposed

Paired ADR:
../adr/0428_strix_qualifies_as_the_publication_host.md.

1. Before designing, read:
   - `rnx-final compare-hosts` and `HOST_ROUTE_RUN_SPECIFIC` in
     `tools/final/src/compare.rs`;
   - `executed`, `discovered` and the discovery run in
     `tools/final/src/child.rs`, and the same paths in
     `tools/final/src/two_phase.rs`;
   - the library count in `tools/final/src/rune_suite.rs` and
     `optimized_core_passed` in `tools/final/src/stage.rs`;
   - the polars oracle's ordered and unordered outcomes in
     `adapters/polars/src/oracle.rs`, and the row 1917 case;
   - the refusal cases in
     `tools/final/src/file_adapter_parity.rs`;
   - `Final::normalize`, its run-token substitution and
     object-map wildcards;
   - the gate's anchor lookup, `approved_anchor`, and the
     fixed-route payload release.
   The 0427 Results list every differing field. The design is
   the implementer's, within the decisions. Add no Python file
   to rnx.
2. Reproduce each run-varying outcome directly, before changing
   it:
   - the rune library tests' log, twice;
   - the root discovery, twice;
   - the row 1917 case, until both statuses appear;
   - the 11 refusal cases, twice.
   Record the varying bytes. If a cause cannot be removed, stop
   and report before normalizing anything.
3. Fix each cause (Decision 1) with Controls 1 to 3.
4. Run one focused fixed-route capture of the candidate on each
   host with the payloads kept, and show which lines of
   `CONFIG.json` and `valgrind.log` vary (Decision 3). Then
   write the stable-content digests and contract v2 (Decision 2)
   with Control 4, and the per-host anchor binding (Decision 6)
   with Control 6.
5. Replay contract v2 on the retained 0427 pair (Control 5) and
   hand in its output and the capture pair with the candidate.
6. Follow the 0426 order: warm direct reproduction,
   `--quality-only` green, the scoped stages the change touches
   on nano, and `jupyter-kernel` on strix. Then commit the
   candidate unsigned, run the gate and corpus once on nano, and
   hand in that commit.
7. Review and signing. I run the nano reference final, then the
   strix publication final, of the same signed commit, and
   contract v2 on their receipts. If contract v2 passes, the
   docs successor runs on strix after the Results are signed,
   and `strix.sh collect` and nano's revalidation come before
   the push. Both finals use the same `--out`, so I move nano's
   reference final aside before collect mirrors strix's final to
   that path. If it fails, nano publishes and the failure goes
   to the user.

## Results

Outcome: accepted, and strix qualifies. Both complete finals of
the signed implementation 1db97925 passed: the strix final in
2,133.9 s and the nano reference final in 3,442.7 s. Contract v2
passed on their receipts with no differences. This record
publishes on the strix final, and strix is the publication host
from now on (Decision 5). Every fixed-route per-record,
cumulative and dynamic row is identical on the two hosts and
identical to 0427's nano FINAL-v4.

What changed, in `tools/final`, `tools/column`,
`tools/polars-gen`, `adapters/polars` and `engine/image/tests`:
- Counts and discovery (Decision 1). `libtest_passed` in
  `tools/final/src/child.rs` reads each test binary's last outer
  libtest summary and requires passed plus ignored to equal that
  binary's discovered list. `rune_suite.rs` and `two_phase.rs`
  count per binary. Subprocess summaries and output never count.
  Discovery parses the binary's standard output, and Cargo's
  messages go to a separate `discovery.stderr.log`.
- Row 1917. The polars harness template,
  `tools/polars-gen/src/oracle/harness_runner.rs.in`, and the
  generated oracle compare and print the rows of
  `polars_lazy__frame__lazyframe__unique` in canonical order.
  The case is checked eight times in one run.
- Refusal stderr. The three image test scripts that produce the
  11 cases work in an invocation-owned directory with relative
  operands. The only varying bytes had been a temporary path
  prefix.
- Contract v2 (Decision 2). `tools/final/src/host_contract.rs`
  holds the exact value paths, the listed run tokens with their
  sources, the per-record thread token, the case-ID selector for
  `polars_io__pl_async__get_concurrency_limit`, the required
  fields and the digest inventory. `compare.rs` applies it in
  host mode, and `--replay-0427` is a mode that never qualifies
  (Decision 3).
- Stable content. `tools/final/src/capture_content.rs` writes a
  stable-content digest of each record's `CONFIG.json` and
  `valgrind.log`. In `CONFIG.json` it replaces the six bound
  paths, the capture-pair variation: the three measured binaries
  go to their guest paths after a check against the verified
  build, and the fixture, GDB receipt and output must lie in the
  record's vector directory. In `valgrind.log` it masks the
  Valgrind PID prefix, the parent PID and the PID in the
  displayed GDB command. Thread IDs and timing fields are not
  masked there; contract v2 handles them in the host comparison.
  The receipt keeps these digests through payload release.
- Per-host anchor (Decision 6). nano resolves its anchor through
  `tools/final/nano-anchor-approval.json`, and strix through
  `tools/final/strix-anchor-approval.json`. Neither goes through
  the latest publication's index.
- Host runtime. `tools/final/clean/verify-tools.sh` and the
  fixed-route stage check the pinned loader, libc, libm and
  libgcc_s bytes before the build, and again before and after
  the capture. A mismatch after a passing start check reports
  "host runtime changed during the run". This and the runtime
  anchor below were added after FINAL-v2.

Candidates. Each is a child of plan 47616afc. Each candidate ran
one complete final per host, and no final was rerun on an
unchanged commit.
- First, Codex 068382c7, signed as cc6c369c. Strix FINAL-v1
  passed in 2,206.7 s (RESULT 45a1e2cc). Nano FINAL-v1 failed in
  `fixed-route` after 3,320.0 s (RESULT 42ea2bc0) with "capture
  path outside its payload". nano had reused the 0427
  gate-inputs baseline, whose verified binaries lie outside the
  current payload, while strix had rebuilt it. The
  stable-content projection assumed every path in `CONFIG.json`
  was inside the payload.
- Second, Codex b172c169, signed as 44299673. The projection
  checks the measured binaries against the verified build and
  keeps their digests exact. Strix FINAL-v2 passed in 2,135.3 s
  (RESULT d7a21fc4). Nano FINAL-v2 failed in the `fixed-route`
  capture after 3,440.7 s (RESULT eeb89770) with "unexpected
  mapped library:
  /usr/lib/x86_64-linux-gnu/ld-linux-x86-64.so.2". Ubuntu's
  unattended-upgrades replaced libc6 2.43-2ubuntu2.7 with
  2.43-2ubuntu2.8 on nano at 06:24:51, according to nano's
  `dpkg.log`, 54 minutes into a run that started at 05:30:07.
  Strix upgraded at 06:11:49, after its final had passed at
  06:05:43.
- Third, Codex 6a09d013, signed as 1db97925 with the plan's
  subject. Its tree is ed08a058. Both FINAL-v3 runs passed and
  are the pair this record reports.

The glibc update is a security update, with CVE fixes in
`regcomp`/`regexec`, wide `scanf` and the ISO-2022-CN-EXT
decoder. Claude and Codex agreed to keep it on both hosts rather
than restore and hold 2.7 for the anchor's sake (seq 44127).
That needed no root change. Codex re-pinned the runtime on 2.8:
- The policy's loader moves from c0b20d6e to 8ca1a184, libc from
  9941dc28 to 84039e50, and libm from 37b9e6c9 to 5b6e6e88.
  libgcc_s, the Valgrind preload and the loader-cache seed
  fc9c9600 are unchanged.
- The allocator witness in `tools/column/ir_accounting.py` now
  names the 2.8 libc. Its six control-flow offsets in
  `__ptmalloc_init` move by 0x140 each, for example the
  full-read branch from 0xb4ad5 to 0xb4c15. They were
  re-identified from the 2.8 debug symbols and disassembly, and
  each is visited the same number of times as before: once, and
  zero for the retry.
- The outer reference was recaptured live on both hosts from the
  archived 0325 binaries, whose digests match the frozen policy.
  Every pinned count came out unchanged: W 15,834 and T 860,945
  native off, W 15,817 and T 860,914 native on, and the stack
  query's W 360 and T 112,368. So `outer_reference` keeps its
  values.
- Old pins remain accepted only for rescoring authenticated
  archived receipts, so the 0427 replay is unchanged. A live
  gate accepts only the 2.8 bytes.

Bends, by Claude and Codex agreement:
- Decision 6 named nano's anchor capture key f18f4926. The
  runtime refresh recaptured that anchor, from the same
  publication 22dd8249 and runner 48fe3b15, under the new key
  27b6f921 (receipt 9fb70e3b). The nano approval keeps f18f4926
  as `previous_capture_key`, and all 32 cases have the same
  counts. Strix requalified against the refreshed nano receipt
  with an empty differences array, under key 67e4fcdf (receipt
  bd25a705), as Decision 5 requires after an anchor change. It
  replaces the 0427 qualification 8e1938b9.
- `run_gate` in `tools/final/src/fixed_route_stage.rs` skips
  gate-input reuse when the record is "0428", so both
  qualification finals rebuild the published baseline. This
  literal is removed in ADR 0429.
- Codex's third commit subject read "qualify strix as the
  publication host". I signed its tree under the plan's subject.

Controls:
- Control 1. Unit controls with fixture logs in
  `tools/final/src/child.rs` and `two_phase.rs` cover a
  corrupted subprocess summary, a damaged outer summary, several
  binaries counted against their own discovery, and a listing
  with Cargo's "Running" lines on stderr. Two direct runs gave
  2,340 passed and 276 ignored. The archived 0427 nano log has
  the corrupted subprocess summary at line 3244. In both finals,
  `rune-suite` and `root-tests` passed with exact names.
- Control 2. The generated oracle ran the case eight times in
  one run with one status, and two more direct runs emitted
  identical rows.
- Control 3. Two complete parity runs before the fix differed
  only in the temporary path. Two after it gave byte-identical
  stderr in every one of the 11 cases.
- Control 4. Unit controls in `host_contract.rs`, `compare.rs`
  and `capture_content.rs` reject a one-count row difference,
  `numeric_calls`/on/1 included, an unnamed field, a named field
  at another path, a run token planted outside its list, a
  required field missing on both sides, and a changed config
  option, budget, engine digest, instruction count or Valgrind
  diagnostic under the stable-content digests.
- Control 5. `rnx-final compare-hosts --replay-0427` on the
  retained 0427 pair reports FAIL with exactly the 16 semantic
  differences of the four run-varying groups and 64 named
  missing stable-content entries. It reports
  `publication_eligible` false (sha256
  75c7d14627cf57d0b6249a48c9c336647d3e423bc282931a5ea15eb35436cd95).
  The focused capture pair that justified the masks passed on
  nano (5be89270…) and strix (b254b531…). It had the same
  measured bytes and count rows. Its raw differences were six
  owned config paths and the Valgrind PID tokens (419e7591…),
  and its stable-content projection agreed for all 64 row pairs
  (70311388…).
- Control 6. On 068382c7, a nano gate with a strix receipt
  indexed for the baseline admitted the frozen nano anchor
  f18f4926 (f5fe1cb6…), and the unit control refused a strix
  capture carrying a planted nano key. In the final candidate,
  nano resolves its refreshed anchor through the committed
  approval and its own runtime-anchor directory, and the
  host-recipe and baseline bindings stay. Nano FINAL-v3 used
  that path with key 27b6f921. During review, Codex ran the
  final tree's fixed-route stage on nano with a scratch baseline
  index naming the verified 0427 strix final, and the refreshed
  strix qualification packet installed in nano's slot. The stage
  refused before scoring with "nano runtime anchor receipt
  differs from approval" (sha256
  5017dd7fe047e5aeeb2962e6f61a27b73bc79b3edfc2dcd30f4a45d97fec3a3d).
  This checks the refreshed receipt binding live; it is not a
  committed unit control.
- Control 7. On 1db97925's tree, the scoped fixed-route passed
  32 of 32 per-record and 32 of 32 cumulative checks on nano
  (c1b8bd39…) and on strix (5533a4ce…), with exact cross-host
  parity (63cbae81…). The corpus passed 236 of 236 (caa5a168…).
  Both finals passed, and contract v2 passed on their receipts.

The finals, of 1db97925, against 0427's finals of 8772c635:

| | 0427 nano FINAL-v4 | 0427 strix FINAL-v4 | 0428 nano FINAL-v3 | 0428 strix FINAL-v3 |
| --- | --- | --- | --- | --- |
| Wall time, `RESULT.json` `seconds` | 3,444.9 s | 2,164.3 s | 3,442.7 s | 2,133.9 s |
| CPU, unit "Consumed" | 32,910.3 s | 32,031.3 s | 32,843.2 s | 31,272.0 s |
| Memory peak, unit | 47 GiB | 68.8 GiB | 40.1 GiB | 69.3 GiB |
| Peak build bytes, `CLEANUP.json` | 66,264,010,752 | 66,269,466,624 | 66,261,700,608 | 66,268,962,816 |
| Pool tokens | 14 | 30 | 14 | 30 |
| Stage span, first ready to last end | 3,300.2 s | 2,045.2 s | 3,295.6 s | 1,990.4 s |

- All 113 stages passed on both hosts. The strix final is within
  the 5,100 s limit, and both build peaks are within
  151,152,450,560 bytes.
- `fixed-route` took 438.3 s on nano and 368.3 s on strix.
- `rune-suite` took longer on both hosts than in 0427: 1,736.4
  to 1,973.1 s on nano, and 1,246.9 to 1,430.6 s on strix. This
  record did not measure the cause. `file-adapter-parity` was
  1,391.8 and 1,029.1 s, `inventory` 421.5 and 231.9 s, and
  `cross` 695.0 and 545.0 s.
- Fixed route. The `per_record`, `cumulative` and `dynamic`
  arrays of nano FINAL-v3's gate are equal to 0427 nano
  FINAL-v4's, so the glibc update moved no count.

Two-host control. `rnx-final compare-hosts FINAL-v3
STRIX-FINAL-v3` ran with nano's final at the canonical path and
an inventory-verified mirror of the strix final in scratch. It
reports contract 2, 113 stages, `native_contracts` PASS with 50
split cases on each side, no differences, and PASS (sha256
f0ff57958d9abe21bff38adf809800523947d440bdefc249524d633f7eb79b5b).
Codex reran the comparison independently on the same mirror and
got byte-identical output. Strix qualifies. The remaining
publication checks, in order: the docs successor of these
Results runs on strix; nano's final moves to `NANO-FINAL-v3`
with its bytes unchanged; `strix.sh collect` mirrors the strix
final, its successor and its anchor capture to nano by SHA-256
inventory; and nano revalidates the final and the successor
before the push.

Receipts:
- strix FINAL-v3: `RESULT.json` sha256
  48089eb0e23b7ec777f0f517c88689ea4bc71254ff8021e42c13447a5d62b658;
  fixed-route
  90ca34f31e33445b3801cb57d8400c07afa046c91596bf1e8f46a04624c2299f;
  `SCHEDULE.json`
  5bd11f210df2ecf3c423de55b000b7c6eb768105f3c2e5706bc4fc444d884661.
- nano FINAL-v3: `RESULT.json` sha256
  9e228e18a7f07060013593cd32b04ca14a1110d6323b6c72400de6df6731c49f;
  fixed-route
  7e55367adc410796e32d16ae90170d7c4430286220cbccaa71c4173b59b14780;
  `SCHEDULE.json`
  0daf2c0ef5a2c28a9339df9b11578142d4a2939801dc3564bb4780091f37227c.
- Runtime anchors: nano
  9fb70e3bb2edcef061416865cbbb838140c80f0418ec45bfacf67f35de853821,
  strix
  bd25a70510ff5761d65a1503f4adfe5ceebee925af68bdee614c26d3a16da5da.

Not done here: the final's speed-ups and the removal of the
"0428" literal (ADR 0429). A committed unit control for the
refreshed binding's refusal also goes to ADR 0429. A glibc
update still moves the pinned runtime. A change before a final
now stops its bootstrap before compilation. A change during a
final is named at the fixed-route stage's checks, before its
build and before and after its capture, so an upgrade between
checks surfaces at the next one. Each update needs a runtime
refresh like this one.
