# Implementation plan 0380: A file exports a tensor

Status: Proposed

Paired ADR: ../adr/0380_a_file_exports_a_tensor.md.

1. The tensor export of Decisions 1 to 5, and the controls. Run
   rune-suite, rune-clippy, project-suite, root-tests and cross
   by their stage commands, the adapter stages the change
   touches, plus fmt, Clippy and preflight, and the fixed-route
   gate. Commit unsigned.
2. Review, signing, one complete final, Results.

## Results

Scope: in a checked synchronous file main, `to_dense(names)` on a proven
Candle tensor runs on the new engine. Its result is consumed either by
`?` or by an immediate match with one unguarded `Ok` arm and one
unguarded `Err` arm, each binding its payload to a variable or ignoring
it; `Ok` holds the block and `Err` holds stock's text as a plain string.
Storing the result first, a guarded arm, a nested pattern in an arm,
moving the block into a container, another argument count and a session
each keep their compile-time refusal. The registration is
`Module::file_names_producer`, generic in the receiver and result types:
it borrows a native receiver, takes a bounded list of names and returns
an owned native result. Candle enrolls this one method through it, and
stock's own `to_dense` callback stays registered unchanged. In the
linked image the operation is declaration shape 18, accepted only as
tensor to block. No opcode, value or payload variant, driver or
protected source changed.

The names are validated and copied by the engine under stock's limits, 1
to 4,096 names of 1 to 256 bytes each without duplicates, and the copy
is charged before the provider is called. A bad list reaches the adapter
as a reason, and the adapter writes stock's message for it, so nothing
is exported for invalid names. A moved vector or moved member gives
stock's message for a value that is not a list of names. The block is
charged when the store adopts it, after the provider made it; a block
over the cap fails the run with a capacity error and is released. The
export is not checked against the remaining credit beforehand, which
keeps stock's order among tensor errors; the exported numeric buffer has
one f32 or f64 per logical input element, and the retained block also
carries names and metadata.

Decision 4 expected no per-operation generic descriptor in the stock
runner. The record adds one stock type for the shape, the names packet,
not one per operation. The installed runner's relative relocations still
rose from 31,628 to 31,640 and the engine image's from 29,786 to 29,806,
counted from the binaries the finals of 0379 and 0380 kept. Which
symbols carry the added relocations was not broken down.

Two earlier unsigned commits had no final. 992eaf27 refused the
immediate match on a caught error, which the candidate admits under the
rule above. 111bc7c5 passed every row of its pre-sign screen but failed
the screen's closing source check, because the controller had been built
in the editing checkout; the accepted screen built it inside the frozen
candidate.

Controls:
- Control 1. `engine/image/tests/tensor-export.sh`, called from
  `file-adapters.sh`, runs forced stock once per case and compares the
  linked launcher with that output in both native modes. For the real
  model it compares the printed shape `(64, 1)`, name `score` and type
  f32, and checks the 64 exported f32 bit patterns against the model
  oracle's digest. For a 2 by 3 tensor exported as f32 and as f64 with
  reordered columns and new names, it checks every cell's bits against
  independently written values, and that the names list is still usable
  afterwards. A Candle test compares names, type, shape and every cell
  of the checked export with stock's on f32 and f64 tensors.
- Control 2. The same script runs ten name lists, each caught by a match
  and propagated by `?`, after a line of output: not a list, empty, a
  non-string member, a duplicate, a count that does not match the
  tensor, a duplicate together with a non-string member, a moved member,
  a moved list, 4,097 names and a 257-byte name. All twenty cases give
  stock's exit status, output and diagnostics in both native modes, with
  the earlier line printed. The script has no case for a tensor of the
  wrong rank, with an empty axis, of an unsupported element type or
  holding a non-finite value. A Candle test builds those directly: a
  rank-1 f32 tensor of 3, a 0 by 2 f32 tensor, 2 by 3 and 2 by 2 u8
  tensors, and a 1 by 2 f32 tensor holding a NaN. For each, the checked
  export returns stock's error text, with two valid names and with an
  empty list as the competing failure. A file can reach a non-finite
  tensor: during publication review, outside the committed tests, Codex
  ran a file that reads -1 from a CSV, takes its square root and exports
  it. The linked product and forced stock agreed in both native modes,
  including the earlier output: caught, exit 0 printing `interchange: a
  non-finite value at row 0, column "x"`; propagated, exit 1 with that
  error.
- Control 3. An engine test with a counted receiver and result covers
  the result dropped before the receiver and after it, an early return,
  `?`, a later panic, a fuel cut, cancellation and a result over the cap
  after it was made; each leaves the receiver released and as many
  results dropped as made. The image contract test runs an export
  against a counting provider, normally and with an oversized result,
  and ends with four tokens made, four released and none live.
- Control 4. The image contract test also shows that a provider without
  the declaration still opens and its export is refused before any
  effect, and that a declaration with the wrong result type is refused
  at open. A session refuses a call registered this way without running
  it. Wrong argument counts and a native in place of the names are
  refused at compile time. Codex's pre-sign run of all 118 public file
  entries, 236 invocations over both native modes, kept every route,
  output and exit. Cross passed.
- Control 5. No scored fixture exports a tensor. No engine function's
  instruction count differs between base and candidate in any scored
  profile, and every native-off row and every W row is unchanged. The 12
  added relocations cost the loader 144 instructions on every native-on
  T row. Beside that, libc `memcmp` is 8 instructions lower on seven
  kinds and unchanged on shared_rows, so native-on T setup rose 136 on
  those seven and 144 on shared_rows. Native code is mapped two pages
  higher with the same counts. Every row is inside its ordinary band.
- Control 6. One complete final.

The parity script of Controls 1 and 2 is committed but no final stage
calls it. Codex ran it before signing on 17a115b8, whose tree is the
signed candidate's, and it passed. The final ran the engine, Candle,
image contract and session tests above. Making the script a final stage,
with the non-finite file case added to it, is a tooling follow-up.

Decision 5: with file fallback disabled, `demos/candle/model.rn` now
first refuses at line 10, `df.with_dense(y.to_dense(["score"])?)?`, as
OpaqueReceiver, instead of at the inner `to_dense`. With fallback it
still prints stock's line, row 63 with 1.8203125 of 64 rows, and an
effect placed before the refusal prints once. This record's shape fits
none of the model's remaining calls as it stands: `with_dense` borrows a
frame and a block and returns a frame, `sort` takes names and an options
value, and the reads that follow are a column lookup by name, typed
column accessors, an indexed read and the height.

Final: one complete final, FINAL-v1, ran on
af40ea70327c6dfaa6cbe1e75f5cac1411f8d2b6 and passed all 107 stages in
3,813.7 s. Notable stages: rune-suite took 1,982.4 s,
production-cli-build 788.9 s, cross 736.9 s, file-provider-controls
366.5 s, fixed-route 239.1 s, rune-clippy 232.2 s, root-tests 194.6 s,
adapter-candle 155.0 s and engine-image-controls 39.7 s. Gate rows
passed 32 of 32 per-record and 32 of 32 cumulative on the ordinary
bands, with no exemption. fixed-route/RESULT.json sha256
c7e427227a69b8602062328eb81316def3346e0f77579adfb70bb3c882971206.
RESULT.json sha256:
1d7ad3baea46b1cbf50fe0dee66af667faf2a570c60618378e6992c740b7cb82
