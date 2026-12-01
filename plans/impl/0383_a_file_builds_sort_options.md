# Implementation plan 0383: A file builds sort options

Status: Proposed

Paired ADR: ../adr/0383_a_file_builds_sort_options.md.

1. The two options calls of Decisions 1 to 6, and the controls.
   Run rune-suite, rune-clippy, project-suite, root-tests, cross
   and file-adapter-parity by their stage commands, the adapter
   and image stages the change touches, plus fmt, Clippy and
   preflight, and the fixed-route gate. Commit unsigned.
2. Review, signing, one complete final, Results.

## Results

Scope: in a checked synchronous file main,
`polars::SortMultipleOptions::new()` and `with_order_descending(flag)`
on a proven options value run on the new engine. The flag must be proven
a boolean at compile time: a literal, a comparison, or a local that is
initialized from one and never assigned. The builder borrows its
receiver and returns a new owned value. The registrations are two
attributes on the stock functions, `file_value_factory` for a function
that takes nothing and returns the type, and `file_bool_builder` for a
method that borrows the type, takes a boolean and returns the type. Both
are generic in the type they name. In the linked image the two calls are
shapes 19 and 20, and the options value is native kind 6. No opcode,
engine value or payload variant, driver or protected source changed, and
no per-operation generic descriptor was added to the stock runner. The
stock constructor's registration builds a type descriptor of the
existing opaque kind for the options type and its charge, and the
builder shares the registered type.

Decision 2, the charge: on the stock runner each options value is
charged for its owned wrapper allocation plus the capacities of its two
boolean vectors. The linked provider reports the two capacities plus the
sizes of its value, its token and its box, and the image adds its
proxy's allocation. Each value has one charge, and releasing the value
releases it. The charge counts those allocations and is not a bound on
what the process retains.

Controls:
- Control 1. A test in the Polars adapter builds, through the checked
  file handlers, the default, descending true, descending false from the
  default, and false set after true, and reads the receivers again
  afterwards. A test in the file provider builds the same four through
  the declared operations with separate tokens. Each value equals the
  one stock's functions build, compared as whole values with every
  field.
- Control 2. `engine/image/tests/sort-options.sh`, called from
  `file-adapters.sh` in the parity stage, runs a file that prints,
  builds options into a local, builds a second from it with a flag
  computed from an argument, chains two builders on that as a discarded
  temporary, discards a builder's result and a new value, and prints
  again. The stock runner forced onto the old engine, the stock runner
  in both native modes, where it must report the new engine, and the
  linked launcher in both native modes agree on exit status, output and
  diagnostics.
- Control 3. An engine test with a counted options type compiles a file
  that makes a value and builds a second from it, then releases the two
  in each order, reading the survivor before its release, and covers an
  early return, `?`, a later panic, a fuel halt, cancellation and a
  value over the cap after it was made. A further run chains two
  builders and makes a new value as discarded temporaries, on the normal
  exit only. After each run the store holds no entries and no bytes, and
  every value made was dropped once. The image contract test runs a file
  with a local, a second value, a discarded builder result and a
  discarded new value against a counting provider. It ends with four
  tokens made, four released and none live, and with the second value
  credited over the cap it fails with two made, two released and none
  live.
- Control 4. The parity script runs another options method, a flag that
  is not proven a boolean, a receiver that is not an options value, a
  builder with no argument and a constructor with an argument, each
  after a line of output. In both native modes each falls back, prints
  the line once and gives stock's exit status, output and diagnostics.
  The engine test refuses at compile time a constructor with an
  argument, a builder with no argument and with two, a receiver or a
  flag that is not proven, and a flag held in a local that is later
  assigned. Outside the committed tests, Codex's probes of a flag that a
  closure captures and assigns, and of a flag assigned an integer
  directly, were refused before any effect as OpaqueArgument, and the
  fallback gave stock's output and diagnostics with the earlier line
  printed once. A session forced onto the new engine refuses the line
  without printing the output before it, and runs the next line. The
  image contract test shows that a provider declaring the builder with
  the wrong result type is refused at open, and that with the
  constructor declared and the builder absent the provider opens and the
  file is refused before any provider call. All 118 public file entries
  keep their routes, outputs and exits in both native modes: Codex's
  pre-sign run compared 236 launches with the published 0382 runner,
  exact in route, status, output and diagnostics. Cross passed.
- Control 5. Neither call is on a scored program. In the final, 24 of
  the 32 per-record rows have the base's counts. On the eight native-on
  T rows, setup rose by 128 instructions at both sizes on seven kinds
  and by 132 on shared_rows. The installed runner gained 11 relative
  relocations, which by the rule of ADR 0346 accounts for 132 loader
  instructions, leaving a residual of -4 on the seven and 0 on
  shared_rows. The rise of 132 on shared_rows exceeds its ordinary setup
  allowance of 11 and passes by that rule alone. Execution and growth
  are unchanged on every row. Counted from the binaries the finals of
  0382 and 0383 kept, the installed runner went from 31,640 relative
  relocations to 31,651 and the engine image from 29,799 to 29,811.
- Control 6. One complete final. The parity stage passed with 146 cases
  in its receipt, 15 more than in ADR 0382: `options-file`,
  `options-script-method`, `options-other`, `options-flag`,
  `options-receiver`, `options-arity` and `options-factory-arity`, each
  ending `-off` and `-on`, and `options-session-refusal`. The stage ran
  878.6 s by the controller's clock, 877.5 s in its own receipt, against
  960.3 s, and its largest descendant reached 7,471,841,280 B.

Decision 6: with file fallback disabled, `demos/candle/model.rn` still
first refuses on line 11 as OpaqueReceiver, at bytes 672 to 759, the
whole `scored.sort(...)?` expression. The kind and the span are those of
ADR 0382, because the refusal was already reported on the sort call and
not on its options argument. The parity stage's `model-refusal` case
still requires that span. The sort itself is not enrolled. Adapter
enrollment pauses with this record; the records that follow take the
final's running time and float arithmetic in the core.

An earlier unsigned candidate, 17348169, was withdrawn by Codex before
hand-off. A checked file that read a CSV and called a script-defined
method named `with_order_descending` on a value of the script's own type
printed stock's output but fell back to the old engine, where on ADR
0382 it ran on the new engine. The signed candidate declines to prove
that name absent only when the receiver's type is unknown and some
provider type registers it as a builder. A script's own method of that
name runs on the new engine, and an options call on an unproven receiver
is still refused before any effect; the parity cases
`options-script-method` cover the first. During development, a gate run
on the unsigned revision 99cfaa00 stopped before scoring because its
directory held gate inputs from a superseded run, and a second run on
that revision passed. After a change of one brace's placement by
rustfmt, the gate passed on 4b2b0165, and the complete final's gate
passed on the signed candidate.

Codex's pre-sign evidence covered 26 stage commands on 4b2b0165, whose
tree is the signed candidate's, the parity stage with 146 cases, and the
fixed-route gate with 32 of 32 per-record and 32 of 32 cumulative rows.

Final: one complete final, FINAL-v1, ran on
c974a559fed318da1ebcdfca963a27473ae08f8e and passed all 108 stages in
3,902.9 s, 6.9 s less than ADR 0382's and 1,197.1 s under the limit.
Notable stages: rune-suite took 1,783.6 s, file-adapter-parity 878.6 s,
cross 725.8 s, production-cli-build 685.6 s, adapter-clippy 413.8 s,
file-provider-controls 345.8 s, fixed-route 241.2 s, root-tests 206.7 s,
rune-clippy 205.4 s, adapter-polars 173.9 s, final-controls 144.2 s and
engine-image-controls 96.0 s. Gate rows passed 32 of 32 per-record and
32 of 32 cumulative. file-adapter-parity/RESULT.json sha256
734bb8ed5a8f1d49c60905bf7f3d59b589dc6a14570a4cdb292b0eb6439a296e.
fixed-route/RESULT.json sha256
6c76f56fc889f0efb7c8d605e63eb839043b0c76dcc27dc6cdc9dc0f967bbf05.
RESULT.json sha256:
f90f1f9e693fb10787f9ac039130641f610ae4edcfe59382fc7ebbbd413d8b44
