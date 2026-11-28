# Implementation plan 0358: The replay fetches checker crates

Status: Proposed

Paired ADR: ../adr/0358_the_replay_fetches_checker_crates.md.

1. The fetch of Decisions 1 and 2 and the controls. Run
   final-controls by its stage command, plus fmt, Clippy and
   preflight, and Control 3. Commit unsigned.
2. Review, signing, one complete final, Results.

## Results

Scope: three paths under `tools/final`. `build_guard_from_revision` in
`src/fixed_route_drift.rs` runs `cargo fetch --locked` on the checker
manifest it extracted from the receipt-bound candidate tree, then builds
that checker `--locked --offline` as before. A failed fetch removes the
extraction and refuses with "failed to fetch ci/execute_guard crates
from bound candidate tree". `final.sh` reader mode no longer replaces
HOME; it keeps a fresh Cargo home, cache and temporary directory. That
second change was in scope: replacing HOME hid the caller's git
configuration, so signature verification could not honor the caller's
allowed signers, revocation file or `~/` paths, and the public path of
Controls 1 and 3 failed on it. `tests/dormant_drift.rs` adds the
controls and gives each fixture its own signing key, which ends the
leaked temporary keys.

Review: Codex held the first two versions. The first set the global git
configuration and its Control 2b passed without the working checkout's
checker differing; its fixture also wrote to the shared Cargo git cache.
The second copied signer settings key by key, which dropped the
revocation file and resolved repo-local `~/` paths under the reader's
home. Codex accepted the third, unsigned 82b66ef3, signed as 1d98f651
with the same tree.

Controls:
- Control 1. The test `control6_public_final_sh_revalidate_*` in
  `tests/dormant_drift.rs` runs the public `final.sh --revalidate` from
  an empty Cargo home on a drift receipt whose checker has a git
  dependency it must fetch, and passes with signers configured outside
  the repository and with repo-local `~/allowed_signers`. A revoked
  signer refuses with "failed signature verification".
- Control 2. The same test removes the candidate's dependency and gets
  the fetch refusal. With the working checkout's checker manifest,
  lockfile and source broken or unfetchable, the replay still builds the
  candidate's checker and passes.
- Control 3. Before signing, the public command passed on ADR 0357's
  FINAL-v1 for Gemini, and independently for Codex.
- Control 4. One complete final, below. The test passed in its
  final-controls stage.

Final: one complete final, FINAL-v1, ran on
1d98f651f82d89299b3c842d3970584aa343cd1e and passed all 107 stages in
3,833.1 s. Notable stages: rune-suite took 2,065.2 s, cross 659.2 s,
fixed-route 271.8 s, root-tests 186.6 s and final-controls 115.7 s. Gate
rows passed 32 of 32 per-record and 32 of 32 cumulative, with no layout
drift claimed. fixed-route/RESULT.json sha256
41689a968af5328b4abcb19f3b5f4f3f5703fe547c6df147c031ef5da7302ee0.
RESULT.json sha256:
5e4f1caea933290c2d548af08a460d68b9cf98691e73de3f6a26432e80c54cff
