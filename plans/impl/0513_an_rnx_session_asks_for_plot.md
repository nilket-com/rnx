# Implementation plan 0513: An rnx session asks for plot

Plan: plans/adr/0513_an_rnx_session_asks_for_plot.md.

## Changes

1. Add the entry to `tools/project/src/catalog.rs`, the name to the error
   for an unknown adapter, and both statements to the test that writes a
   Git declaration.
2. Add a test of three roots inside each other to the fingerprint tests. It
   counts the reused trees when `test-support` is on.
3. Say in the adapter's README how to get it, for the prompt and for a
   project, name it in the README of the repository, and correct the list
   of adapters in the README of the project tool, where Candle is missing.

## Checks

```sh
cargo test --locked --manifest-path tools/project/Cargo.toml -- \
  --test-threads=1
cargo test --locked --manifest-path tools/project/Cargo.toml \
  --features test-support -- --test-threads=1
cargo clippy --locked --manifest-path tools/project/Cargo.toml \
  --all-targets --features test-support -- -D warnings
```

`:dep` fetches the revision that rnx was built from. So Controls 1 to 3
and 5 run against a private origin that holds the commit, as record 0067
did, or against `RNX_DEP_RUNTIME`, which shares no build directory and
cannot stand for Control 3.

The directory of Control 3 is `<cache>/build/<key>`, with the key of the
shared build in the lock. The trace is `strace -f -e trace=file` on
`rnx project run`, searched for that path and for `rnx-build`.

Measure the first `:dep plot` with an empty cache, a second session, a
second project, and the space of the entry on the disk.

## Results

- A project that names `adapters/plot` by path, with rnx from 282f3ab5 on
  nano, offline, one run each: the first lock takes 1.6 s, the build
  69.9 s and the run 0.24 s. A second project builds in 1.4 s. The entry
  in the cache has 895 MB, of which 862 MB are Cargo's build directory.
  This is a private build. The shared one from Git is not measured yet.
