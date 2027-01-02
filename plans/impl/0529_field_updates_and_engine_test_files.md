# Implementation plan 0529 — Field updates beside a native operator, and the test files of the engine

1. Show the fault on the base: an object and a tuple with `-=`, `&=`,
   `|=` and `^=`, in a file that can use Polars. Keep the output and the
   exit status of each.
2. Record the numbers of the assignment functions in `Builder` when
   `file_operators::install` makes them. Accept a call to one of them in
   both forms of a field update. Test that these are still errors: a
   call to a function that is not in the list, a wrong slot, a wrong
   number of arguments, and a jump, a branch or an iterator step into
   the group.
3. Compare the engine with the old VM, native code off and on: numbers
   and a native value in a field and in a tuple, an operand of the wrong
   type, overflow, a container that is being read, a value taken from
   itself, a loop, a generator, and a file with a native subtraction, a
   native `-=` and a native index at once. Do the same for each of the
   ten operators and its assignment.
4. Test that a file with `-x`, `!x` or `v[i] = x` is refused before it
   starts if a type in reach brings the operator, and not otherwise.
   Run the programs of step 1 again. Run the Polars guide on the base
   and on the candidate. No program may change except those that the
   fault stopped.
5. Repair the two tests, and run each file in `tests/` of `rune` and
   `rune-macros`.
   Add a test of the product that gives each script in `tests/` of `rune`
   a `main` which calls its tests, runs it as a file, and reads the
   route. Count the files and the tests, so that a lost one is seen.
6. Add the stage `rune-integration` to the catalogue, to the order of
   admission and to the selection by path. Write the expectations of the
   tests of the final by hand. Test that no package of the engine with
   files in `tests/` is missing.
7. Run the unit suite of the engine, the contracts, Clippy, the controls
   of the final and the fixed route. The instructions of the programs of
   the fixed route must not change, except those of loading a program.
