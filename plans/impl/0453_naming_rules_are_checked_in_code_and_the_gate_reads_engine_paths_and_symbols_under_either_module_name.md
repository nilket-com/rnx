# Implementation plan 0453: Naming rules are checked in code, and the gate reads engine paths and symbols under either module name

Plan:
plans/adr/0453_naming_rules_are_checked_in_code_and_the_gate_reads_engine_paths_and_symbols_under_either_module_name.md.

## Steps

1. Inventory on the published base 4971151f, read-only, handed
   over for review before any edit:
   - Problem 5's 63 code readers, each with file, line, what it
     matches (symbol, source path, panic location or selector)
     and its class under Decisions 4 and 5;
   - Problem 4's path-keyed data files, each classified live or
     frozen, with its hash;
   - the current naming debt, under Decision 3's keys.
2. Design note before any product edit, for review. It covers:
   - the naming check: its extraction for each language, its
     components, owners and kinds, the move rule with its pinned
     rename-detection settings, the exception format and the list
     of VM-bound owners;
   - the directory map: its format and where each reader loads
     it;
   - per-revision root resolution and its errors;
   - the role resolver and the multiplicity rule of each symbol
     reader;
   - the matrix of readers against artifacts and roles, each
     cell required or not applicable with a reason;
   - the pair harness: its pairs, builds and retained evidence,
     kept off tmpfs, and the committed procedure that produces
     the rehearsal commit, which the move record reuses;
   - the tool-recipe slot: its key, the approval's fields, and
     how the anchor check accepts the approval and refuses a
     stale one;
   - the text of section 2 and section 4 for both STYLE files;
   - the tests of the Controls, with their files.
3. Controls frozen before the change, in a test-only commit on
   4971151f. These are the planted names of Controls 1 to 3, and
   the path and symbol faults of Controls 5 and 6, with their
   expected outcomes as the accepted design note states them.
4. The change. It covers:
   - both STYLE files;
   - the check in `ci/execute_guard`, wired into the preflight
     with its committed baseline and exceptions;
   - the map;
   - each reader taught both roots, with Python edited in place.

   Formatting, Clippy, the guard's and the tools' tests and the
   preflight pass on nano.
5. Rehearsal on nano. The committed procedure makes the scratch
   move commit. The harness builds its artifacts, including the
   test binaries, and runs the matrix:
   - the full applicable reader suite on published/candidate,
     candidate/rehearsal and rehearsal/rehearsal;
   - the anchor against the rehearsal for the fixed-route
     contract only.

   Commands and output hashes are kept for the Results. The
   rehearsal commit is never published.
6. Anchor recapture on nano. It makes the new tool-recipe slot
   on the approved anchor bytes and launch, compares old and new
   tools on all 32 cases, and commits the approval. Then the
   fixed-route gate and the corpus run in both modes on the
   candidate.
7. Hand-off: the complete unsigned candidate commit with the
   command and result of every check.
8. Review, signing, one complete final on nano, Results.
