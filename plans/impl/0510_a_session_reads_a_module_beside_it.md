# Implementation plan 0510: A session reads a module beside it

Plan: plans/adr/0510_a_session_reads_a_module_beside_it.md.

## Steps

1. `src/session/modules.rs`: read the module files of an input and give
   each declaration as one inline module with a map to its files.
2. Positions carry the file they are in (`src/session.rs`, the frames of
   the execution session, and `origin.file` in `src/worker.rs`).
3. The rule for types that changed, by path and source, also for the types
   of inputs that failed.
4. The type of a restored value in the receiver proof, checked at entry.
5. The tests, the pinned session table and the README files.
6. The notebooks of ADR 0509 through a Jupyter client on both engines.
