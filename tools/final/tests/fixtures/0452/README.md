# ADR 0452 frozen controls

This test-only tree fixes the inputs and the expected outcomes before
the installed export driver exists. No helper here may issue a release
receipt. In Step 4 supply an absolute test adapter that translates
the interfaces below to the real encoder, driver and verifier. Require
their exit statuses and evidence. Never branch on a fixture name, forge
a successful build, accept a client-provided verification flag or guess
a failure from a filename. The adapter can isolate expensive verification
behind test fixtures only in the score decision unit tests. The real
installed path is independently required for C1, C4 and C7.

## Commands

Run the Rust integration test with the pinned Cargo. On the base the
ordinary test checks both table hashes, source mutations, the role
matrix and real SSH signatures. The two controller tests compile here
and require explicit execution with the adapter after implementation.
Set `repo` to the source repository, `oid` to an exact commit and
`dest` to an unused path outside it. Use an independent output location
for each proof exercise. Run comparison on the complete candidate.

```sh
cargo test --locked -p rnx-final --test export_identity
export RNX_EXPORT_TEST_ADAPTER="$adapter"
cargo test --locked -p rnx-final --test export_identity -- --ignored
bash tools/final/tests/fixtures/0452/proof.sh "$repo" "$oid" "$dest-proof"
script=engine/launcher/tests/export-identity.sh
bash "$script" prepare "$repo" "$oid" "$dest"
bash "$script" coverage "$dest" "$adapter"
bash "$script" compare "$dest" "$adapter"
```

## C1 and C4

`prepare` creates independent single-parent commits using temporary
indexes. Each changes only the named files. Keep the supplied repository
available for its shared clone. To rehearse only the plants on a base
without a manifest, add its proposed absolute TSV path as the last
argument. Neither acceptance command admits that rehearsal directory.

* `cold REPO OID ROW` takes a canonical export, new source, temporary
  and target directories under the enclosing repository, and writes
  retained files named installed, engine, helper, candidate-EXPORT.json,
  the archive and the evidence under ROW. No warm target or reuse.
  `verify REPO OID ROW` runs D6 with an independent reconstruction
  of this commit. Require success separately for each side of each
  pair. Compare the three files and the receipt excluding only provenance.
* An expected coverage or preflight rejection exits 1 and records
  status REFUSE, stage, role and offending path in fault.json. Require
  the actual named rejection and no issued receipt, even a partial one.
  An unrelated compiler error cannot pass. The six expected diagnoses
  are in export-identity.sh. The wrong-role include uses a real source
  in R and requires the compiler read in E to fail. Both paths resolve
  inside the same repository. The escaped manifest path must fail
  before a compiler can supply any reads.

## C2

`inputs DIR` creates an isolated writable source copy in DIR/source
and options.json. `project DIR` reads those inputs anew and writes
the actual projected ids, recipe and provenance as JSON on stdout.
No checkout authentication is implied by this encoder-only test.
`inputs.tsv` lists the exact edit and changed IDs after component
propagation. E feeds H, both feed R. A dash means no change. Toggle
only R's synthetic feature list. For the tool case, change only the
cc fingerprint in options.json. `check-tools DIR` compares the changed
map against the independent reference using the verification rule.
It must fail with exit 1 and tool-mismatch on stdout. The shared module
tests will separately cover SHA-256 vectors, frame lengths, domain
separation, canonical order and marker normalization.

## C3

`proof.sh` compiles the real emitter in each source context. The
export probe uses a valid expanded marker and the copy uses its literal
source under a different repository with a copied proof. Trace Git
and refuse discovery from either. The checkout probes cover successful
empty status, a nonempty status and command failure. The fault probes
remove the proof, truncate the raw tree, replace just the Rune field,
cross the proof with another commit and replace just its revision.
Each fault must refuse the build with the specified diagnostic family
and no emitted identity. The optional final argument `legacy` is for
the base observations only. On the base a failed status is dirty with
known coordinates. The new emitter must explicitly report unknown-dirty.

## C9

`pair DIR plain|patched` creates a fresh isolated verified pair, a
frozen check named fixture and canonical freeze.json, index.json and
request.json. Use two distinct Git commits with matching inputs and
real regular files at each of scored/ and fresh/ named installed,
engine, helper, observer and witness. Include receipt.json and
verification.json on both sides. Keep independent reference inputs
and reconstruction files. Never hardlink to another side or reference.
Use the same workload and method, with a fixed baseline. For patched,
apply the same separately bound overlay on each parent, reconstruct
the observer independently and check it as a derived input. For plain
use a pristine observer. Reuse of previous results cannot stand in for
these fixture inputs.

The caller request binds old_commit and new_commit, and fresh contains
the named SHA-256 fields (or Git ID for parent), roles and observer_kind
from carry.tsv. These are the actual comparison inputs or expected
bindings, not extra fields the verifier can ignore. In particular,
recipe names the canonical recipe digest, runner and engine name the
digest payloads of the tagged IDs. Independently validate them against
the submitted receipts. Pin the original index digest before mutation.

Sign the freeze and index via sign.sh using private test keys. Verify
the freeze and the exact selected score commit with the supplied allowed
file, principal test@example.invalid and key fingerprint in fingerprint.
The signed, wrong and unsigned commits have the same tree. The index
is a map of logical names to SHA-256 and length and binds the scored
evidence. Both the committed blob and retained index must agree.
The fixture supplies a clean private bare repository checked/ for
verification. The key material is temporary and never part of a receipt.

`carry DIR SCORE-OID` exercises the decision and writes fixture-CARRY.json.
The test mutates one input after signing. File flip changes just the low
bit of byte zero and preserves the recorded hash. Remove leaves the
metadata intact. Select passes a different commit for the identical
tree. Change alters just one binding, drops the observer role or claims
that the patched observer is pristine. Both positive decisions require
exit 0 and CARRY linked to the original signed object, index digest and
both commits. Every negative requires exit 1, RESCORE and a reason.
Keep case names and expected outcomes out of the request. A failure
to launch the verifier cannot pass any refusal test.

## Base observations for C5 through C8

Direct checks used published base 71a663ae on nano. Retained checks
come from the complete 0451 FINAL-v1 on 33912d0a. Its verified
documentation successor 71a663ae changed only the 0451 implementation
record. The Step 3 manifest binds the direct logs, eight retained
stage receipts, their logs and the successor link.

* C5. The exported base worker reported protocol 1 and the same Rune
  identity as the CLI, then acknowledged shutdown. The retained
  default Jupyter tests accepted matching peers and rejected protocol
  and identity mismatches. The kernel integration passed. The base
  knows only its old handshake.
* C6. All three version aliases gave the same two lines. Both full
  export scripts passed. Different enclosing repositories and Cargo
  homes gave the same three files. Both checkout path probes passed.
  The swapped wrapper changed the image. The old combined stock source
  and README plant changed the image and runner and produced the
  planted diagnostic. It cannot isolate a README edit. The retained
  release metadata suite passed all 13 tests, including the legacy
  version format. The archive warm invalidation test passed.
* C7. The retained production gate passed 32 per-record and 32
  cumulative rows. For per-record shared_rows T native-on the two
  residuals were both -41 with setup allowance 11. Payload, launcher
  and measurement-input invalidation controls passed. The base checks
  a version substring in development. Receipt verification, reuse
  and headroom under the new line require the candidate.
* C8. Cold and warm installed runs returned 42 with the same cache
  generation and unchanged file inodes. The engine package rebuild
  test passed warm reuse, failed and interrupted replacement, and
  altered bundle refusal. The retained installed-file suite passed
  all 11 tests. Assembly key and parity selector tests passed, as did
  all 148 parity cases. New input paths do not exist on the base.
