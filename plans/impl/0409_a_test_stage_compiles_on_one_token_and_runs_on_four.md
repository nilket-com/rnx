# Implementation plan 0409: A test stage compiles on one token and runs on four

Status: Proposed

Paired ADR:
../adr/0409_a_test_stage_compiles_on_one_token_and_runs_on_four.md.

1. Baseline. From 0408 FINAL-v1 record the per-stage schedule,
   the exact commands, lanes and test inventories of the 13
   two-phase stages and the four moved stages, and the excess
   reservation of Decision 6, and send them before any change to
   the final tool.
2. Replay and freeze. Replay the exact bundle on 0408 FINAL-v1
   and 0407 FINAL-v2 with nested borrowing at 1.0 and 1.5 and
   observed nested demand: queue-to-grant delays of each run,
   the last producer reaching the alone barrier, wall, CPU,
   build bytes and memory. Freeze the admission order of
   Decision 5 and the stage list from it. If a queued run can
   still be held pending through the critical tail, stop and
   report the bounded priority or drain policy before coding it.
3. The change and its controls. Before hand-off run fmt, Clippy
   of the changed crates, the final tool's tests, the budget
   tool's tests if it changed, preflight, a run of the real
   `final-controls` entry in a final's environment and
   jobserver, and a scoped run of the 13 two-phase stages and
   the four moved stages on a host with no timed work whose test
   names and counts equal 0408 FINAL-v1. Add no Python file.
   Commit the complete candidate unsigned and hand in that
   commit. A replacement candidate repeats these checks.
4. Review, signing, one complete final, Results.

## Results

Outcome: the record misses two hard limits of Decision 9 and the
stated wall target. The one complete final passed all 109 stages
in 3,300.7 s, 0.961 times the 3,435.6 s of 0408 FINAL-v1 and the
fastest complete final so far, with every test name, ignored
test and count unchanged. CPU-seconds rose 1.092 times against
the 1.05 limit, and the committed comparison reports FAIL on a
receipt key, both explained below. The wall target of 0.95
times, 3,263.85 s, was missed by 36.8 s. The user chose to
publish with these misses stated (2026-12-06).

Scope: `tools/final/src/two_phase.rs` runs 13 `cargo test`
stages in two phases under the controller: a weight-1 build with
`--no-run`, bound with ADR 0407's binding and runtime
environment, then a run queued with zero tokens and admitted at
its declared width by one whole-or-nothing controller take; the
oldest queued run has first claim on returned width, and a
refused run blocks fresh admission until the FIFO watch fires.
The four stages with implicit doc tests list their doc inventory
before any direct run, run `cargo test --doc` at weight 1 after
the direct run returns its width, and keep their lane through
it; a nonempty inventory takes the original Cargo command. Six
stages release their lane after binding; three keep it because
their tests launch companions through compile-time
`env!("CARGO_BIN_EXE_*")` paths. A committed list of 11 audited
static-archive build scripts, bound by name, version, registry
source and `Cargo.lock` checksum, lets those 13 stages run
direct despite a native search directory inside the build tree,
after a recursive content check of the directory and a loader
proof (`readelf` with `$ORIGIN` expansion, `ldd` under the
launch environment and working directory) on the bound
executables, the bound companions and the live Cargo companion
paths; anything else falls back to Cargo at full width. The
shared parser keeps ADR 0407's rule, so `rune-suite` and every
other stage route as before. The candidate routes of
`lint-package-examples`, `lint-package-benches`,
`package-examples` and `package-benches` build in
`target/examples-benches-debug`; the two published-baseline lint
routes keep their targets. The admission order is the frozen
Order C, 109 stages, pinned in `scheduler.rs` by sha256
9a3e5e60029ea5beb3e70567a770451fd5d8d709b1510ecc4662fdefc7b2485e.
The schedule records each two-phase stage's build, bind, doc and
run intervals with the weight held, waits bound to their
interval with their actual blocker, and the reservation and
root-lane metrics of Decision 6.

Controls:
- Control 1. `adr_0409_controls.rs` holds 10 tests. They cover
  the two-phase lifecycle with failing builds keeping Cargo's
  real exit status and failed phase, queued cancellation with a
  null exit, the doc order and a nonempty doc fixture taking the
  original command, the audited exception (exact identity
  accepted; a different source, version or checksum, an out_dir
  escape, a symlink and real shared objects named
  `totally_innocent.txt` and `disguised.o` refused), the loader
  proof (an `$ORIGIN` RUNPATH broken by the copy, a companion
  launched through `env!` whose live path is refused while its
  copy passes, cwd-relative and empty RUNPATH components,
  unreadable transcripts), and `rune-suite`'s unchanged routing.
- Control 2. A queued run facing a stream of weight-1 admissions
  and an outside nested borrower is granted first, holds no
  token while queued, and the alone boundary waits for it.
- Control 3. The four candidate routes share the sibling lane
  and hold no root lease, the two baseline lint routes keep
  their own targets, early release and the doc keep-lane behave
  as declared, and a following same-lane writer waits correctly.
- Control 4. Order C is a bijection with the first and alone
  stages in place, every prerequisite first and no within-lane
  flip; the reservation cohorts are computed identically on both
  receipts; root-lane gaps are partitioned by interval,
  including a mixed-blocker fixture.
- Control 5. The comparison, below.
- Control 6. One complete final, below.

Before hand-off the real `final-controls` passed in a final's
environment and 14-token jobserver (381 tests), and a scoped run
of the 13 two-phase and four moved stages matched 0408 FINAL-v1
in discovered names, Cargo order, ignored sets and counts (457
passed tests), with no fallback.

Comparison. Decision 9, 0408 FINAL-v1 then 0409 FINAL-v1, read
from the same sources:
- Wall time, `RESULT.json` `seconds`: 3,435.63 to 3,300.66 s,
  0.961 times. Hard limit at most 1.00 times: held. Target 0.95
  times, 3,263.85 s: missed by 36.8 s.
- CPU-seconds, the unit's "Consumed" line: 30,050.4 to 32,819.0
  (9h 6min 58.986s), 1.092 times. Hard limit at most 1.05 times:
  missed.
- Build bytes peak, `CLEANUP.json`: 64,788,029,440 to
  65,688,928,256, 1.014 times. Limit 1.05 times: held.
- Memory peak: 44.8 to 46.8 GiB. Limit 54 GiB: held.
  `memory.events` `high`, `max`, `oom`, `oom_kill` and
  `oom_group_kill` stayed at 0, and no stage stopped for memory.
- Pool: 14 tokens (derived 15 from 58,136,215,552 bytes
  available in the unit, capped to 14).
- Structural requirements: every two-phase build and bind held
  weight 1, every queued run held 0, every run held exactly 4,
  the four doc phases held 1, six lanes were released early,
  there was no fallback, and the FIFO reconciled. The two-phase
  compile-only excess reservation was 0.0 token-seconds against
  5,282.3 for the same 13-stage cohort in 0408.

The CPU miss is spread across the final rather than added by the
two phases: the 92 stages this record does not change rose from
25,574 to 27,360 CPU-seconds (7.0%), for example `rune-suite`
5,195 to 5,504 and `production-cli-build` 2,214 to 2,389, with
unchanged commands. The 13 two-phase stages rose from 3,428 to
4,282 and the four moved stages from 759 to 840. The final kept
9.9 hardware threads busy on average against 8.7 in 0408, so
more work shared physical cores and caches; on this 20-core,
28-thread host the same work then costs more CPU-seconds. Raw
CPU-seconds therefore do not measure duplicated work under
higher concurrency, and a later record replaces that limit with
one that does.

The queued runs of the final waited at most 170.9 s for their
width (`budget-controls`), against 107.0 to 373.7 s in the
replay; every run ended at least 74.0 s before
`rune-contracts-exclusive` started at 2,884.9 s, and the last
two queued runs waited 0.0 s. The last required non-alone stage
was again `clippy-adapter-polars`, clearing at 2,884.25 s. The
root `target/debug` lane ran nine writers over 2,476.8 s with
2,228.4 s occupied; its 248.4 s of idle gaps were attributed to
nested-borrowing token waits (185.0 s), queued-run token waits
under nested borrowing (58.7 s), no ready writer (3.3 s) and
hand-off (1.5 s).

Decision 7. `rnx-final compare` of 0408 FINAL-v1 and 0409
FINAL-v1 reported `native_contracts` PASS (50 against 50, split
layout both) and FAIL overall, with 1,513 differences. 1,432 are
record identity and the controller and launcher digests. Of the
other 81:
- 13 are `declared_output` present in 0408 and absent here, one
  per two-phase stage. In 0408 every one of those keys held
  `null`; the two-phase receipt omits the key instead of writing
  `null`. No declared output is lost, but the comparison counts
  the shape difference, and the next record writes the key.
- 50 are `fixed-route` per-record counts and receipt fields of a
  different baseline commit (e7b03791 here, 34a57162 for 0408);
  the gate passed 32 of 32 per record and 32 of 32 cumulative,
  with the anchor a verified published hit (0.296 s).
- 10 are `file-adapter-parity` stderr digests of nine refusal
  cases and the peak child resident set, which vary per final as
  recorded in ADR 0407; every case's status and stdout digest
  are unchanged.
- 5 are `root-tests` discovery names that carry a "Running"
  prefix only in 0408's log; root tests passed 781 in both.
- 2 are `final-controls` gaining the ADR 0409 controls: 370 to
  381 tests, none removed.
- 1 is the `cross` host-path elapsed time.
`rune-suite` passed 2,300, 2,050, 634, 2,422, 6, 4, 4, 8, 2, 4,
2 and 5 in command order, as in ADR 0408, and every two-phase
stage's names, ignored tests and counts matched.

Process. Gemini's scoping (seq 41762, 41767) showed admission
order alone inside the noise of unchanged finals and the
14-token pool over-reserved by compile phases holding weight 4.
Codex set the mechanism and the bar (seq 41777), and Gemini's
exact-scope replay chose the 13 stages and Order C (seq 41784,
41813). The plan was signed as aaf32421 and held by Codex for
the doc lifecycle and the baseline lint routes (seq 41795);
b12b14f5 was accepted by both (seq 41804, 41808), and Codex
independently verified the frozen order and the replay rows (seq
41830). Codex held four candidates: ea1cab36 for an
unconditional change to ADR 0407's fallback rule, non-comparable
reservation accounting and a lost build exit status (seq 41846),
which amended the plan to 65d39bd7 with an audited exception for
the 13 stages only (accepted seq 41855, 41861); f91685d7 for an
unbound dependency source, a loader proof on the live rather
than the bound artifact and blocker misattribution (seq 41875);
c76245fc for compile-time companion paths, the launch working
directory and unchecked transcripts (seq 41887). Codex accepted
e7eb039a (seq 41899), and Claude signed the tree unchanged as
3b5bac32.

Final: FINAL-v1 ran on 3b5bac32319245c645ea499d10a552f095a2cbdc
and passed all 109 stages in 3,300.7 s. comparison receipt
sha256
26e295509284d5f851493e2be71d98f2880b7b15eaee8f4eb3525ee610e273ee.
file-adapter-parity/RESULT.json sha256
57ae4ae6668ac744666a41093f93af4daae29bd8bf9c45ef68deef6dd5fc881a.
fixed-route/RESULT.json sha256
7882bb34b0996025134f5b23683c26937ab4d9bd20c990dacdbd44d93f55aa5d.
SCHEDULE.json sha256
6ce5dda859a3d583cedda70221d3142a82a0d1d162a6a6c15afb121a17580edb.
RESULT.json sha256
c8a7672b5e1560a1713485896ba6ad1c3dad7bcd6db7d28bb45cb22291494000.
