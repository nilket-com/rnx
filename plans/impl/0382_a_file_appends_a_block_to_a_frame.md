# Implementation plan 0382: A file appends a block to a frame

Status: Proposed

Paired ADR: ../adr/0382_a_file_appends_a_block_to_a_frame.md.

1. The frame method of Decisions 1 to 6, and the controls. Run
   rune-suite, rune-clippy, project-suite, root-tests, cross and
   file-adapter-parity by their stage commands, the adapter and
   image stages the change touches, plus fmt, Clippy and
   preflight, and the fixed-route gate. Commit unsigned.
2. Review, signing, one complete final, Results.

## Results

Scope: in a checked synchronous file main, `with_dense(block)` on a
proven Polars frame with a proven dense block runs on the new engine.
The call borrows both and returns an owned frame, or stock's `Err` text.
The result is consumed by `?` or by the immediate two-arm match that ADR
0380 admitted for a tensor's export; the match is admitted for a pair
whose argument and result types differ, so `Mlp.forward` keeps `?`
alone. The registration is `Module::file_pair_producer_to`, generic in
the receiver, argument and result types. The existing
`file_pair_producer`, which `Mlp.forward` uses, now delegates to it with
the argument and result types equal. The frontend and the bridge take
the argument's type from the registration and refuse a call whose
argument is not that type; a pair whose receiver and argument are the
same type is refused. In the linked image the call uses the existing
pair wire shape 5, renamed from forward to native pair, and the image
accepts it for frame, block, frame as well as for the forward pass. No
opcode, value or payload variant, driver or protected source changed,
and no descriptor was added to the stock runner.

Both sides call the same adapter function, which checks the height and
then lets Polars append the columns, so a block with the wrong height
and a repeated name reports the height. The frame is charged when the
store adopts it, after the provider made it. A frame over the cap fails
the run with a capacity error and is released.

Decision 2, the charge: each live frame is charged for its wrapper and
for Polars' estimate of its visible column-buffer bytes, including the
columns the result shares with the receiver. The block's columns are
copied into new ones. While the receiver and the result are both live,
the shared columns are counted in each. The estimate measures visible
bytes, not retained allocations, so it does not bound what a frame keeps
alive. The linked provider also accounts for its token and wrapper
storage. Each result has one charge, and releasing the result releases
it.

Controls:
- Control 1. `engine/image/tests/frame-append.sh`, called from
  `file-adapters.sh` in the parity stage, runs each case on the stock
  runner forced onto the old engine, on the stock runner in both native
  modes, where it must report the new engine, and on the linked product
  launcher in both native modes. All five runs must agree on exit
  status, output and diagnostics. The output holds the frame's display,
  with names, order and types, and the shape of a re-export of every
  column as f64. On the launcher runs the script also checks the digest
  of that re-export's cells. For the real model, cut after line 10, the
  digest is of 320 f64 bit patterns, 64 rows of `id`, `a`, `b`, `c` and
  `score`, taken from the notebook's independent expected values. For a
  two-row frame with one integer column and a two-column block with
  reordered columns, exported as f32 and as f64, from a frame and from a
  tensor, it is of independently written rows. The frame-export cases
  print the receiver's width and the block's names after the call, and
  the tensor cases pass the export as a temporary. The cells are checked
  on the launcher only; the stock runner on the new engine is compared
  through its printed output.
- Control 2. The same script gives a two-row frame a one-row block, a
  block whose column is named `id`, and a one-row block named `id`, each
  caught by a match and propagated by `?` after a line of output. All
  twelve cases, in both native modes on the stock runner and the
  launcher, give stock's exit status, output and diagnostics, 0 for the
  caught form and 1 for the propagated one, with the earlier line
  printed. The first and third report `with_dense: the block has 1 rows,
  the frame 2`, and the second reports Polars' error naming `id`.
- Control 3. An engine test with counted frame, block and result types
  releases the three in each of the six orders, reading each before its
  release, and covers an early return, `?`, a later panic, a fuel halt,
  cancellation and a result over the cap after it was made. After each
  run the store holds no entries and no bytes, and each role was made
  once and dropped once. The image contract test runs a file that drops
  the frame and the block before reading the result against a counting
  provider, normally and with a result credited over the cap; it ends
  with three tokens made, three released and none live. No committed
  counting test passes the block as a temporary. The model and tensor
  parity cases do, and compare results only. As supplemental evidence
  during publication review, Codex ran the same contract exercise on the
  final's engine image with the block passed inline, normally and over
  the cap after allocation; each run made three tokens, released three
  and left none live.
- Control 4. The image contract test shows that a provider without the
  declaration still opens and that a file calling `with_dense` is then
  refused before any effect, and that a declaration with the wrong
  result type is refused at open. The engine test refuses at compile
  time a receiver passed as its own argument, the receiver and argument
  swapped, no argument, two arguments and an argument that is not a
  native. A session forced onto the new engine refuses the call's line
  without printing the output before it, and runs the next line. The
  unmodified model with a line of output added at its start falls back
  in both native modes with that line printed once. The forward-pass
  cases and the Polars adapter's stock tests of `with_dense` pass
  unchanged. Outside the committed tests, Codex's pre-sign run of all
  118 public file entries in both native modes, 236 comparisons of three
  launches each, kept every route, output and exit. Cross passed.
- Control 5. No scored fixture calls `with_dense`. In the final every
  per-record row's candidate counts equal its base's, for one call and
  for five, in all 32 rows. Counted from the binaries the finals of 0381
  and 0382 kept, the installed runner has 31,640 relative relocations in
  both, and the engine image went from 29,806 to 29,799.
- Control 6. One complete final. The parity stage passed with 131 cases
  in its receipt, 25 more than in ADR 0381: `append-model`,
  `append-frame-f32`, `append-frame-f64`, `append-tensor-f32`,
  `append-tensor-f64`, `append-model-fallback` and the six
  `append-height`, `append-duplicate` and `append-both` cases with
  `-caught` or `-propagated`, each ending `-off` and `-on`, and
  `append-session-refusal`. The stage ran 960.3 s against 926.3 s, and
  its largest descendant reached 7,812,653,056 B.

Decision 6: with file fallback disabled, `demos/candle/model.rn` now
first refuses on line 11 as OpaqueReceiver. Codex's pre-sign run located
it at bytes 672 to 759, the whole `scored.sort(["score"],
polars::SortMultipleOptions::new().with_order_descending(true))?`
expression. The parity stage's `model-refusal` case now requires the
refusal's span to start at `scored.sort(` on line 11 and end with its
`?`, and requires the launcher to give the oracle's text. The calls
still ahead in the model are that sort with its options value, a column
lookup by name, the typed column accessors, an indexed read and the
height.

Codex's pre-sign evidence covered 25 stage commands on 7da66420, whose
tree is the signed candidate's. One supplemental run of final-controls
there failed its scheduler resource-path test because it inherited a
private Cargo target directory from Codex's shell; the same source
passed with the ordinary target path, and final-controls passed in the
final.

Final: one complete final, FINAL-v1, ran on
57c5da15ef96f8ba640540b7d58aacd1999f5a4c and passed all 108 stages in
3,909.8 s, 155.5 s less than ADR 0381's and 1,190.2 s under the limit.
Notable stages: rune-suite took 2,003.8 s, file-adapter-parity 960.3 s,
production-cli-build 690.0 s, cross 579.2 s, adapter-clippy 474.7 s,
file-provider-controls 349.2 s, adapter-polars 239.2 s, fixed-route
238.9 s, root-tests 212.1 s, rune-clippy 169.6 s, final-controls 120.1 s
and engine-image-controls 39.0 s. Gate rows passed 32 of 32 per-record
and 32 of 32 cumulative on the ordinary bands, with no exemption.
file-adapter-parity/RESULT.json sha256
e62308b950cd8ba0039e3f715ec8dad2ed3b0646a5a8133601df7dea02bc1706.
fixed-route/RESULT.json sha256
09945cd0a21f9dcc02993081a3b290007699211463a4f653ea6a317dbdecaf54.
RESULT.json sha256:
98e320d96aad707252db7c5f39473eeb3ccfcc1d08ef3878890907b2088532ca
