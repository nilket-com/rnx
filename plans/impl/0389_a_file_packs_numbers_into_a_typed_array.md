# Implementation plan 0389: A file packs numbers into a typed array

Status: Proposed

Paired ADR:
../adr/0389_a_file_packs_numbers_into_a_typed_array.md.

1. Baseline. Extend the existing comparison in
   probes/packed-array (tree 7c08942a at 54dfb34c) to the three
   element types of Decision 9, fix its vector and C sources and
   its method by hash before any other edit, measure the vector
   sums on the published base in both native modes, recording
   the runner's hash, the matching source and the host, and send
   the figures. A measurement on 54dfb34c's runner serves as the
   base if the published 0388 changes no engine or build input.
2. The packed array of Decisions 1 to 8, the controls, and the
   rest of the comparison. Before hand-off run fmt, rune-clippy,
   the library tests of the code changed, preflight, the
   comparison's parity and the fixed-route gate. The broad
   suites, rune-suite, project-suite, root-tests and cross, run
   once, in the final. Commit unsigned.
3. Review, signing, one complete final, Results.
