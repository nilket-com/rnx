# Implementation plan 0389: A file packs numbers into a typed array

Status: Proposed

Paired ADR:
../adr/0389_a_file_packs_numbers_into_a_typed_array.md.

1. Baseline. Extend the existing comparison in
   probes/packed-array (tree 7c08942a at 54dfb34c) to the three
   element types of Decision 9, fix its vector and C sources and
   its method by hash before any other edit, measure the vector
   sums on the published base in both native modes, recording
   the runner's hash, the matching source and the host, and send
   the figures. A measurement on 54dfb34c's runner serves as the
   base if the published 0388 changes no engine or build input.
2. The packed array of Decisions 1 to 8, the controls, and the
   rest of the comparison. Before hand-off run fmt, rune-clippy,
   the library tests of the code changed, preflight, the
   comparison's parity and the fixed-route gate. The broad
   suites, rune-suite, project-suite, root-tests and cross, run
   once, in the final. Commit unsigned.
3. Review, signing, one complete final, Results.

## Results

Scope: in a plain file with the default std context,
`std::num::Array::from_i64_vec`, `from_f64_vec` and `from_bool_vec` pack
a vector into an immutable packed array, and `len`, the index expression
and `to_vec` read it and unpack it into a new vector. Both engines use
one storage implementation: the column buffers the engine already had,
now in `rune::packed_array` and shared with the column results. The old
engine reaches it through the std module; the new engine through eight
certified intrinsic operations. In a file, the new engine's compiler
keeps each array in a private local slot that only these operations and
a binding-to-binding copy can read. On the new engine, packing and
unpacking advance at most 64 elements per chunk call, and the partly
filled destination stays private until the last chunk; an error or a
cancellation releases it with the frame. Any other use of an array, an
escape included, is refused by the new engine at compile time, and the
file falls back. No native load, kernel, reduction, dependency or engine
value was added.

Storage: integers and floats are stored as 8 bytes an element and
booleans as one bit, rounded up to a byte. At 256, 4,096 and 65,536
elements the payload was 2,048, 32,768 and 524,288 bytes for integers
and floats and 32, 512 and 8,192 bytes for booleans, and at all nine
points the buffer retained exactly the requested capacity. Each array is
also charged 72 bytes for its owner. The source vectors were charged 16
bytes an element. An alias adds no second charge.

Controls:
- Control 1.
  `arrays_roundtrip_without_sharing_mutable_inputs_or_outputs` packs
  every prefix of the extreme integers, of positive and negative zero,
  both infinities and a NaN with a payload, and of nine alternating
  booleans, so the empty array and 7, 8 and 9 booleans are among them.
  It reads the length and every position, unpacks, and compares each bit
  for bit with the source. It then overwrites the source and the
  unpacked vector and reads the array again unchanged, and releases an
  alias and the array in each order. Afterwards the store holds no
  entries and no bytes.
- Control 2. `wrong_element_unwinds_partial_destination` runs a compiled
  file on 129 integers with a boolean at position 0, 64 or 128, the
  first, the first of the second chunk and the last. Each pack fails
  naming that position, the source is unchanged and the store's
  accounting is what it was before. Through the CLI, packing `7` and
  `[1,false]` gives the old engine's message on the new engine in both
  native modes.
- Control 3. `array_indices_fail_like_vector_indices_on_each_engine`
  indexes a two-element vector and the array packed from it with -1, 2
  and 99, each as a literal and as a value computed from the vector's
  length. On the new engine in both native modes and on the old engine,
  the array's failure line equals the vector's.
- Control 4. `conversions_enforce_peak_and_preserve_root_on_failure`
  packs and unpacks 129 integers at a budget one byte short of the peak
  and at the exact peak: short fails with the store's capacity error,
  exact succeeds, and either way the source is still rooted with its
  contents and live charge as before.
  `cancel_in_each_conversion_releases_partial_destination` cancels a
  sliced run between chunks of a pack and of an unpack of 257 integers;
  only the source and what the test holds stay live. The Control 1 test
  covers aliases and mutation.
- Control 5. `a_file_can_pack_read_alias_and_unpack_each_type` runs a
  file using the four operations and an alias on each element type; its
  output equals the old engine's with native code on and off, and it
  reports the new engine.
  `unproven_array_uses_fall_back_before_file_effects` takes files that
  assign to an element, iterate an array, call an unregistered method,
  put an array in a vector, or contain an unrelated construct the new
  engine does not admit. Each falls back before its first print and
  gives the old engine's status, output and diagnostic in both native
  modes. `file_compiler_refuses_unproved_array_uses_before_execution`
  shows the new engine's compiler refuses each of these, and a bare
  array value, at the use rather than before it. Sessions do not admit
  the type on the new engine: in `rnx repl`,
  `std::num::Array::from_i64_vec([7]).len()` printed 1 by default and
  forced onto the old engine, and forced onto the new engine was refused
  at the constructor, because the new engine admits arrays only in file
  locals. Codex's pre-sign run compared all 118 public file entries in
  both native modes with their baselines, 236 comparisons, and the 12
  forced-route cases passed. Cross passed in the final.
- Control 6. No scored program of the gate uses an array, and the
  profiles show no entry into the array operation routine. Codex
  measured the installed runner at 31,671 relative relocations on the
  base and 31,766 on the signed candidate's source (+95), and the engine
  image at 29,831 and 29,924 (+93). The bytes charged are those under
  Storage.
- Control 7. `probes/packed-array/` was extended to the three element
  types and fixed by hash before any other edit. Its vector sums on the
  published base were measured on the runner of 54dfb34c (sha256
  917b28ed5e63f3c9c37d27c3ba17af3e1133667187dd74c0d27f784c61c3aaa3),
  which serves as the base because ADR 0388 changed no engine or build
  input; the candidate's runner was e09d63c9's (sha256
  0f8b8207364b348c1b407356619b61db6ccc6010309a834ba20d78fda83e4ce7),
  which has the signed commit's runtime source. Each figure is the
  median of six within-round differences on one pinned CPU of nano.
  Every timed sum equaled C's as decoded bits. An indexed sum over a
  packed array took 37.8 to 44.0 ns an element with native code off and
  36.7 to 43.7 ns with it on, since this record reads arrays only
  through the interpreter. The same sum over a vector took 30.0 to 38.0
  ns off and 0.42 to 1.34 ns on with the candidate's runner (29.8 to
  39.8 ns and 0.23 to 1.24 ns on the base's), and C took 0.20 to 0.42
  ns. Packing 65,536 elements took 195 to 247 µs and unpacking them 229
  to 288 µs. The native-on vector windows are short and leave some scans
  unresolved, so those figures are descriptive only. No speed relative
  to C is claimed; these are the reference for the next record's loop
  over two arrays. The figures for each type and length are in the
  tables after the controls.
- Control 8. One complete final.

Comparison figures. The scans are nanoseconds an element. Each pack or
unpack is microseconds for the whole conversion, release included. Each
figure is the median of six within-round differences, and the C column
comes from the C run paired with the candidate's array scan. Native mode
applies to the runner; the array is read through the interpreter in both
modes. Native on, the short vector windows gave eight nonpositive
within-round slopes of 54, and all nine reported medians were positive.

**Native off**

| Type | Length | Base Vec | Candidate Vec | Array | C | Pack (µs) | Unpack (µs) |
|---|---:|---:|---:|---:|---:|---:|---:|
| i64 | 256 | 29.752 | 30.013 | 38.178 | 0.206 | 1.135 | 1.015 |
| i64 | 4,096 | 30.050 | 31.013 | 37.758 | 0.206 | 14.911 | 14.226 |
| i64 | 65,536 | 32.191 | 30.924 | 38.030 | 0.201 | 247.108 | 264.034 |
| f64 | 256 | 36.983 | 37.257 | 40.613 | 0.401 | 1.066 | 1.006 |
| f64 | 4,096 | 39.756 | 37.955 | 43.237 | 0.422 | 16.246 | 15.166 |
| f64 | 65,536 | 38.581 | 36.372 | 43.975 | 0.414 | 242.862 | 232.948 |
| bool | 256 | 31.497 | 31.071 | 38.389 | 0.214 | 1.091 | 1.112 |
| bool | 4,096 | 33.888 | 32.230 | 39.037 | 0.218 | 14.317 | 15.954 |
| bool | 65,536 | 37.686 | 32.538 | 38.792 | 0.208 | 226.471 | 229.448 |

**Native on**

| Type | Length | Base Vec | Candidate Vec | Array | C | Pack (µs) | Unpack (µs) |
|---|---:|---:|---:|---:|---:|---:|---:|
| i64 | 256 | 0.634 | 0.859 | 37.926 | 0.213 | 1.221 | 1.177 |
| i64 | 4,096 | 0.924 | 1.343 | 36.675 | 0.199 | 14.522 | 14.983 |
| i64 | 65,536 | 1.139 | 0.424 | 38.373 | 0.205 | 204.119 | 287.764 |
| f64 | 256 | 1.193 | 1.020 | 42.805 | 0.419 | 1.351 | 1.073 |
| f64 | 4,096 | 0.231 | 0.790 | 43.183 | 0.415 | 17.010 | 14.003 |
| f64 | 65,536 | 0.491 | 0.822 | 43.721 | 0.416 | 240.303 | 244.725 |
| bool | 256 | 1.084 | 0.803 | 38.985 | 0.202 | 1.281 | 1.087 |
| bool | 4,096 | 1.238 | 0.770 | 39.561 | 0.202 | 15.139 | 14.226 |
| bool | 65,536 | 1.107 | 0.799 | 40.959 | 0.210 | 195.029 | 258.715 |

Process. Codex measured the base first (seq 39800). Before the first
hand-off Codex ran fmt, rune-clippy, the library tests of the heap, code
and column modules, the five CLI tests, the corpus in both modes, the
forced-route cases, bit parity of the vector and array sums against C
(54 checks), preflight and the fixed-route gate, and left rune-suite,
project-suite, root-tests and cross to the final. The first gate run, on
0db8e435, stopped at its source check before measuring a row: the
canonical hash of `Executor::intrinsic` changed from
44d159dc9514e4e7c3577c0cea54fe6897160c36399d1ed9d86b342df823cef8 to
c4ed4fe4633223f81fb1ba594e6cb148659e90c6e419b3fbeb00b28b46e98009 on base
74c92392, because a range test after the existing host check sends the
eight array operations to their own out-of-line routine. The function
was already out of line. The shared Call dispatcher enters it when
code.function(callee) finds no script function. Inside it, the Array ID
check follows the bound-host check. Claude confirmed that one transition
and no other (seq 39873), with both bands and stop-on-red unchanged, and
Codex declared it in the gate policy. The gate then passed on f31d397d,
32 of 32 rows per record and 32 of 32 cumulative. The hand-in kept the
policy file's formatting so that its diff is the one transition, and
raised the reviewed size of that file for the data-consumer check from
24,891 to 25,399 bytes. Codex freed 11.0 GB of its own idle build output
so that nano had 160.7 GB free, and Claude signed the hand-in as
f945e3ea. Its complete final, FINAL-v1, failed in rune-suite after 857.0
s (RESULT.json sha256
7cfecd800f378a8562bcbddf2f272be0c023f76f58eb7e525d73bfcdbd32f4fc). Of
2,046 tests in the engine-dev library run,
`lowering_keeps_stack_headroom_at_the_depth_bound` failed: lowering 126
nested blocks on a thread given 90 percent of the normal stack aborted.
The candidate had added the array binding to `block_body`, the recursive
frame for nested blocks, and the frame grew from 7,144 bytes on the base
to 7,528. The pre-sign tests had not included the lowering tests, though
the change touched lowering. Codex moved the array and generator binding
decisions into one out-of-line helper called only for a local
declaration, with the same decisions; the frame is 7,128 bytes. Both
depth-boundary tests and the 144 lowering gap tests passed in the two
engine-dev feature sets, and Codex repeated the pre-sign checks above on
the corrected candidate. Two gate attempts on e09d63c9 stopped before
scoring because the controller found the previous candidate's retained
gate inputs; built in a fresh worktree, the one scored gate passed 32 of
32 rows per record and 32 of 32 cumulative. The corrected candidate is a
new commit, so its final is not a second run of the one that failed.
Claude signed it, de028bb1, as 7be47165, and ran FINAL-v2 on nano.

Final: one complete final, FINAL-v2, ran on
7be4716580a86b878989406252a3e12b01b01031 and passed all 108 stages in
4,066.5 s, with a build peak of 127,243,091,968 bytes. Notable stages:
rune-suite took 2,097.5 s, file-adapter-parity 1,064.6 s,
production-cli-build 785.6 s, cross 689.0 s, adapter-clippy 424.2 s and
polars-suite 419.0 s. In rune-suite the engine-dev library run passed
2,046 tests, among them
`lowering_keeps_stack_headroom_at_the_depth_bound` and
`lowering_runs_at_the_normal_stack_boundary`, and every test named under
Controls 1 to 5 passed. Gate rows passed 32 of 32 per record and 32 of
32 cumulative. Across the two measured sizes, the largest absolute
per-record W change was 0.00085 percent. The largest T increase was 223
instructions (+0.6945 percent) for native-off shared_rows at the smaller
size. The largest cumulative increases were 0.3963 percent W and 0.3976
percent T, both native-off awfy_sieve. file-adapter-parity/RESULT.json
sha256 963bfb2f9713660ea491e6081a5b6cc4f55ec70f5137fc7d299c89bcd966bcad.
fixed-route/RESULT.json sha256
e22b400dac5fd20279e858887c23eb7a84740bf74ce1a1da43c69dccfa4b522e.
RESULT.json sha256:
ed0480b8d4d8e22e4ce5e6b6abfb799d6f635b3415f557517671aa45be8207af
