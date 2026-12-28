# Implementation plan 0509: A notebook shows a plot

Plan: plans/adr/0509_a_notebook_shows_a_plot.md.

## Changes

1. Admit a unary owned tree with byte leaves in the session's fallible
   opaque factory. Check the registered native type and charge the retained
   buffer capacity. Record all plot registrations in the routing inventory.
2. Use the existing page reader and 2x renderer for `plot::show`. Register
   the label and optional image presenters in `rnx-plot`.
3. Ask for an image only during a negotiated worker execution. Bind the
   extra frame allowance to its request id and reset it on settlement.
4. Check the PNG envelope independently in the kernel. Publish the MIME
   bundle and its logical dimensions in the same execute result.

## Checks

Run the root library tests, the plot adapter suite and the Jupyter suite.
To exercise the actual worker under the kernel supervisor, build both
from one tree. From the repository root with Cargo's default target paths:

```sh
cargo test --locked -p rune --lib --features fmt,execution,native-code,workspace module::opaque
cargo build --locked --manifest-path adapters/plot/Cargo.toml
RNX_PLOT_WORKER="$PWD/adapters/plot/target/debug/rnx-plot" \
  cargo test --locked --manifest-path jupyter/Cargo.toml --lib \
  notebook_images_on_both_engines -- --ignored
```

## Results

- All four Rune opaque registration tests passed. The unary tree test
  checks missing and mismatched types, a successful registration and a
  duplicate name. Failed registrations leave no extra item or factory.
- Both engines retain and redisplay a picture. A client omitting the
  image request gets its label. A 1000 by 1000 page produced identical
  342,732-byte base64 strings through both worker clients. A dense 2000
  by 2000 page exceeded the PNG limit and left its label. The next cell
  returned `42`.
- Unit tests cover old replies, unsolicited images, an unrelated request
  id, malformed fields and PNGs, and the continued presence of plain
  text and allowed HTML. The routing inventory includes the plot
  adapter. A maximum-sized base64 string, both text forms and a 64 KiB
  parent header fit the wire encoder in one publication.
- The first version of this record passed the wide run on nano, on ADR
  0508: the gate and its controller, 458 controls of `tools/final`, the
  fork's library suites (650 tests without the engine, 2,187 with it,
  2,545 with native code, 2,515 optimized), the root suites (848, 776
  without default features, 787 with the built-in allocator only), 56
  shared contracts, Clippy, the cross builds, the image stage, the
  Polars suite, the HTTP tests and the Jupyter stage of the final.
- The repairs after the review changed only the plot adapter and the
  documents. Format, Clippy and the tests of `rnx-plot` and
  `rnx-plot-core` passed on nano with them.
- On strix, the first version passed the optional worker test on both
  engines, and the 24 approved chart files and the poster kept their
  bytes.
- Instructions, from ADR 0508 to this record:

  | Program | Before | After | Change |
  |---|---:|---:|---:|
  | returns `42` | 31,545,375 | 31,545,908 | +533 |
  | REPL without a file | 28,814,278 | 28,841,028 | +26,750 |

  The other REPL rows grow by 53,310 to 53,440 (0.09 to 0.10 %).
- The exported engine grows from 29,762,456 to 29,772,160 bytes and rnx
  from 63,779,240 to 63,792,088. The helper is identical.
- The example of the adapter's README, through a Jupyter client on both
  engines with the repaired version: a PNG of 22,524 bytes, shown at 640
  by 360. A picture bound to a name is shown when a later cell enters
  the name, and a semicolon after the name shows nothing. A wrong page
  gives the texts of the README. A later cell works each time.
- Control 7, with the repaired version on nano: 20 of 20 different
  pictures of 1,021,567 to 1,025,532 bytes arrive on both engines, sent
  without a pause. A client that is stopped for 4 s loses some. It got
  12 of 20 on nano, and 7 on strix with a build on ADR 0506. The count
  depends on the machine and is not a promise. A later cell works.
- After the review, the naming check of the repository refused the name
  of one variable in a test. It was renamed, and one sentence of the
  README moved. Both reviewers read this version, and it was signed with
  the same tree.

The review by two other models found:

- The README told the reader to write `plot::show(page)?` on either
  engine, and the legacy one does not print the error of a wrong page.
  That is so for every `?` that leaves a cell and older than this
  record. The README gives both texts and the form that shows the error,
  and a test holds them.
- The README did not say that a function cannot return a picture on the
  execution engine, nor the plan what happens to a client that does not
  read.
- A page with too many pixels named the field `scale`, which `show` does
  not take.
- Open, and older than this record: some texts name the type
  `::plot::Picture` with its leading `::`.

### Departures

- Decision 4 promises too much. The 2 MiB is what the kernel holds for a
  client and has not finished writing. A client that reads too slowly is
  disconnected too, and loses what was sent in between. How slowly is
  too slowly depends on the socket buffers and was not measured. Control
  7 is a measurement: on nano a client that reads without a pause got
  all twenty pictures. This was found while the final ran, and both
  reviewers agreed to correct it here.
- The test that holds the texts of the README for a wrong page looks at
  the output of both forms together. It would pass if the two swapped
  their texts. The runs through Jupyter told them apart. A stricter test
  comes with the next record that changes the adapter.

### The final

FINAL-v1 on the signed 1ebecbcb is the one complete final. It passed all
123 checks in 4,209.1 s (RESULT 4782bdfe). Its gate (RESULT 8f8670e0)
gave the same 32 per-record and 32 cumulative rows as the run on the
signed commit before it. It started with 195.8 GB free by its own record
and ended with 136.9 GB. The lowest was 125.4 GB, read every 5 s; the
start less the peak of the build is 123.5 GB. The user's history file is
unchanged: SHA-256 24fab795.
