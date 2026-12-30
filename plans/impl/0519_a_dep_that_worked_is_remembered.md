# Implementation plan 0519: A `:dep` that worked is remembered

Plan: plans/adr/0519_a_dep_that_worked_is_remembered.md.

## Changes

1. `tools/project/src/workflow/remembered.rs`: the record, `recall` and
   `remember`, with tests of the record and its name.
2. `workflow/transition.rs`: a request asks `recall` first, and calls
   `remember` after its last check. `prepared_session` takes whether the Git
   sources are read in full.
3. `cache_entry.rs`: `published`, and `compiler` as a function of its own.
4. `maintenance/linux.rs`: the name of the directory.
5. `tests/git_runtime.rs`: the test program can be the built-in tool, and
   Controls 2 to 6 run in the sandbox of ADR 0512, without a network. A
   request chooses its crates anew and refuses a withdrawn version, so the
   sandbox clears these marks in its copy of the index.
6. `tools/project/README.md` and the install commands of `README.md`.

## Checks

```sh
cargo test --locked --manifest-path tools/project/Cargo.toml -- \
  --test-threads=1
cargo clippy --locked --manifest-path tools/project/Cargo.toml \
  --all-targets --features test-support -- -D warnings
```

Controls 1 and 7 need an rnx that is installed from a Git revision, so they
run by hand on nano, as those of ADR 0515 did.

## Results

Controls 1 and 7 ran by hand on the quiet nano. "Before" is an rnx of
17c3cb99, and "after" is one of that commit with this change, each from a
clean clone with its own home, Cargo home and cache. A session is timed from
Enter after `:dep plot` to the last output before the prompt.

| Session | Before | After |
|---|---|---|
| first, with compilation | 86.0 s | 85.8 s |
| later | 14.48, 14.47, 13.96 s | 0.10, 0.09, 0.10 s |

`plot::svg` of a small page gives the same bytes in every session. The page
of ADR 0513, Control 2, is the same from a first and from a remembered
session: 18,266 bytes of SVG and 33,414 bytes of PNG.

On a second machine, on the base of this record, the tests with Controls 2
to 6 and Clippy pass.

Not run yet: the gate.
