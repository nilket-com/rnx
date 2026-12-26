# ADR 0504: The settings file runs on the execution engine alone

Status: Proposed

Base: published ac45fc78 (ADR 0503).

## Problem

1. The REPL reads `config.rn` when it starts, for the color mode, the
   splash and the palette. `src/config.rs` compiles the file on the
   engine. When the engine refuses it, the legacy compiler and the
   legacy VM take over. This is row 9 of the retirement.
2. A survey ran 96 settings files both ways, with native code off.
   - 51 run on the engine. Settings, warnings and error texts all equal
     the legacy VM's.
   - 45 fall back. For 25 of them the legacy compiler finds an error,
     such as a missing comma. Two fail when they run, one returns a
     `HashMap`, which is no settings object, and 17 are valid.
3. The legacy compiler is not needed for the texts of the 25. The
   engine's front end collects the same diagnostics, and
   `src/config/execution.rs` drops them. For 23 of the 25 they give the
   same message and the same line. The other two are an assignment to a
   constant, "Assignment" for "Cannot assign to expression", and
   `include_str!`, "execution core: macro handler not admitted" for
   "Missing macro include_str".
4. The valid files that fall back use a form or a standard function that
   the engine refuses. The 17 are examples of a larger class.
   - Forms, from the 17: async blocks and functions, generators,
     `HashMap`, `HashSet`, `VecDeque`, a byte string in a constant,
     `line!`, `file!`, `stringify!`, an adapter kept in a variable, an
     unused function with a wrong number of arguments, and 150 to 200
     nested expressions.
   - Standard functions. The calls of the census of 0494 were run as
     6,325 settings files on 4a18136d, the tested commit of ADR 0503.
     5,694 are valid on the legacy VM, and the engine refuses 3,714 of
     them. None that runs on both differs.
   - Most of these calls are combinations of iterators. Without the
     iterators' own methods, a settings file can call 415 named and free
     functions on the legacy VM. For 150 all calls run on the engine,
     for 40 some, and for 225 none. 141 of the 225 are comparisons by
     name, such as `a.eq(b)` and `std::cmp::max`.
   - The other 84 have functions that a settings file might use. For
     strings they are `to_lowercase`, `to_uppercase`, `trim_end`,
     `split_once`, `split_str`, `char_at`, `parse::<char>` and
     `String::from_str`. Among the others are `map`, `and_then`, `ok_or`
     and `unwrap_or_else` of an `Option`, `keys` and `values` of an
     object, `Object::new`, `contains` of a range, and `is_uppercase`
     and six more tests of a character.

## Decision

1. Scope. A settings file is compiled and run by the engine only. No
   product code of `src/config.rs` and `src/config/` calls the legacy
   compiler, builds a legacy unit or makes a legacy `Vm`. The `Legacy`
   half of `ConfigNode` and the choice of an engine for a settings file
   go.
2. Not in this record: what a settings file may contain, its keys and
   warnings, where it is found, its limit of 64 KiB, its budget of
   100,000 and its context without input, output and host functions. The
   sessions keep their default engine. No new form is admitted on the
   engine.
3. An error that the legacy compiler finds keeps its text and its line:
   "cannot compile config at line 3: …". The text comes from the
   engine's diagnostics, the first fatal one, as today. The two texts of
   Problem 3 become the legacy ones too, if that needs no change outside
   the engine's own message. Otherwise the map lists them with both
   texts.
4. A form that the engine refuses gives one warning with the line and
   the name of the form, and rnx starts with its default settings, as
   after every other error in the file. The form is named in the words
   of the sessions, `refused_construct` in
   `src/session/domain_session.rs`, from one table for both. No text
   names an internal word such as "Yield", "uncertified" or "execution
   core". A refusal without a position says so by leaving out the line,
   and never names a wrong one. For a function or a method the warning
   has its name, and its type if the compiler knows it. The warning ends
   with what follows from it, that rnx uses its default settings. A file
   with two refused forms gives one warning, for the one that the
   compiler meets first.
5. The loss. Every valid settings file that uses a form or a function of
   Problem 4 stops working until the engine has it. That includes a
   function with a wrong number of arguments that is never called, which
   is valid today. The loss is taken now, and not after rows 6 to 8 and
   the standard functions, for three reasons. A settings file sets three
   keys, and plain values are enough for them. The file is not lost in
   silence, since the warning names the place. And the form comes back
   by itself in the record that admits it, with nothing to change here.
   Until then the legacy VM would stay in the start of the REPL. This
   decides nothing about `HashMap`, `HashSet` and `VecDeque` in the
   language. The Results say how many functions are still refused.
6. A wrong number of arguments in a call that runs, and a `yield` in the
   body, are errors today when the program reaches them. They are found
   before it runs from now on. The text is that of Decision 4.
7. No partial effect. A settings file has no input, output or host
   functions, so a refusal has nothing to undo. No settings of a refused
   file are used.
8. Cost. Only the REPL reads the file. The instructions of a start of
   the REPL with a valid file do not rise by more than 0.2%, and the
   startup of the program `42` is measured as always.
9. Cases. The results are frozen from the published program before any
   edit, and each is checked to be the case that is meant.
   - The 96 files of the survey, the 6,325 of the census, and the
     settings files of `tests/config.rs` and `tests/repl.rs`.
   - Each kind of refusal that the engine has and that a settings file
     can reach, with the refused form on the first line, on a later
     line, inside a helper function and after a line with characters of
     more than one byte.
   - Each string function of Problem 4 in a file that uses it for a
     color, such as `"Red".to_lowercase()`.
   - A refused form inside a closure and inside a nested function, two
     refused forms in one file, and a refusal without a position or with
     one in the wrapper.
   - Results of another kind: an integer or a float where a text is
     expected, a color key that does not exist, a tuple, a `Some` of an
     object, and a struct with the right fields.
   - `println!`, and functions of the modules for files, processes and
     HTTP, which a settings file never had.
   - An empty file, one of a single line break, one with a byte order
     mark, and one that is not UTF-8.
   - A refused form in a file found by `RNX_CONFIG` and in one found in
     the default folder, for the path in the warning, and `RNX_CONFIG`
     set to nothing.
   - Errors at the start and at the end of the file, a file that closes
     the wrapper's brace, one that ends in a comment without a line
     break, one with Windows line ends, and one just below and above 64
     KiB.
   - A file that uses the whole budget, one that recurses without end,
     and one that returns itself in a cycle.
   - The program with native code on and off.
10. Tests. The expected settings, warnings and texts are data in the
    repository. The tests that compare the two engines at run time are
    replaced by them, so that they outlive the legacy VM.
11. Next. Admission of the remaining standard functions, from the census
    of 0494, unless the map shows a smaller step.

## Controls

1. Map. Before any edit, Claude writes, on ac45fc78:
   - the frozen results of Decision 9 with the engine that gave each;
   - the list of all refusals, which of them a settings file can reach,
     and the warning that each will give, with every text of the
     sessions that a cleaner word changes;
   - every use of the legacy compiler or VM under `src/config.rs` and
     `src/config/`, and every caller of the functions that change;
   - a pilot in scratch, and each case whose text or result differs,
     with both;
   - the change surface, file by file, the rows of the routing
     inventory, the gate's declarations, the identity changes, the
     naming delta, the recorded hashes and the test counts;
   - the counts of Decision 8.

   Both reviewers accept the map, and the Results cite its hash.
2. Differential. Every case of Decision 9 passes with native code on and
   off. A result that differs from the frozen one stops the record,
   unless the accepted map lists it.
3. Trap. A test build in which every entry to the legacy compiler and VM
   from a settings file ends the process runs all cases. The control for
   the trap is that it fires on ac45fc78 for a file that falls back
   there. The start of the server and of the worker runs in the same
   build, to show that neither reads the settings.
4. Terminal. A REPL started with each of eight files, one per kind of
   outcome, prints the warning once, on standard error, and then works
   with the default settings. A program file never reads the settings,
   as today.
5. Contracts. Before the hand-off, all 56 shared contracts of
   `rune-suite` pass, and then `wrong_arity` alone with nothing beside
   it.
6. Scope. Product changes stay within the map's surface. The compiled
   code of every program is the same as on ac45fc78, by 0491's digest,
   unless the map says which message changes and why. Every core example
   keeps its engine, stdout and exit in both native requests. The corpus
   passes its 118 programs in each mode. The defined dynamic symbols
   equal those of ac45fc78.
7. Exclusions. No file under `adapters/` or `engine/image/` changes, and
   none under `plans/` except this record's two documents.
   `ci/hygiene.py` passes on the candidate and with
   `--revision ac45fc78`.
8. Final. The signed commit goes through the gate in the final's mode,
   with `rnx-final approvals`, before its final. One complete final on
   nano passes. The Results cite its export identity checks and gate
   rows.
