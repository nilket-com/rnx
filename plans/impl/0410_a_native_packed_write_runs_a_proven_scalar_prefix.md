# Implementation plan 0410: A native packed write runs a proven scalar prefix

Status: Proposed

Paired ADR:
../adr/0410_a_native_packed_write_runs_a_proven_scalar_prefix.md.

1. Baseline. Confirm or redo the freeze of Decision 7 by hash
   before any engine edit, record the installed runner's hash,
   host, CPU and power settings on the published base 0c645519,
   and measure the phase split of Decision 5: whole invocation,
   repeated native entry into allocated scratch, and the staging
   and write-back copies, on the same warmed inputs. Send the
   evidence. A follower in rnx-bench carries any new driver,
   with tab-indented Python, because new Python cannot enter
   rnx.
2. Feasibility, per Decision 5, in its order: the pinned listing
   of the prefix loop, the audit with its plants, then one
   bounded scratch prototype at both sizes. Stop and report at
   the first that fails, with no scored gate and no final.
3. The change and its controls. Before hand-off run fmt,
   rune-clippy, the library tests of the changed code with the
   native and simulator tests, the gap_hunt lowering tests and
   both stack-boundary tests if lowering changed, the Miri
   subsets that cover the changed code if they exist, preflight,
   the targeted packed_array root integration test, the
   comparison's parity, the corpus in both modes, and verify the
   source inventory against the base. Add no Python file to rnx.
   Commit the complete candidate unsigned, including its
   controls. Run the scored gate and the paired timing on the
   installed runner built from that commit, record the source
   commit and runner SHA-256 with both receipts, and hand in
   that commit. A replacement unsigned candidate requires fresh
   scores for both.
4. Review, signing, one complete final, Results.

## Results

Outcome: accepted. The proven scalar prefix cut the AXPY
writer's paired slope to 0.609 times the base at 65,536 elements
and 0.723 times at 1,000,000, against the 0.80 limit at each
size, with exact outputs, all 32 per-record and 32 cumulative
fixed-route rows passing, and one complete final passing all 109
stages.

Scope: `lower/writer_prefix.rs` recognizes the straight-line
two-charge write-pair subset structurally (header compare and
branch, two F64 reads of distinct operands at the induction, the
coefficient multiply, the add, the sole charged store, the unit
increment and the back jump, nothing else charged) and emits the
prefix before the scalar header: `end = umin(umin(dst_len,
src_len), umin(limit, fuel >> 1))`, entered only when `j == 0`,
`limit > 0` and `end != 0`, one `select_spectre_guard(j < end,
j, 0)` for both operand addresses, 8-byte loads and store, and
the multiply and add in their original order. At the boundary
the lowering sets the induction and store progress to the
completed count, debits two charges per body, restores the
constant slots, the last product and the literal coefficient,
writes the body's write mask, and enters the unchanged scalar
header. The coefficient is the literal of the scored sources or
an F64 entry guard. The post-store-charge writer, the carried
`cumsum` writer and the three-array writers keep their prior
lowering. `audit/writer_prefix.rs` admits a prefix access only
when its clamp bound is a minimum of exactly the destination
length, the source length, the limit loaded from its slot and
the exit record's fuel shifted right by one, the same clamp
serves the destination load, the source load and the store, the
clamp's true edge dominates the access, and the clamped index is
the loop's own induction (incremented by one on the back edge,
entered at zero from a single branch); a function with a prefix
limit must contain all three accesses.

Controls:
- Control 1. The comparison, below.
- Control 2. The write-pair and tiled-writer tests compare the
  checked interpreter, the simulator and the production native
  path at every initial fuel from zero through one past
  completion around both charge sites, on singleton, odd and
  even fixtures inside one tile and across tile boundaries,
  including an interior tile offered exactly its rows' fuel:
  exit, pc, remaining fuel, frame, store progress, write masks,
  the written prefix, the unchanged suffix and both sources. The
  literal coefficient enters the prefix from Rune source. The
  loop-invariant coefficient enters it from verified fixture
  bytecode that names the entry slot, because ordinary Rune
  source with a named coefficient emits a body `Copy` that the
  existing write-pair admission declines; source admission is
  unchanged. The Step 2 direct sealed-call sweep also matched
  the simulator for nonzero entry indices and nonpositive
  limits, which skip the prefix; the production entry refuses a
  nonpositive limit before native execution.
- Control 3. The audit accepts the prefix before and after
  optimization. The plant tests mutate the pre-optimization IR
  and reject omission of either length, a raw index, replacement
  of the source read's address with the destination read's
  address, and a store on the wrong edge of the guard. Every
  existing plant is still rejected.
- Control 4. Short operands, an operand naming the destination,
  an active destination reader, a retained destination alias and
  the same-owner refusal keep their checked-route outcomes.
- Control 5. Packed dot and the three-reader kernels keep their
  routes and pass their controls.
- Control 6. One complete final, below.

Pre-sign checks on candidate 2381cca6 (Codex, seq 42026): fmt,
preflight, the packed-array, region, native and gap_hunt library
groups, both stack-boundary tests, the root packed-array
integration test, complete rune-clippy, the Miri commit subset,
the corpus (118 rows in each native mode) and the source
inventory, byte-identical to the base, so no source transition
is needed.

Comparison. Decision 7, frozen protocol reused by hash (manifest
sha256
c464b996956e0f295cf3b1a1fae203da2ebbde1e3842e2a5a3942023be4a6b1b),
nano CPU 4 with turbo on, five paired rounds, the receipt bound
to plan 1bd158f7 and the 0.80 limit, base 0c645519 against the
runner built from 2381cca6 (sha256
87da52548c76e79c03fa0ef72e45baffc8ee723efcdad0745c2505ec8a63b980),
in median ns per element:
- 65,536 elements: base 2.238, candidate 1.342; median paired
  ratio 0.609 (rounds 0.726, 0.600, 0.609, 0.625, 0.591). Limit
  at most 0.80: held.
- 1,000,000 elements: base 2.452, candidate 1.715; median paired
  ratio 0.723 (rounds 0.723, 0.832, 0.757, 0.699, 0.678). Limit
  at most 0.80: held.
- Every slope was positive, every timed checksum matched scalar
  C, and 28 full-output comparisons matched bit for bit on
  singleton, odd, even and tile-boundary lengths with native
  code on and off.
- Context: scalar C took 0.302 and 0.455, same-rounding SIMD C
  0.178 and 0.302; rnx moved from 7.4 to 4.4 times scalar C at
  65,536 and from 5.4 to 3.8 times at 1,000,000.

The scratch prototype measured 0.640 and 0.623 under the same
protocol (scratch 81c7c109). The production candidate gained
more at 65,536 and less at 1,000,000; the 1,000,000 rounds also
spread more (1.665 to 2.036 ns per element). Step 1's phase
split on the base (whole invocation 2.395 and 3.063, warm native
entry 1.396 and 1.477, staging and write-back copies 0.219 and
0.604, measured separately and not additive) puts the copies at
about a fifth of the whole slope at 1,000,000, which makes them
the next measured cost. The feasibility listing still showed one
stack reload of the source base in the loop; register allocation
and liveness at the shared scalar continuation are the likely
cause, not established by a separate allocation variant, and it
was left unchanged.

The final, against 0409 FINAL-v1:
- Wall time, `RESULT.json` `seconds`: 3,300.66 to 3,366.5 s,
  1.020 times; this record sets no additional wall-time target.
- CPU-seconds, the unit's "Consumed" line: 32,819.0 to 32,334.4
  (8h 58min 54.383s), 0.985 times.
- Build bytes peak, `CLEANUP.json`: 65,688,928,256 to
  65,067,130,880. Memory peak 46.8 to 45.5 GiB, with no
  `memory.events` high delta. Pool 14 tokens.
- `rnx-final compare` reported `native_contracts` PASS (50
  against 50, split layout both) and FAIL overall with 1,507
  differences. Apart from record identity, producer and context
  digests and fixed-route receipt fields of a different baseline
  commit (0c645519 here, e7b03791 for 0409), they are 28
  fixed-route counts in the native-on rows, which this record's
  compile-time analysis changes by at most 0.018% of a row's
  total while the gate passed 32 of 32 per record and 32 of 32
  cumulative with a verified published anchor; the contracts
  source digest of `rune-suite` and `rune-contracts-exclusive`,
  which follows the changed engine source; and the
  `file-adapter-parity` peak child resident set, which varies
  per final. The 13 `declared_output` differences of ADR 0409 do
  not recur, because both finals now omit the key. `rune-suite`
  passed 2,392, 2,050, 634, 2,422, 6, 4, 4, 8, 2, 4, 2 and 5 in
  command order, as in 0409; the controls extend existing tests,
  so no test count changed, and the plant lines appear in the
  final's `rune-suite` log.

Process. The two-lane AXPY attempt at this number stopped at
feasibility (Codex, seq 41979) and was withdrawn unpublished.
Codex scoped this record from the listing counts (seq 41986).
Plan d59619ff was accepted by Gemini (seq 41998) and held by
Codex for the two-charge subset, the validators' claim and two
wording corrections (seq 41995); 1bd158f7 was accepted by Codex
(seq 42007) and Gemini (seq 42011), with Gemini's note on the
entry condition. Step 1 and the feasibility steps passed (seq
42017, 42019). Codex handed in candidate 2381cca6 (seq 42026),
and Claude signed its tree unchanged as c1b7646e.

Final: FINAL-v1 ran on c1b7646ee233b4118efa3a3b3e98f79d08c8e28d
and passed all 109 stages in 3,366.5 s. Comparison receipt
sha256
ddcebc62337a500fe1055d7cce2ddf842b93f565642f6760681ea133e408b495.
fixed-route/RESULT.json sha256
a94e0b05d608b37cf3305525adb66d1e34445bbd88b730944984c4434ae89270.
file-adapter-parity/RESULT.json sha256
1d5be56ab28671364e141967a2ff1684dbcfbe1bd696ece0f5447709c315d143.
SCHEDULE.json sha256
b4fd76bdc6f8138efb48dfb58001644821a76ac4b0a621e9f246e127b8a77941.
RESULT.json sha256
22b882ada28daf2bdef47c5dfeb1126af9d27cc78885eaa6e682108e50256cf1.
Candidate gate RESULT.json sha256
864e51e2ddcb8133348848cd0a6048185798390705e0b8a6bb04873ceb49ba8b;
paired timing RESULT.json sha256
88ade8a942651c0c2905d841e6fee844a44266867bb1df8b513df50abd161cbe.
