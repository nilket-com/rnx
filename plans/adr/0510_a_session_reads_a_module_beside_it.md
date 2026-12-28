# ADR 0510: A session reads a module beside it

Status: Proposed

Base: the closing commit of ADR 0509.

## Problem

1. A script says `mod chart;` and has the words of `chart.rn`. A REPL
   input or a notebook cell that says the same is refused, as every
   module, import and `impl` block is in a session (record 0050 kept it
   so). A notebook can show a plot since ADR 0509, but has to write the
   page as plain objects.
2. The execution engine finds a script method before the program runs. If
   its name is also a method of a built-in type, such as `get`, `set` or
   `next`, the engine has to prove the type of the receiver. A value of
   an earlier input has no proof, so `kept.get("x")` would be refused
   there, though it works in the input that made the value.

## Decision

1. An input may declare `mod name;` and `mod name { ... }`, on both
   engines, in the REPL, in a notebook and in `rnx eval`. `use`, a macro
   declaration and an `impl` block at the top of an input stay refused.
   They work inside of a module.
2. The file is found by the rule of `rnx run`, with the current directory
   in the place of the script's: `name/mod.rn`, then `name.rn`, and
   `name/other.rn` for a module in a module. A notebook's directory is
   that of its kernel, which Jupyter sets to the notebook's.
3. The file is read once, when the declaration is entered. Its text is
   kept as an inline module with the other declarations of the session,
   and later inputs compile that text. An edited file changes nothing
   until `mod name;` is entered again. A file that cannot be read or
   compiled leaves the session as it was.
4. Entering a module again may change its functions and methods and may
   add types. A struct or enum that changed or is gone is refused with
   the message of record 0006's rule, since values of it can be alive.
   Declarations are compared token by token. Spaces, comments and a comma
   before a closing delimiter do not count, since a formatter moves them; a
   doc comment counts.
   `struct A;`, `struct A {}` and `struct A();` are three shapes. A type in
   the body of a function has a path that counts the blocks around it, such
   as `f::$0::A`, so a function, a constant or the `impl` blocks of a type
   with a type in a body stay as they were, as a whole. This holds for a
   function of the session itself too, where the hole was older.
   The path of a type in a method starts with that of the receiver, and an
   import, in this file or another, can give the receiver's name to another
   type. Such a block is accepted only beside the struct or enum it names,
   which no import can replace, and is refused elsewhere when it is entered.
   The body of every input has one path, so a struct or enum inside of a
   statement is refused too, in `rnx eval` as well: it has to be a
   declaration of its own.
   An input that started and failed before its bindings were published
   declares nothing, but it can have put a value into a vector or an object
   of an earlier input. So its new types are remembered until `:reset`:
   they stay undeclared, and none of their paths can go to another type.
   This hole was older than modules and is closed for a plain struct or
   enum too. An input that is refused or does not compile before it starts
   made no value and is not remembered.
5. The files of one input hold at most 256 KiB together, and modules nest
   at most 16 deep. The bound is far below the 8 MiB of a program, since
   every later input compiles the text again.
6. An error in a module file is placed in that file: `at chart.rn, line
   12, column 2`. The worker's `origin` keeps the epoch and the number of
   the input that read the file, and gains `file`; the line, the column
   and the excerpt are then those of the file.
7. A session gives the compiler the struct or enum of each value that an
   input restores, beside the native type it already gives (ADR 0267).
   The receiver proof takes it as a fact about the restored variable. The
   entry checks the type again before it runs and refuses any other
   value, as it does for a native one. Only the value's own type is known.
   What its fields hold is not. The second phase of the proof
   (`receiver_proofs/fields.rs`) joins the stores of one program, and in a
   session those are not all: an earlier input filled the value, and a kept
   closure or generator stores into values of a later input, or reads a
   field after a later input has changed it. So that phase is off in every
   input of a session, and stays as it is in a file.
   This changes the Rune fork:
   `domain.rs`, `heap/host_value.rs`, `frontend.rs`, `frontend/opaque.rs`
   and `frontend/receiver_proofs.rs`.

8. Not in this record:
   - What the fields of a kept value hold, or a kept list, object or
     generator, is not proven. `kept.v.next()`, or `kept.next()` on a
     generator, is refused on the execution engine if a script method in
     the session has that name, and works on the other. A method with a
     name that no built-in has is still found there while the input
     runs.
   - The same holds for the fields of a value that the input itself makes,
     and for `and_then` on any field. A function that calls such a method
     is refused on the execution engine when it is declared.
   - `use` in an input.
   - A module that ships inside of an adapter. The file still has to be
     beside the notebook, as it has to be beside a script.

## Controls

1. `mod name;` and `mod name { ... }` work in the REPL, in a worker and in
   `rnx eval` on each engine that runs there. The settings file still
   loads nothing.
2. An edited file changes nothing until it is entered again. A missing
   file, one that does not compile and one over a limit leave the session
   as it was.
3. A type that changed, or is gone, is refused by its path, for every form
   of Decision 4: in a module, in a function, in a method, behind an
   import, in a statement and after a failed input. The kept values stay
   readable.
4. No program that calls a method on a kept value gives another answer than
   the legacy engine. It may be refused.
5. An error in a file names the file, the line and the column on both
   engines.
6. The pinned session table changes only in the rows that this record names.
7. A Jupyter client runs a notebook with `mod chart;` on both engines.
8. Reported without a limit: the cost of a later input beside kept modules.
