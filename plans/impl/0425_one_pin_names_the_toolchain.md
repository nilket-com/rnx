# Implementation plan 0425: One pin names the toolchain

Status: Proposed

Paired ADR:
../adr/0425_one_pin_names_the_toolchain.md.

1. Install 1.100.1 with the pin's components through rustup and
   keep 1.98.1. Read every live use of the toolchain version,
   the gate's recipe checks and anchor lookup, the paired
   builder and suite-map and suite-compare before designing; the
   design is the implementer's, within the decisions. Make the
   root pin the one selector (Decisions 1, 2 and 4), refresh the
   Polars citations and regenerate the generated evidence
   (Decision 3), fix the new warnings (Decision 5), and bind
   each comparison role to its own commit's pin with the anchor
   kept (Decisions 6 and 7). Stop and report if a locked
   dependency fails on 1.100.1. Before hand-off run fmt, Clippy
   for rnx and rune, the changed library tests and the final's
   own tests, preflight on the signed plan with the candidate
   changes in the worktree, the corpus in both modes, and the
   controls of the ADR. Add no Python file to rnx. Commit the
   complete candidate unsigned, including its controls. Run both
   gate measurements of Decision 8 on the installed runner built
   from that commit, record the source commit and runner SHA-256
   with each receipt, and hand in that commit. A replacement
   unsigned candidate requires fresh gate runs.
2. Review, signing, one complete final, Results.
