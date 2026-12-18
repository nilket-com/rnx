# Implementation plan 0467: HTTP route preparation checks its handlers without a VM

Plan: plans/adr/0467_http_route_preparation_checks_its_handlers_without_a_vm.md.

## Steps

1. Map on the published base ee932846, read-only, handed over for
   review before any edit. It lists everything Control 1 asks for:
   - the change surface, file by file, with the lines each change
     may touch;
   - the case matrix with each case's base result and text;
   - which guard or the lookup decides each case, and whether
     compiled source can reach the lookup's failure;
   - the debug and unit argument counts of every HTTP-addressable
     entry that passes the guards;
   - each route preparation path with its startup error, location
     and log events;
   - the inventory before and after, the predicted identity changes,
     the naming delta and the test count changes.

   The reviewed map and its hash stay in scratch.
2. The change, one unsigned commit on the plan: the map applied. On
   nano, these pass:
   - formatting, Clippy, the guard's tests, the preflight and
     `ci/commit_subjects.py --development`;
   - the root suites in every configuration the final runs, the
     HTTP server's tests, the final's controls, `cross` and the
     measurement cases.

   A compile-only sweep of every configuration the final builds for
   a touched package, with dependency info, covers every touched
   Rust file.
3. On the exact unsigned candidate: Controls 1 to 5 on nano, then
   the identities, the gate and the corpus. Commands and output
   hashes are kept for the Results.
4. Hand-off: the complete unsigned candidate with the command and
   result of every check and the attribution of each per-record gate
   difference.
5. Review and signing. The signed commit is checked to have the
   reviewed tree and parent.
6. One complete final on nano, then Results.
