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

Outcome: accepted. The complete final of the signed commit passed all
123 checks. An installed rnx builds projects with adapters from its own
Git revision again, and `:dep polars` works.

### Before the signature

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

### Review

Another instance of Claude wrote the record. Claude on nano ran it,
found the third fault, and signed. Fable and Gemini reviewed. Gemini
held 430f1220 for the shared registry (seq 60680). Both accepted
41063e97 on plan 8dbc8962, Gemini in seq 60688 and Fable by message. It
was signed with the same trees as b3de0996 on plan 369f0faf.

### Controls 6 and 7

Control 6 ran on 41063e97, from an rnx built in a clean clone. The
GitHub address led to a local bare copy that has the commit, with a
Cargo home and a project cache of its own.

- `:dep polars` at a terminal restarts the session with Polars, and a
  call into Polars answers.
- A project with Candle and Polars from Git locks in 17 s and builds in
  876 s from an empty cache. A CSV goes through a frame, a tensor and
  the model and comes back as a frame of 64 x 5, on the embedded engine.
- A `[target.x86_64-unknown-linux-gnu]` table with `rustflags` in the
  user's configuration: the user's flag was there in all 466 samples
  that saw a compiler of the project's build. Lock, build and run pass.
- None of the three programs contains the path of the shared build
  directory.

Control 7 is above, under a pool of six. On the signed commit the stage
`project-suite` also ran alone under the final's controller, with its
pool of 14. It passed in 474 s, and in 237 samples, one every two
seconds, there were at most 11 inner compilers (RESULT b4f03ab2).

The script `image.sh` is an input of the engine image, so each cache
builds its project engine once more after this record.

### The gate and the final

The gate passed all 32 per-record rows against 282f3ab5 and all 32
cumulative rows. Every per-record row has the same count of instructions
as before. On the whole runs, every cumulative row is at least 0.81%
below its anchor.

FINAL-v1 on the signed b3de0996 is the one complete final. It passed all
123 checks in 4,401.3 s (RESULT 2c843c58). The stage `project-suite`
took 1,002 s in it. It started with 189.3 GB free by its own record and
ended with 130.2 GB. The lowest was 118.8 GB, read every 5 s; the start
less the peak of the build is 117.0 GB.

The gate of the final (RESULT 5bb48588) equals in all 64 rows the run by
hand on the signed commit in the final's mode (RESULT 4ba5fbfb). Before
the start, that commit also passed the subjects, the preflight, the
check of the approvals and the comparison of nano's pinned files.

The user's history file is unchanged by the final: SHA-256 24fab795.

### Follow-ups, unnumbered

- In a project the engine refuses more calls on adapter values than
  expected, for example `df.height()?`, `df.shape()`, `df.column("x")?`
  and `sort` with options. That is as before this record.
  `demos/candle/model.rn` does not run in a project for that reason.
- Lesson: a script that replaces an environment variable for one caller
  can remove it for another. The pool looked right in the first samples,
  because most of that build runs one or two compilers.
