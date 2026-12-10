# Implementation plan 0430: A file makes a filled packed array

Status: Proposed

Paired ADR: ../adr/0430_a_file_makes_a_filled_packed_array.md.

1. Baseline. On the published base b08a48ad, build the installed
   runner, record its hash and host, witness that
   `std::num::Array::filled` does not resolve today, and freeze
   both Control 7 sources by hash. A preliminary base timing is
   optional. Send the evidence.
2. The change and its controls. The legacy module function sits
   beside the pack constructors in `modules/num/array.rs`, the
   engine intrinsic beside `PACK_I64`..`PACK_BOOL` in
   `experimental_core`, and its lowering in
   `lower/packed_array.rs`'s `constructor`; that is the suggested
   shape, and a better one found in the code wins. The kind of a
   statically known fill reaches `packed_kind_hint` in
   `region/mod.rs`, by kind-specific intrinsics or otherwise.
   Develop on nano with quality mode and the scoped stages green
   before any gate or corpus run (ADR 0426); the Control 7
   measurement runs on strix. Before hand-off run fmt,
   rune-clippy, the library tests of the changed code with the
   native and simulator tests, the gap_hunt lowering tests and
   both stack-boundary tests if lowering changed, the Miri subsets
   that cover the changed code, preflight on the signed plan with
   the candidate changes in the worktree, the targeted
   packed_array root integration test, the corpus in both modes,
   and verify the source inventory against the base. Add no Python
   file to rnx. Commit the complete candidate unsigned, including
   its controls. Run the fixed-route gate and Control 7's
   comparison on the installed runner built from that commit,
   record the source commit and runner SHA-256 with both receipts,
   and hand in that commit.
3. Review, signing, one complete final on strix, Results.

## Results

Outcome: accepted. `std::num::Array::filled(len, value)` makes a
packed I64, F64 or Bool array of `len` copies of `value` on both
engines, with the argument checks, errors and fuel behavior of
Decisions 2 to 4. The fixed-route gate passed 32 of 32
per-record and 32 of 32 cumulative rows, the corpus passed all
236 cases in both native modes, and the one complete final on
strix passed all 113 stages in 1,861.8 s.

The measurement of Control 7, on idle strix CPU 4 with five
shuffled paired samples after one warmup per runner. Every
sample printed `-1.25` on the execution engine.

| Source and runner | Median wall | Range | Peak RSS |
|---|---:|---:|---:|
| Base b08a48ad: vector, then pack | 7.803 s | 7.784–7.834 s | 2.251 GiB |
| Candidate a41a3ff5: `filled`, then assign | 5.211 s | 5.169–5.248 s | 0.760 GiB |

The array no longer exists twice, so peak memory falls by two
thirds, and the wall time falls by a third. Each sample times
the whole process, from launch through allocation, fill,
assignment and output to exit, so the candidate takes about 52
ns per element end to end; the receipt has no phase timing.
Control 6 shows that the assignment loop stays in checked
execution, as Decision 5 expects: the packed writer admission
requires a packed source distinct from the destination, and this
loop reads none. That a native writer filling from the loop
index would close most of the remaining gap to the Scala
comparison's 0.36 to 0.57 s is the hypothesis of a later record.
The candidate runner was built from a41a3ff5, which has the same
tree as the signed f553841f.

Scope: the execution engine adds two packed intrinsics,
`FILLED_ARRAY` and `FILL_CHUNK`, inside the existing packed call
interval; `UNPACK_CHUNK` and `ARRAY_SET` moved up two
identifiers so that the interval stays contiguous and the pinned
dispatcher is byte-for-byte unchanged. `FILLED_ARRAY` converts
the length as `Vec::with_capacity` does, then checks the value,
then the backing bytes against `isize::MAX`
(`Kind::fill_bytes`), then Store room, and only then reserves a
private owner. `FILL_CHUNK` fills up to 4,096 elements per call,
and the chunk loop charges one work unit per chunk beyond the
ordinary bytecode charges, about 24,400 for 100,000,000
elements. `Array::fill_to` extends reserved storage without
reallocating and masks a Bool array's tail bits.
`packed_kind_hint` reads the static type of the fill operand at
the `FILLED_ARRAY` call, so a literal or otherwise statically
typed fill enters the same native packed loops as a packed
array, and a fill whose type is known only at run time does not.
The legacy module's `filled` converts the length, checks the
value and the byte limit in the same order and fills in one host
call. The new `ExpectedArrayFill` detail, shared by both
engines, is the only new detail variant.

Controls:
- Control 1. `tests/packed_array.rs` compares both engines with
  native code on and off for I64, F64 and Bool fills at lengths
  0, 1, 7, 8, 9, 65,537 and a U64 length, and for a negative
  length, a float length, F64 and I64 lengths past the layout
  limit, a vector value, a U64 value, an invalid length with an
  invalid value, and argument evaluation order.
- Control 2. A typed execution test and a legacy module test
  fill with `-0.0` and a NaN with payload `0x42` and read every
  element back bit for bit through indexing and unpacking.
- Control 3. For ten existing packed loop shapes (I64 sum and
  dot, Bool count, F64 sum, dot, filtered sum, AXPY, cumsum,
  fused write and the masked pipeline), filled and packed arrays
  give identical results and identical region entry counts under
  the production native cache and under the region simulator,
  and every packed shape entered the production native cache. A
  separate test checks that a filled Bool array's tail padding
  is zero at lengths 0, 1, 7, 8, 9 and 65,537. Native code on
  and off from the command line is covered by Control 1.
- Control 4. A fuel sweep over a fill of 12,289 Bool elements
  and a sliced invocation cancelled before the second fill
  chunk, after the first completed, leave the Store's entries
  and bytes as before the call; a fill refused for Store room
  allocates nothing; a completed fill is charged as a packed
  owner.
- Control 5. Every value and argument error of Control 1 matches
  on both engines.
- Control 6. A fill whose value comes from a parameter and the
  build loop of Control 7 both run with zero native entries and
  the expected results.
- Control 7. Above.
- Control 8. The final below.

| Final | Result | Wall | Receipt |
|---|---|---:|---|
| FINAL-v1 on strix, f553841f | PASS, 113 of 113 stages | 1,861.8 s | `RESULT.json` `4192d1b69eb536c1a859697392b4c848344ac60b7870f49e93f9da3e03f409fb` |

Receipts: the gate's `RESULT.json` SHA-256
`ed6c29bef0a8e6850a38e76644cdd15293f190b5a999661793af60e44bd15dff`,
the corpus
`59002e076967259668cfb4c70ff58d2f4acbcb753e5ac0e2658009c0d782c20c`,
the Control 7 `RESULT.json`
`31dae69dafbffc0cdc6f95d657fdeace8d60d7c4eaa2f1a84c271f2f5dfaa1cf`,
the base runner
`22e5b9fa3cf6fe1511c7a7e28f231153b654140a1b2747294470843a6b4c0961`
and the candidate runner
`4867548f8204bf773f44e9259c4d09a062e35666f38896931e597ac16a6ecfa0`,
kept outside git.

Review: Codex held the first draft for exact size errors,
observable bit and cancellation controls and an executable
paired benchmark (seq 44319), Gemini for the packed kind hint,
the error mapping and the NaN control (seq 44322); both accepted
the revision (seq 44343, 44348). Gemini accepted the signed
implementation with no findings (seq 44379).
