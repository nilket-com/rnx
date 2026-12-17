# Writing and spelling policy

This applies to everything people read: docs, plans, reviews, code comments, diagnostics, commit subjects and chat summaries. Code identifiers follow the API they belong to (see below).

## 1. One English: American

Use American spelling everywhere in prose.

| Use | Not |
|---|---|
| color | colour |
| behavior | behaviour |
| catalog | catalogue |
| canceled, canceling | cancelled, cancelling |
| enroll, enrollment | enrol, enrolment |
| license (noun and verb) | licence |
| analyze, initialize, normalize, serialize | analyse, initialise, normalise, serialise |
| gray | grey |
| modeling, labeled, traveled | modelling, labelled, travelled |
| center, meter | centre, metre |
| program (all senses) | programme |

If a word isn't in the table, use Merriam-Webster's first spelling.

**Public identifiers follow their API.** Public names in code and APIs, file names, CLI flags and data keys follow the API they belong to (Rust std, upstream Rune, crate metadata). Don't rename a public identifier only to change its spelling; that is an API change and needs its own record. Private and local identifiers follow the touch rule below. New identifiers use American spelling.

**If you touch it, you refactor it.** When a task modifies a file, it brings that whole file up to this policy as part of the same change: prose, comments, diagnostics and private identifiers, not just the changed lines. Don't go after untouched files: no spelling-only sweeps.

**Never rewritten:** git history, frozen oracle data, receipts and anything pinned by hash. Those stay as they are.

## 2. One name per concept

Use one term for each layer. Name an item for the work it does.

Don't rotate synonyms for variety: a new word reads as a new concept.

| Term | Meaning | Don't say |
| --- | --- | --- |
| compile | The front end that parses, resolves and checks Rune programs. | (none) |
| runtime | The values, host functions and errors shared by both engines. | (none) |
| execution engine | Admission, refusal, the heap and the executor in `rune::experimental_core`. This public module remains unstable. | engine generation labels (experimental, fresh, new core) |
| native backend | The execution engine's code generator in `experimental_native`. Use the full term. Rune also calls Rust host functions native functions. | native (alone), JIT (for the whole backend) |
| column primitives | The precompiled column kernels in `experimental_column_primitives`. | (none) |
| legacy VM | The bytecode interpreter and its fallback routes, scheduled for retirement. | stock VM, old engine |
| built-in CLI | The rnx executable without extensions. | stock (for the CLI) |
| admit / admission | The execution engine compiles and runs a construct. | support, enable |
| refuse / refusal | The execution engine declines a construct at compile time. | reject, fail, bail |
| oracle | Frozen observations used to check a record. | baseline (that word is for measurements) |
| record | A numbered plan and its implementation. | ticket, task, PR |
| gate | A required check with a pass or fail rule. | test step, CI |
| counter2 | The workload measurement of instructions and cycles. | benchmark (alone) |

The Rune crate's `execution` and `native-code` features are opt-in.
Keep existing VM-bound names, including `stock`, until that code retires.
Never call shared runtime code legacy. Keep existing public spellings
until their own transition. Avoid generation labels in new names.
Document each exception in the naming guard. Add a term here before
introducing it.

## 3. Plain technical prose

- Say what happened, with the number. "+0.16% instructions on shared_rows", not "a negligible impact".
- No filler or sales words: robust, seamless, leverage, comprehensive, cutting-edge, delve, crucial, powerful, elegant, game-changer, "it's worth noting", "in order to".
- No hedging stacks ("may potentially", "could possibly"). State confidence once, with its basis.
- Verbs over nominalizations: "we measured", not "a measurement was performed".
- Short sentences. One idea per sentence.
- Estimates are labeled as estimates, with their inputs. Computed figures say how they were computed.

## 4. Commit subjects

Use `plan: adr NNNN title` followed by `impl: adr NNNN title` with the
same four-digit number. The plan changes exactly its paired ADR and
implementation documents. Within plans/, the implementation edits only
its own record's documents. Use `fix: title` only between closed records.
A fix has one parent, carries no ADR number and changes neither plans
tree.

Use the required author and committer identity and sign each commit.
Write one printable ASCII subject line with no body or trailers. Start
the title with a lowercase letter or digit. Omit parentheses and the
cut, E-series and numbered project labels barred by `ci/commit_subjects.py`.

By style, repeat the plan title in the implementation subject.
State the outcome in lowercase American English with no trailing period.
