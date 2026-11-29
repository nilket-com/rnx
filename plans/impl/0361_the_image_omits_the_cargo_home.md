# Implementation plan 0361: The image omits the Cargo home

Status: Proposed

Paired ADR: ../adr/0361_the_image_omits_the_cargo_home.md.

1. The remap of Decision 1 and the controls. Run final-controls
   by its stage command, plus fmt, Clippy, preflight and the
   fixed-route gate. Commit unsigned.
2. Review, signing, one complete final, Results.

## Results

Scope: `engine/launcher/installed/build-export.sh` exports four
spellings of the Cargo home: the physical path, the logical path, the
source root joined to a relative raw spelling, and the raw spelling
verbatim, so a relative `CARGO_HOME` that contains `..` is still
matched. `engine/launcher/installed/export-rustc.sh` remaps each
spelling's `registry/src` and `git/checkouts` to
`/rnx-build/cargo/registry/src` and `/rnx-build/cargo/git/checkouts`,
placed after the source, temporary, target and nested rules so that the
Cargo-home rule wins when the home lies under one of those roots. The
rewrite covers paths rustc generates for dependency sources;
`env!("CARGO_MANIFEST_DIR")` is not rewritten, and the root `Cargo.lock`
has no Git sources. Bands, gate tools and policy are unchanged. No
protected source transition.

Review: Codex held the record twice before signing. The first hold found
that a relative `CARGO_HOME` escaped the remap and that the hardlinked
test seed shared inodes and failed across filesystems; the seed is now a
reflink-or-copy. The second found that resolving the path erased a
literal `..` and that a fixed sentinel name could overwrite a symlink
target; the verbatim spelling and a `mktemp` sentinel close both.

Controls:
- Control 1. `engine/launcher/tests/export-cargo-home-repro.sh` builds
  one revision's image with Cargo homes at paths of different lengths.
  The two engines are byte-identical, sha256
  bd77c1c5baf86ec04bef366136cfddc4d7e16f1e3dd4d3038b0bc50ce2b9463d, and
  so are the helper and CLI. No loaded segment contains either Cargo
  home; each engine holds 414 canonical registry prefixes. A
  Git-dependency `file!()` probe gives the same canonical path for
  `CARGO_HOME` reached through a symlink alias and through `../store`,
  and Codex's five probes agreed.
- Control 2. The same build with the published wrapper gives different
  engines, 52be9f74... and 60e6cd3c..., each keeping 414 home-specific
  prefixes.
- Control 3. Every per-record row passed. Execution and every native-off
  and W row are unchanged. Seven native-on T rows rose by 12
  instructions in setup at both sizes, with relocation counts unchanged;
  shared_rows did not move.
- Control 4. One complete final, below.

Final: one complete final, FINAL-v1, ran on
dc64a2b00d812a3e685d773de01e9a58686d0e5e and passed all 107 stages in
3,659.0 s. Notable stages: rune-suite took 1,960.3 s, cross 634.0 s,
fixed-route 271.7 s, root-tests 177.5 s and final-controls 114.1 s. Gate
rows passed 32 of 32 per-record and 32 of 32 cumulative on the ordinary
bands, with no layout drift claimed. fixed-route/RESULT.json sha256
3ab653a6d3bd68107213eedae0ffb5d911e018a84e74428b7c0f18fae59f30bf.
RESULT.json sha256:
4d1efc51309a28f17037af7e788c86a13153164714756c80b390e65e93128bb2
