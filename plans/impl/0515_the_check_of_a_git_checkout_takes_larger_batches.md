# Implementation plan 0515: The check of a Git checkout takes larger batches

Plan: plans/adr/0515_the_check_of_a_git_checkout_takes_larger_batches.md.

## Changes

1. `batches` in `tools/project/src/git_inventory.rs` splits the rows of the
   tree, and `verify_root` uses it.
2. Two tests beside it, for Controls 1 and 2.
3. The revision in both install commands, and the sentence about `:dep plot`
   in `README.md`.

## Checks

```sh
cargo test --locked --manifest-path tools/project/Cargo.toml -- \
  --test-threads=1
cargo clippy --locked --manifest-path tools/project/Cargo.toml \
  --all-targets --features test-support -- -D warnings
```

Control 3 is three sessions each, with everything built, from the same
machine and the same Cargo home. The Git test of ADR 0512 covers a lock and
a build from Git.

## Results
