# Implementation plan 0512: A project with a Git runtime builds again

Plan: plans/adr/0512_a_project_with_a_git_runtime_builds_again.md.

## Changes

1. Add `git_manifest` to `tools/project/src/project_files.rs` and use it in
   `location`, `file_route` and `Recipe::resolve`, with two unit tests.
2. Write both settings of a shared build in one function in
   `cache_entry.rs`, with a test that reads them back as TOML.
3. Change the tag of `build_key` in `cache_identity.rs`.
4. Add `tools/project/tests/git_runtime.rs`. It makes one origin, two
   projects and a planted adapter in one cache. The projects start from
   lock files of the repository. The crates are fetched first, and the
   index and their archives are copied under the user's own Cargo lock. The
   path of the tool is read at run time, since the final runs
   `project-suite` from copies and releases the build directory early.
5. Explain the name `rnx-build` and the test in the tool's README.
6. Keep the caller's `MAKEFLAGS` in `engine/launcher/installed/image.sh`.

## Checks

```sh
cargo test --locked --manifest-path tools/project/Cargo.toml \
  --features test-support --test git_runtime -- --nocapture
cargo test --locked --manifest-path tools/project/Cargo.toml \
  --features test-support --lib
cargo clippy --locked --manifest-path tools/project/Cargo.toml \
  --all-targets --features test-support -- -D warnings
```

The first command has to fail on 282f3ab5 with only the test added, at
`lock`, and with only Change 1 added, at `build`.

Control 6 is run by hand on the commit, since it needs a terminal, or
Polars and Candle in the release profile. Control 7 runs the first command
under `make -j6` with a pool in a fifo and counts the inner compilers.

## Results

- The flag was tried on a crate of ten lines with a generated file, with
  Cargo 1.100.1. Without it the executable holds the path of the build
  directory twice, with it not at all. A program that prints
  `env!("OUT_DIR")` still holds it. `rustflags` from a configuration file
  applied together with the flag.
- The first version of this record, df26ef3d, on nano: format and Clippy
  are clean, and 113 library tests and the separate one pass. The Git test
  passes in 315 s alone on the machine, with at most 1,753 MiB in `TMPDIR`.
- The Git test alone on 282f3ab5 fails at `lock` after 8 s, with `No such
  file or directory (os error 2)`. With Change 1 it passes `lock` and fails
  at `build` after about 207 s, with the refusal. So each repair is needed,
  and the test sees each fault.
- The code of this record, on nano: format and Clippy are clean. The Git
  test passes in 314 s alone on the machine, with at most 2,187 MiB in
  `TMPDIR` and nothing left there. The registry of its own makes the
  difference to the first version.
- Under a pool of six the test passes in 518 s. In 763 samples, one every
  half second over the whole test, there are never more than six inner
  compilers, and six in 56 samples.
- Without Change 6, under a pool of three, up to 28 inner compilers ran at
  once in samples 0.4 s apart, over about the first 70 s. `MAKEFLAGS` was
  set in `image.sh` and empty in the Cargo that it started.
- The stage `project-suite` took 152 s in the final of ADR 0511.

The review by two other models found no fault in the three source files.
Both found that the test shared the user's registry without Cargo's lock,
the second also in the first repair, which still had links into it. They
asked for the sentences on build scripts, on locks of an earlier and a later
tool, on panic locations and on the relative name.
