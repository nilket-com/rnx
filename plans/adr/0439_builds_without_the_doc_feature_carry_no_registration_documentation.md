# ADR 0439: Builds without the doc feature carry no registration documentation

Status: Proposed

Base: published 8c6c2eac (ADR 0438).

## Problem

1. Rune's registration macros copy every documentation line of a
   registered function, macro, module or type into the binary as
   a static slice of string slices, one pointer per line.
   Functions reach `Module::function_meta`, macros
   `Module::macro_meta`, modules `Module::from_meta` and types
   their `static_docs`. Without the `doc` feature, which the rnx
   build does not enable, `Docs::set_docs` and
   `Docs::set_arguments` discard what they are given. No code in
   the tree reads those slices in a build without the feature.
2. Each surviving nonempty line is an address in `.data.rel.ro`
   that the dynamic loader must relocate at every start; blank
   lines carry no relocation, and identical arrays can share
   storage. The installed rnx ELF of 8c6c2eac carries 32,072
   relative relocations, of which 4,855 point at nonempty
   documentation lines: 4,786 from `#[rune::function]`
   registrations, including 511 from macro-generated numeric
   methods, and 69 from `#[rune::macro_]` registrations. At
   about 12 loader instructions each, that is roughly 58,000
   instructions of startup work in every process, for data that
   is thrown away.
3. The cost grows with every documented library function. The
   Array `sum` and `dot` candidate stopped on it: 29 of its 49
   added relocations were its own documentation lines, and the
   fixed-route gate's cumulative setup limit failed by 483
   instructions. On 2026-11-19 the user ruled that an attributed
   gate failure is fixed at its source before the original
   design proceeds. That candidate is kept unchanged and returns
   as its own record on the base this record publishes.

## Decision

1. Goal: a build of rnx, or of any crate using Rune's
   registration macros, without Rune's `doc` feature carries no
   documentation line and no argument-name list from those
   macros. A build with the feature carries exactly what it
   carries today. Nothing else about registration changes:
   names, hashes, signatures, deprecations, fields, types,
   handlers and the order of installation stay as they are.
2. The switch follows Rune's own `doc` feature, not the feature
   set of the crate that invokes the macro or of the procedural
   macro crate, so an external crate gets the same result as
   Rune's own modules. The implementer chooses the mechanism
   after reading the macros; for example, a hidden helper
   exported by Rune that expands to the original slice with the
   feature and to an empty slice without it.
3. Scope: the documentation and argument-name slices of
   `#[rune::function]`, including the macro-generated numeric
   methods that expand through it; the documentation of
   `#[rune::macro_]` and `#[rune::attribute_macro]`; module
   documentation in `ModuleMetaData`; and the struct, variant
   and enum `static_docs` of the `Any` derive. Module and `Any`
   documentation contributed no surviving rows to the 8c6c2eac
   ELF but take the same path. Any further emitter the
   implementer finds is covered too and named in the Results.
   The Rust documentation attributes on the functions
   themselves, doctests, the standalone `docstring!` behavior
   and any documentation a user supplies at run time through
   `.docs(...)` do not change.
4. The observable change is deliberate and stated in the code:
   without the `doc` feature, the documentation and
   argument-name fields of the hidden public registration
   metadata are empty. Code that reads them without the feature
   sees empty lists.
5. Feasibility comes first, each a stop if it fails. First, an
   unscored census of the installed ELF built from the candidate
   shows the documentation-line relocations of Problem 2 gone,
   with the remaining relocation count, the `.rodata` and
   `.data.rel.ro` sizes and the per-emitter counts against
   8c6c2eac. Second, before the gate, the implementer confirms
   from the gate's code that every fixed-route band scores a
   decrease in setup or total instructions as a pass; if any
   band would reject the decrease, the record stops for a
   ruling, because bands are not widened.
6. No change to the gate's limits or anchors. The candidate is
   scored by the existing fixed-route gate, which is expected to
   see lower setup work; the Results report every row's setup
   and execution change, without assuming in advance that every
   row improves.
7. No new engine value, payload variant, storage layout, ISA
   flag or dependency, and no change to any pinned function. One
   candidate, one scored gate.

## Controls

1. Feasibility per Decision 5, in the Results, with the
   relocation census reproducible from the repository's tools or
   from a script in the evidence that reads the two installed
   ELFs and the pinned source, or a reproducible attribution
   manifest derived from that source, since the ELF gives slot
   addresses and bytes but not emitter labels. Slots are
   compared by content, not address, and the inputs' hashes are
   kept.
2. Doc-enabled builds: for every registration in Rune's own
   modules, and for each path of Decision 3, the documentation
   lines and argument names that reach `Docs` with the feature
   are identical to those of 8c6c2eac, including blank lines,
   lines built with `concat!` and lines of macro-generated
   methods. The Rune documentation output for those modules is
   byte for byte the same.
3. Non-doc builds: unique sentinel documentation lines and
   argument names in test registrations of each path of Decision
   3, including a module and an `Any` struct, variant and enum,
   do not appear in the non-doc binary or in its registration
   metadata, and appear in the doc-enabled one. Shared text is
   not used as evidence, since other code can hold the same
   bytes.
4. An external test crate that invokes the macros follows Rune's
   `doc` feature, not its own, in both crossed cases: the
   crate's feature off with Rune's on, and the crate's feature
   on with Rune's off.
5. The fixed-route gate, the corpus in both modes, and the
   existing registration, documentation and language-server
   tests pass.
6. One complete final on strix.
