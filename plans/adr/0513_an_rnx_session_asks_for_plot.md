# ADR 0513: An rnx session asks for plot

Status: Proposed

Base: main at a023a165 (ADR 0512).

## Problem

Whoever wants to draw has to build `adapters/plot` from a checkout and
run `rnx-plot` in the place of rnx. An installed rnx does not know the
adapter: `:dep plot` answers `unknown adapter plot`. Polars, Postgres and
Candle come by name.

Built into rnx, plotting would cost a program that does not plot 6.7%
more instructions for `42` (26.37 to 28.13 million, `rnx` against
`rnx-plot` at 55289c0e). So it comes on request.

## Decision

1. The catalog of the project tool gets a fourth entry, `plot`: package
   `rnx-plot`, builder `build`, the plain hook, and a presenter, which
   gives the label at the prompt and the picture in a notebook. `:dep
   plot`, `:depv plot` and `rnx project add plot` follow from the entry,
   and so does any mixture with the other three.
2. A Git declaration written from the entry says `shared_build = true`
   (record 0069). Nothing in the adapter reads build output later: the
   four fonts are compiled in, and neither `rnx-plot` nor its core has a
   build script. What the script of rnx writes is compiled in too, as for
   the other three adapters. Control 3 has to show it on the finished
   program.
3. The adapter holds a package of its own, `core`. It is not named in a
   manifest. Cargo's graph brings it, and with path declarations its files
   count in its own tree and in the trees around it.
4. The embedded file engine stays with the two sets it has, none and
   Candle with Polars. A project with `plot` runs its files the way
   projects with other adapters do, also one that has all three. The
   follow-up of record 0512 on refused calls, such as `df.height()?`,
   says "in a project". It is about the embedded engine, so about these
   two sets only. A project that adds `plot` leaves that engine.
5. `rnx runtime install` goes on asking for Polars and Postgres only, so a
   snapshot of an older runtime can still be installed.
6. Not in this record: the chart and page helpers without a copied file, a
   short way for scripts, a finished program to download, and anything new
   for notebooks.

## Controls

1. In a clean install, `:dep plot` at a terminal restarts the session, and
   a chart from a page written by hand is drawn there as SVG. `:dep plot
   polars` gives both modules in one session. An unknown name gets the
   list with `plot` in it. The string of `plot::svg(page)?` equals the
   one that `rnx-plot` of the same commit gives for the same input.
2. A project with `rnx project add plot` writes the same SVG and PNG
   bytes as `rnx-plot run` of the same commit with the same file.
3. With the shared build directory away, the program of Control 2 starts
   and writes the same bytes, and a trace of the run shows no attempt to
   open a file below it.
4. A package inside a nested package has the same tree as when it is read
   alone, and a change in it changes the trees around it.
5. An existing declaration is not rewritten. A project with Candle and
   Polars keeps the embedded engine. With `plot` added it runs the same
   file, one that the embedded engine accepts, with the same output. Its
   new lock records the recipe `current` with the reason `native_set`.
6. `42` in an ordinary rnx takes the same instructions as before, within
   the noise of the gate.
