# Implementation plan 0461: Built-in CLI paths, code and commands say builtin

Plan: plans/adr/0461_built_in_cli_paths_code_and_commands_say_builtin.md.

## Steps

1. Map on the published base f933fd75, read-only, handed over for
   review before any edit. It lists:
   - every tracked file outside `plans/` that contains "stock",
     with its whole-file reason or, for every other file, every
     occurrence by line with its kind and its verdict;
   - every historical literal the candidate adds or moves, with its
     path, location, reason and consumer;
   - every reader of each moved path, and whether it resolves the
     path in another revision;
   - the feature's sites and configurations, the commands, the
     public functions and their callers;
   - the ABI sites with the exported symbol sets, and the persisted
     values;
   - the changed identity inputs and the predicted `inputs.tsv`
     diff, the pin proof, the Miri pins, the naming baseline delta
     and the test-name changes;
   - the design of the layout steps, with their negative controls.
   The reviewed map and its hash stay in scratch.
2. The change, one unsigned commit on the plan: the map applied and
   the layout steps, proven inside the existing test
   `export::tests::manifest_approval_follows_export_layout`. On
   nano, these pass:
   - formatting, Clippy, the guard's and the tools' tests, the
     preflight and `ci/commit_subjects.py --development`;
   - the final's controls and `python-list`, the engine image's
     controls, the affected library tests, the feature
     configurations and commands of Control 6, `cross`, and the
     measurement cases.

   A compile-only sweep of every configuration the final builds for
   a touched package, with dependency info, covers every touched
   Rust file.
3. On the exact unsigned candidate, on nano: Controls 1 to 7,
   including the three historical exports; then the identities,
   the gate and the corpus. Commands and output hashes are kept for
   the Results.
4. Hand-off: the complete unsigned candidate with the command and
   result of every check and the attribution of any per-record gate
   difference.
5. Review and signing. The signed commit is checked to have the
   reviewed tree and parent.
6. One complete final on nano, then Results.
