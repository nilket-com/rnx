# Implementation plan 0460: Code and paths spell catalog and the missing-method wording check drops its record code

Plan: plans/adr/0460_code_and_paths_spell_catalog_and_the_missing_method_wording_check_drops_its_record_code.md.

## Steps

1. Map on the published base 5626ae96, read-only, handed over for
   review before any edit. It lists:
   - every "catalogue" outside `plans/`, by file and line, with
     its kind and its verdict, rename or stay with the reason;
   - every reader of each moved path, and whether it resolves the
     path in another revision;
   - the missing-method sites: the declaration, the re-export, the
     `#[path]` include, both callers and the test;
   - the changed RE and R files and the predicted `inputs.tsv`
     diff;
   - the Miri pins that change, and the naming baseline delta;
   - the design of the compatibility rule, with its negative
     controls.
   The reviewed map and its hash stay in scratch.
2. The change, one unsigned commit on the plan: the map applied,
   the generated module regenerated, and the compatibility rule,
   proven inside the existing test
   `export::tests::manifest_approval_follows_export_layout`. On
   nano: formatting, Clippy, the guard's and the tools' tests, the
   preflight, `ci/commit_subjects.py --development`, the final's
   controls and `python-list`, the affected library tests and the
   measurement cases pass. A compile-only sweep of every
   configuration the final builds for a touched package, with
   dependency info, covers every touched Rust file.
3. Controls 1 to 5 on the exact unsigned candidate, then the
   identities, the gate and the corpus on nano, with commands and
   output hashes kept for the Results.
4. Hand-off: the complete unsigned candidate with the command and
   result of every check and the attribution of any per-record gate
   difference.
5. Review and signing. The signed commit is checked to have the
   reviewed tree and parent.
6. One complete final on nano, then Results.
