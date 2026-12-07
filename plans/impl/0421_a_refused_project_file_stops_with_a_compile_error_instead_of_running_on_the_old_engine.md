# Implementation plan 0421: A refused project file stops with a compile error instead of running on the old engine

Status: Proposed

Paired ADR:
../adr/0421_a_refused_project_file_stops_with_a_compile_error_instead_of_running_on_the_old_engine.md.

1. Census, per Decision 4, before any product edit, on a build
   of the published base 7b474724 in both native modes. Freeze
   the enumerated cohort, its expected outcomes and the declared
   negative controls by hash first; then run each program
   normally and with only the test observer or guard stopping
   continuation, on the same built pair, generated executable,
   inputs and flags. Tabulate the four classes, record the
   runner's hash and the inputs, and send the receipt. Stop and
   report if any unexpected lost success appears.
2. The change and its controls, per Decisions 1 to 6. Read the
   paired path, from `installed_pair` through `route_event`,
   `continue_pair` and `project_handoff`, together with the
   project manager's launch recipes, before designing; the
   design is the implementer's, within the decisions. Before
   hand-off run fmt, clippy for rnx and rune, the changed
   library tests, the route, cross and project tests that cover
   the paired path, `file-adapter-parity`, preflight on the
   signed plan with the candidate changes in the worktree, the
   corpus in both modes, and the source inventory against the
   base. Add no Python file to rnx. Commit the complete
   candidate unsigned, including its controls. Run the scored
   gate on the installed runner built from that commit, record
   the source commit and runner SHA-256 with the receipt, and
   hand in that commit. A replacement unsigned candidate
   requires a fresh gate.
3. Review, signing, one complete final, Results.

## Results

Outcome: accepted. On the reviewed installed Polars and Candle
pair, an automatic file run that the new engine refuses now
stops with one compile-time error on stderr. The error carries
the refusal's category and reason, with the source, revision and
span when the refusal has them. Stdout stays empty, the script
writes no output file, and the old engine no longer runs it. The
pair's generated executable also refuses a planted sealed legacy
resume. The census found no unexpected lost success. The
fixed-route gate passed 32 of 32 per-record and 32 of 32
cumulative rows, and the one complete final passed all 109
stages.

Census (Decision 4, Codex seq 43239). The census ran on
published 7b474724 before any product edit. It froze the
original 25-program cohort first, with the exact `02_orders`
output path, archive 0151's `polars::col("pid")` refusal and the
mortgage as an ordinary success. It then ran 100 matched pairs,
through the verified manager or the generated executable
directly, with native code off and on. Each pair ran once
normally and once with only the test guard stopping the
continuation, on the same rebuilt pair. Results: 36 unchanged, 4
earlier failures, 56 authorized Polars or Candle enrollment
losses, 4 predeclared guard controls, 0 unexpected lost
successes and 0 invalid evidence. Claude recounted these from
the receipt's rows. The four mortgage pairs, the one unexpected
loss of the withdrawn census, are now unchanged: all eight runs
had one execution event and printed the checked-in golden.
Cohort sha256
6bf626955798fc6938a0d93313c09ade0a4b0dffb345daf5b2a8cf53e3c2f2a4,
receipt sha256
a9d015023d148cd458e6f06302040997957439b3a911a2b9b5cfa7ccf20792c1,
manager sha256
d5bb58e658db8a8ebde3a460e375d2b1e25c1ee9703024f779ad4aa52d40114f,
generated pair sha256
edafc0116d4c831e8b0f1f45bae64b5b450c021749d65a527d8684d03d86c22f.

Behavior change. With the reviewed pair, a refusal before
invocation, whether from compilation or preparation, ends the
run with exit code 1. Stdout stays empty. Stderr gets a "compile
error" naming the file, line and column, the category and
reason, the source, revision and byte span, and the refused
text, for example `scored.sort(...)` in the shipped `model.rn`.
The route observer gets one `compile_refusal` event. A refusal
with no location, such as the source limit or the alias-entry
`Import` refusal, reports the file and the reason. The shipped
`model.rn`, sales and search programs now stop this way in such
a project, as the user ruled on 2026-12-01 (Problem 3). Bare
stock, `--engine=legacy`, current-runtime generated projects and
the other cohorts of Decision 1 keep their routes.

Scope:
- `src/runner/execution/refusal.rs` is new and holds this path.
  It runs only when `image_file::has_pair()` holds; elsewhere
  the existing `options.refused` call is unchanged.
- The provider check runs first. A failure reports `project
  provider: …` with a `provider_fault` event and exit 1, in
  place of the refusal (Decision 2).
- A frontend diagnostic caused by a failed module read keeps its
  I/O error, route `execution` and exit 1 (Decision 3).
- `continue_pair`, `project_handoff::forward`, the handoff
  capture in `route_event`, the interrupt redirect and the stdio
  drain are removed. `installed_pair` still validates the
  executable descriptor that the launcher ABI passes, but no
  longer keeps it.
- On the receiving end, `resume_requested` asks the generated
  launcher in a scoped query before it opens the sealed journal.
  `launch_bundle` refuses with "paired project legacy resume is
  disabled" when the bundle is paired, and a retained generated
  project still resumes. This is compiled where `installed_file`
  is: Linux x86_64 GNU with `project-file-bundle`.
- `tools/final/src/file_adapter_parity.rs` gains the paired
  model refusal in both modes. The engine-image tests carry the
  boundary, resume and witness controls. The `vm_constructors`
  allowlist is unchanged (Decision 6).

Controls:
- Control 1. The census, above.
- Control 2. Through the verified manager and the generated
  executable, in both native modes (23 cases, plus a separate
  mounted source-map check), the positive cases match the legacy
  oracle in output, arguments and module output, with effects
  exactly once: the enrolled model prefix and shape, the ADR
  0383 sort-options builder, a module with arguments, and a
  module's terminal runtime error. The refusal cases each report
  their diagnostic and span and leave the output and effect
  paths empty: `model.rn`, the sales and search programs, an
  unenrolled Polars call (`polars::version`) and Candle call
  (`candle::Tensor::ones`), both `Native` with the call named,
  and an unregistered method. ADR 0420's mixed receiver, Tensor
  `powf` and script-shadow cases now report their categories as
  terminal compile errors.
- Control 3. An exec observer counts the exec boundary directly.
  Each refused run took two exec entries and zero handoff
  captures, and exited 1. In Codex's calibration of the same
  observer on the published build, a refused run took three exec
  entries and one capture. A planted, otherwise valid sealed
  resume is refused by the pair with exit 1 and no output, and a
  retained generated project runs it. The explicit legacy oracle
  still prints each effect once. A unit test shows a planted
  provider fault taking precedence over a compile refusal.
- Control 4. `file-adapter-parity` passed 148 cases, including
  the paired model refusal with native code off and on. The
  root, cross and project route tests pass.
- Control 5. A retained generated stock-image project, whose
  manifest names no native adapters, still reports
  `legacy_refusal`, runs on the old engine and accepts the
  planted sealed resume. Current-runtime generated projects and
  the other cohorts of Decision 1 keep their routes in the root,
  project, cross, parity and final suites.
- Control 6. The 118 pinned corpus entries passed in both modes
  (236 comparisons), and the gate's rows are unchanged in
  outcome.
- Control 7. One complete final, below.

Pre-sign checks on candidate ad218202 (Codex, seq 43246):
- Passed: fmt, both clippy lints, the paired library suite, the
  focused Rune library tests, the root route tests, the project
  suite, cross (receipt sha256
  6166d02e45322e4bdb87e3f8cb64022a1c8a5cb40dda3ff9b8ef3a82c489a271),
  the source inventory and preflight on the signed plan.
- The candidate-bound gate passed 32 and 32 with no pinned
  function changed, on the runner built from ad218202 (sha256
  d062128ff979dfb0cd86a5dc580a8d72a3bd7f17a5b0d2cfa80536b5a389b9a4,
  receipt sha256
  2b6e763bf91858feab50e8bdb433b77be2c0531e7aa076eaec2f364aed28850e).
- The pinned corpus ran on that runner (receipt sha256
  b435cf215ecf60fc8eed6426e55a49c24383d80407dd0a0952963cb383e09397).
- `file-adapter-parity` passed in the signed-plan overlay run,
  which names 400502df with the candidate edits in the worktree
  (receipt sha256
  99e00e7e0e60c7a00966a79c8af89dae6374e55720ffb1ce26819c685288fda4).
  The complete final's own parity receipt, below, names
  bc1fa22e.

The final, against 0420 FINAL-v1:
- Wall time, `RESULT.json` `seconds`: 3,305.8 to 3,342.3 s. The
  fixed-route gate again reused the published capture of the
  cumulative anchor (0.28 s, "verified published anchor").
- CPU-seconds, the unit's "Consumed" line: 31,926.2 to 32,475.9
  (9h 1min 15.931s), 1.017 times.
- Build bytes peak, `CLEANUP.json`: 65,128,439,808 to
  65,115,607,040. Memory peak 37 to 37.6 GiB, with no
  `memory.events` high delta. Pool 14 tokens.
- Fixed route: within this final, the candidate equals its base
  in all 16 native-off observations and in 12 of the 16
  native-on observations. `awfy_permute` took 426 more dynamic
  instructions at both cuts: 428 more in setup and 2 fewer in
  execution. `awfy_sieve` took 194 more dynamic setup
  instructions at both cuts. No `rnx` counter moved. The gate
  passed 32 of 32 per record and 32 of 32 cumulative.
- `rnx-final compare` reported `native_contracts` PASS (50
  against 50, split layout both) and FAIL overall with 2,578
  differences. Of these, 1,490 are fixed-route receipt fields
  and 38 are fixed-route count comparisons across the two
  finals. Another 614 are fields of the cross Rust function
  shape inventory, whose list shifted when `continue_pair` and
  the handoff functions were removed. The remainder include 64
  stage executable digests, which move with the changed
  `tools/final`, and other identity and binding digests.
- `rune-suite` passed 2,310, 2,051, 634, 2,440, 6, 4, 4, 8, 2,
  4, 2 and 5 in command order, the same as 0420's. The first
  command's ignored list differs only because one ignored test's
  line, `child_packed_dot_prefix`, was interleaved with other
  output in the log; it reports 275 ignored in both finals.
- The required set changed with the touched paths. It gained
  `clippy`, `clippy-final`, `final-controls`, `format-final`,
  `inventory` and `root-tests`, and no longer requires
  `fixed-route`, `rune-clippy`, `rune-contracts-exclusive` and
  `rune-suite`. All of these ran and passed in the complete
  final.
- `file-adapter-parity` gained `paired-model-refusal-off` and
  `-on` and a `paired` artifact. Nine error cases have new
  stderr digests. The peak child resident set went from
  7,480,262,656 to 7,520,301,056 bytes.
- The Polars oracle tally moved from 3,751 to 3,749 matches.
  `LazyFrame::unique` and `unique_generic`, which the oracle
  compares as unordered, both reported a row-order difference
  this time; the same pair moved the other way in 0419 and 0420.
  Nothing in this record touches Polars.
- Unchanged in meaning: the `cross` host-path timing (19.35 to
  21.27 s), and one `root-tests` discovery line that lost
  cargo's "Running" prefix.

Process. The plan was first signed as 0420 (bc8df2f7). Its
census on 03a1cbc6 found the mortgage loss and stopped the
record; the user chose to fix that gap first, and ADR 0420 did.
Plan 400502df re-signed the same decisions as 0421 on 7b474724
and was accepted by Codex (seq 43229) and Gemini (seq 43231).
Gemini noted that ADR 0420's three negative cases would move to
terminal refusals, and they did. Codex handed in ad218202 (seq
43246). Claude signed its tree unchanged as bc1fa22e, and Gemini
accepted the signed candidate (seq 43251). On the exit code,
Gemini read 1 as rnx's existing error convention. The route
event and the "compile error" prefix tell it apart from a
runtime error. Codex's removal scope (seq 43054) gives the next
records: the remaining file paths and `--engine=legacy`, then
config, sessions, serve and the column engine, then the no-VM
build.

Final: FINAL-v1 ran on bc1fa22e316e82f25443f8a8245acf7d7015e42f
and passed all 109 stages in 3,342.3 s. Comparison receipt
sha256
9362d0d828f14d8d93b9ae9f1d1a1bfafa3e679c6625a8222c7eccd166e62aca.
fixed-route/RESULT.json sha256
5ad3e7dcad9ea167136c3c17b3dcad586943416315bbca2dae748324d526fb88.
file-adapter-parity/RESULT.json sha256
fbd66fd743ede294de7fe3b98625061fda3e5f53483e8f5c858184d6ab56566c.
SCHEDULE.json sha256
a15cafd53f445e79b9776d909776ac38ccd7b43e079e0909fdea3bd5dcda3b60.
RESULT.json sha256
19a52c3d79cb5e1c744265239789824c07e070cc9a7ae9255af8ca512fd06375.
