# Implementation plan 0420: A Tensor method name no longer hides scalar abs and round in a project file

Status: Proposed

Paired ADR:
../adr/0420_a_tensor_method_name_no_longer_hides_scalar_abs_and_round_in_a_project_file.md.

1. The change and its controls, per Decisions 1 to 5. Read
   `Context::install_associated`, `Lower::call_numeric_method`,
   the file-unary provider path and the opaque-flow and
   plain-ingress proofs before designing; the design is the
   implementer's, within the decisions. Before hand-off run fmt,
   clippy for rnx and rune, the changed library tests, the route
   and project tests that cover the paired path,
   `file-adapter-parity`, preflight on the signed plan with the
   candidate changes in the worktree, the corpus in both modes,
   and the source inventory against the base. Add no Python file
   to rnx. Commit the complete candidate unsigned, including its
   controls. Run the scored gate on the installed runner built
   from that commit, record the source commit and runner SHA-256
   with the receipt, and hand in that commit. A replacement
   unsigned candidate requires a fresh gate.
2. Review, signing, one complete final, Results.

## Results

Outcome: accepted. On the Polars and Candle installed pair the
unedited `demos/01_mortgage.rn` now runs on the new engine with
no legacy continuation, through the verified project manager and
the generated pair in both native modes, and prints its
checked-in golden byte for byte. The fixed-route gate passed 32
of 32 per-record and 32 of 32 cumulative rows, and the one
complete final passed all 109 stages.

Scope: `function/numeric.rs` adds a `file_unary` bit beside
`closed`. In `Context::install_associated`, an `abs` or `round`
registered on a non-stock receiver as a file-unary method, from
the installing module's own validated descriptor, sets that bit
instead of closing the name. Every other provider still closes
it. `Context::numeric_plain_file_method` reads the state while
ignoring only `file_unary`; pending modules, the stock pair
certificates and every other closure still count.
`Lower::call_numeric_method` admits a scalar `abs` or `round`
when the method is fully open, as before, or when three things
hold. The body is lowered on the sealed file route
(`checked_files`). The body either has no opaque proof or its
proof marks the receiver `Plain`. And
`numeric_plain_file_method` holds. Exact Tensor dispatch runs
before this call and is unchanged. A body with no opaque proof
on that route cannot hold an opaque value. Naming an opaque
factory, method or type outside the checked main refuses with
`OpaqueEntry`, and passing one as an argument, capturing it or
putting it in a container refuses with `OpaqueArgument`,
`OpaqueCapture` or `OpaqueContainer`. The script shadow check
(`numeric_script`) is unchanged. Helper lowering through
`host_callables.rs` passes `sealed_file: false`. No numeric
inference, opcode, value, payload variant or sealed entry was
added, and the legacy continuation is unchanged (Decision 5).

Controls:
- Control 1. `engine/image/tests/project-scalar-methods.sh`
  builds the Candle and Polars project once and runs each case
  through `--engine=legacy`, the verified manager and the
  generated pair directly, with native code off and on. The
  mortgage and the indexed copy 00179 route to the execution
  engine with one execution event per run and match the legacy
  output and `demos/out/01_mortgage.txt` byte for byte.
- Control 2. The checked-in `shapes` case calls these methods on
  literal, tuple, parameter, conditional and loop-carried
  receivers, with -0.0, NaN and 2.5, on the pair and on bare
  stock; each matches legacy byte for byte. The checked-file
  unit control compares `abs` and `round` at -0.0 and NaN, and
  `round` alone at -2.5 and 2.5, by binary64 bits. In review
  Codex ran a supplemental source with all three methods on each
  of the five receiver shapes, on the same pre-sign pair and on
  bare stock in both modes. Both automatic routes executed and
  matched the paired legacy output byte for byte (receipt list
  sha256
  01967a93da50feadf9c098bab7039050560fcf25600f7fdc70b1ca58db64624d).
  `true.abs()` and `i64::MIN.abs()` route to execution, print
  the preceding marker once and exit 1. Each prints the same
  located runtime error as legacy and bare stock: "no method
  `abs` on `std::bool`" and "Numerical overflow".
- Control 3. Tensor `abs`, `round` and `sqrt` on the features
  fixture still dispatch to Tensor and print `[192, 192, 192,
  -3.0]` beside a helper's scalar `round`, as legacy does. The
  mixed scalar and Tensor receiver keeps `OpaqueReturn`, and
  Tensor `powf` keeps `OpaqueReceiver`.
- Control 4. A script that defines its own `abs` keeps `Method`.
  Unit controls show that a pending module and an extra
  non-file-unary `round` provider still close the name, that a
  competing f64 `abs` handler is refused and closes it, and that
  the published `numeric_method` keeps `file_unary` closed
  outside this route.
- Control 5. 00309 and 00348 run through frozen file-entry
  wrappers of their indexed bodies on the generated pair, with
  input digests recorded, while their IDs stay in the ordinary
  corpus lane. The 118 pinned corpus entries passed in both
  modes (236 comparisons), and `file-adapter-parity` passed.
- Control 6. One complete final, below.

Pre-sign checks on candidate 65f82bec (Codex, seq 43164): fmt,
clippy for rnx and rune, the changed Rune library groups, the
root route tests, the project suite, the preflight on the signed
plan, and the source inventory. The other receipts:
- The candidate-bound gate passed 32 and 32 with no pinned
  source change, on the runner built from 65f82bec (sha256
  c68b1380c615743afb5bdd02448dbe0dcde303c5bb013021f1395f78061e078a,
  receipt sha256
  f56c186809b15cbf2bf19b7e6cade0e93c92fb74221ea15b619cdae868eb6383).
- The pinned corpus ran on that runner (receipt sha256
  6bc98cbb8d3d3bcd89f273bcb939dd3f696ae276dcd6465439911f98d8654090).
- `file-adapter-parity` ran on 06cbdcf3, whose production tree
  equals the candidate's; the next commit only declared the
  CSV's id column in the Tensor test fixture, and the corrected
  cases were replayed on the same built pair (receipt sha256
  88513ea769848a950cab08229ae88fae525d5c9611b9e39773cdd5887ef6b43f).
Codex then freed 22,305,792,000 bytes of reproducible Cargo
internals from its published 0393, 0398, 0404 and 0405 scratch
so that the final cleared its disk admission floor (seq 43173).

The final, against 0419 FINAL-v1:
- Wall time, `RESULT.json` `seconds`: 3,307.0 to 3,305.8 s. The
  fixed-route gate again reused the published capture of the
  cumulative anchor (0.29 s, "verified published anchor").
- CPU-seconds, the unit's "Consumed" line: 32,924.5 to 31,926.2
  (8h 52min 6.174s), 0.970 times.
- Build bytes peak, `CLEANUP.json`: 65,093,038,080 to
  65,128,439,808. Memory peak 43 to 37 GiB, with no
  `memory.events` high delta. Pool 14 tokens.
- Fixed route: within this final the dynamic table has 16
  native-off and 16 native-on observations, at the one-pass and
  five-pass cuts. The candidate equals its base on all
  native-off observations. 14 native-on observations took 4
  fewer dynamic setup instructions; they are seven native-on T
  gate rows, each with the same -4 at both cuts. All W rows and
  the eighth native-on T row are unchanged. No `rnx` or
  execution counter moved. The compare's other counter
  differences set the two finals' baselines, 43740fcc and
  03a1cbc6, against each other and repeat ADR 0419's own setup
  movement.
- `rnx-final compare` reported `native_contracts` PASS (50
  against 50, split layout both) and FAIL overall with 1,959
  differences, which are identity, binding, digest, timing and
  the counters above.
- `rune-suite` passed 2,310, 2,051, 634, 2,440, 6, 4, 4, 8, 2,
  4, 2 and 5 in command order. The one new name, in the first,
  second and fourth commands, is
  `compile::context::numeric_tests::file_unary_names_only_reopen_for_plain_files_with_stock_certificates`.
  The pair test extends an existing test.
- The required set grew by `clippy-engine-image`,
  `engine-image-controls` and `format-engine-image`, because the
  record adds `engine/image/tests/project-scalar-methods.sh`.
- The Polars oracle tally moved from 3,750 to 3,751 matches. Row
  1917, `polars_lazy__frame__lazyframe__unique`
  (`LazyFrame::unique`), moved from a row-order difference to a
  match. Its sibling `unique_generic` had made the same move in
  0419's final and matched in both. The oracle compares both as
  unordered. Nothing in this record touches Polars.
- Unchanged in meaning: the `cross` host-path timing (23.35 to
  19.35 s), the `file-adapter-parity` peak child resident set
  (7,783,354,368 to 7,480,262,656 bytes) and the stderr digests
  of its error cases, and one `root-tests` discovery line
  carrying cargo's "Running" prefix.

Process. The withdrawn plan bc8df2f7, which would have cut the
paired continuation, stopped on its census (Codex, seq 43115).
The user chose to fix this gap first. Codex scoped the cause
read-only (seq 43133). Plan ec216834 was accepted by Gemini (seq
43145) and held by Codex (seq 43142) for three wording fixes:
the receiver is proved plain, not numeric; runtime errors stay
runtime errors; and the test-mode rows need file wrappers. Plan
98554fe1 was accepted by Codex (seq 43154) and Gemini (seq
43157). Codex handed in 65f82bec. Claude signed its tree
unchanged as 47d5893c, and Gemini accepted the signed candidate
(seq 43177). The sunset plan follows as 0421, with a fresh
census on this record's base.

Final: FINAL-v1 ran on 47d5893cb3734acb7c012a42ad472df1ad8dc1ce
and passed all 109 stages in 3,305.8 s. Comparison receipt
sha256
ecda78d994c6bdeea6a90e25f11effb341d8ac83cfcdc6aa57aebd4a0dde53c2.
fixed-route/RESULT.json sha256
fbc8ac88bafa3c82f75a1d5dc52b8e9f98baae095d6312e60d3e7222ef78e3ad.
file-adapter-parity/RESULT.json sha256
bfa4914a2f2414bcd7f2b6f0663f178ae6321d74eec390619096068f33fd6e17.
SCHEDULE.json sha256
2c8143aba3b52deefaea92ce3f7891aa8799720b1595d39aa87e50c739342a18.
RESULT.json sha256
e8c6d2af9d4c0b770cf06f8f802458ea043f73613643ebbd4ee025afa1fb7bc8.
