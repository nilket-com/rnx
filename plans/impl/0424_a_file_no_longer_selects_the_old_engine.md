# Implementation plan 0424: A file no longer selects the old engine

Status: Proposed

Paired ADR:
../adr/0424_a_file_no_longer_selects_the_old_engine.md.

1. The census of Decisions 7 and 8 on unedited 09d6530f, frozen
   and run before any product edit; stop and report if it finds
   an unauthorized explicit-only success. Then the removal of
   Decisions 1 to 6 and the replay of Decision 8. Read the file
   option parser, the manager's run parser and launch paths, the
   launcher's route events, the runner's explicit arm and the
   private resume before designing; the design is the
   implementer's, within the decisions. Before hand-off run fmt,
   clippy for rnx and rune, the changed library tests, the
   route, installed-file, project and cross tests,
   `file-adapter-parity`, the two project scripts standalone,
   preflight on the signed plan with the candidate changes in
   the worktree, the corpus in both modes, and the source
   inventory against the base. Add no Python file to rnx. Commit
   the complete candidate unsigned, including its controls. Run
   the scored gate on the installed runner built from that
   commit, record the source commit and runner SHA-256 with the
   receipt, and hand in that commit. A replacement unsigned
   candidate requires a fresh gate.
2. Review, signing, one complete final, Results.
