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
