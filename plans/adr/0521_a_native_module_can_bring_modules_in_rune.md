# ADR 0521: A native module can bring modules in Rune

Status: Proposed

Base: ADR 0520 at 99cbb71b.

## Problem

`:dep plot` gives a script `plot::svg` and `plot::png`, but not the words
that make a chart. These are two files in Rune, `chart.rn` and `page.rn`.
A user has to find them in the repository, copy them beside each script,
and copy them again after an update. The user wants plotting to come with
`:dep plot` alone, and programs that do not plot to be unaffected.

Text put before a script, `mod plot { pub mod chart { .. } }`, was tried.
It hides the native crate `plot` in the root file, and a file beside the
script does not find `plot::chart`.

## Decision

1. `Module::script(name, source)` in the Rune fork adds a module in Rune to
   the crate of a native module. The adapter brings `plot::chart` and
   `plot::page` this way, from the same two files.
2. The compiler loads such a module as a source of the program when a
   source names it: by its path, in an import, in a group, by `*`, or by an
   import of the crate itself, which loads all of the crate. It looks at
   the tokens of each source that it has parsed. A name in a comment or in
   a string that is no template is none. A module can name others.
3. A program that names none compiles nothing more. A context without such
   modules, which is that of the plain rnx, does not look at the tokens.
4. The path is an ordinary one in the crate. So every file of a program can
   use it, and a local `mod chart;` is a different module, as before.
5. Installing is refused if the crate has another item of that name, native
   or in Rune, in either order of the installation, and if the native
   module is not the root of a crate.
6. A loaded module counts as a source for the limits of the execution
   engine, 256 sources and 16 MiB. It is counted after the compilation and
   before the program is accepted.
7. A session keeps the names of the modules that a compiled input loaded,
   on both engines, and loads them with each later input until `:reset`. A
   kept value can have a type of such a module, and its methods are found
   only if the unit has them. An input that does not compile adds none.
8. An error inside of such a module names the module and the line in it in
   a file run. In a session and in `rnx eval`, whose user did not write
   the module, it is placed at the innermost call in an input. A module
   that does not compile gives no place in the input.
9. The help of the adapter has each public function of the two files, read
   from their text.
10. The stock compiler calls a function that is compiled already by its
    offset, without a check of the number of arguments. With a module that
    is loaded first, `plot::chart::line(1)` in a later input would give a
    line without `y`. Before this record a function that calls itself could
    show it. Such a call keeps its hash if the number is wrong, and is
    refused as any other.
11. The revision in the install command of `README.md` becomes 7f347871,
    which has the fast later `:dep` of ADR 0519.

## Why not

- Native functions in place of the Rune files: the parts of a chart are
  Rune values with methods, which both engines run as they are.
- Compiling the modules once and linking them: a unit is compiled as a
  whole today. The cost here is that of a copied file.
- Loading them always: a script without charts would take 7 ms longer.

## Limits

- A native macro whose expansion is the first to name a module does not
  load it. A template string and the arguments of a macro do.
- `use plot::{chart::{self, line}}` is refused, as for every module.
- A session that has named `plot::chart` compiles it with each input. The
  implementation plan has the time.
- A session prints a kept part as `Part {<names unknown> {..}}`, since it
  reads the names of fields from the declarations of the inputs.
- `:help plot::chart` finds nothing. `:help plot::chart::line` does.
- A part of a copied `chart.rn` is not one of `plot::chart`.
- On the legacy engine an error has no place if a later input calls a
  function of a module through a value that an earlier input kept.
- An error in a file run does not name the line of the script that called.
  With a copied file it does not either.

## Controls

1. Each fixture of the adapter gives the same bytes of SVG and PNG with the
   modules of the adapter as with the copied files, on both engines.
2. Each way to name a module loads it, and only it where Decision 2 says so.
   Programs that do not name one have one source.
3. The refusals of Decision 5 and the limit of Decision 6.
4. Sessions on both engines: a kept part has its methods, also in a vector,
   in an object and after an input that failed; `:reset` forgets; errors
   have the place of Decision 8; `mod` of a file goes on as before.
5. The time of a script without charts is that of before.
6. A call with a wrong number of arguments is refused: of a function that
   calls itself, of two that call each other, and of a module that an
   earlier input loaded.
