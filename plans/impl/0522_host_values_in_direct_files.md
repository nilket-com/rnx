# Implementation plan 0522: Host values in direct files

## Steps

1. Build the registry from the serving modules. Compare both ways
   with `tests/fixtures/host_registry.tsv` and the groups in
   `host_groups.tsv`. Include protocols and names without help.
   Exercise an extra registration as a negative control. Keep
   eligibility separate from the route actually installed.
2. Capture conversions in Rune before erasure. Enroll the trusted
   synchronous groups in Polars and Candle after specialized
   handlers. Regenerate the Polars wrappers and native descriptors
   from the generator. Keep registration out of ordinary startup.
3. Check each body in the compiler. Exercise constructors, named
   and held functions, fields, aliases, joins, writes, protocols
   and dynamic spellings. Check each producible candidate before entry.
4. Transport repeated values through one Store graph. Exercise
   two readers, writer conflict, a take before conversion failure,
   inner moves, drops, panic, release and cancellation. Check that
   a VM already active on the thread supplies no dispatcher.
5. Reconcile growth and remaining fuel. Check a real frame and a
   synthetic receiver on success and failure. Declare the changed
   dispatch bodies `intrinsic` and `host_call` in the fixed route
   policy. Check the iterator identifiers against the other fixed
   families, including the packed source operation.
6. Compare the generated file calls, receiver paths and host keys.
   Run formatting, the four Rune lint configurations, root and
   adapter lint comparisons, naming, inventory and preflight.
   Keep signed release gates and provider parity separate.

## Direct files and installed providers

Keep the installed ABI unchanged. Compile the refusal oracle with
the same common registrations that precede direct enrollment in the
two adapters. Compare the full inventory separately. Keep the
provider's reasons, source ranges, zero output and effect counters,
including the refusal at `scored.sort` in the shipped model.
The paired launcher must still refuse that model before its first
print. The next bridge record owns installed dispatch.

The table names the direct controls in `engine/image/tests`.
The old routes come from running the same sources on 0521
(`8ef73cb50`). For each row run the forced VM and candidate with
native off and on. Require one exact route line, identical exit
status, byte-identical stdout and identical stderr after removing
only the route line. Check each mode independently.

| Direct case | Route on 0521 | Route on 0522 | Proof in each mode |
| --- | --- | --- | --- |
| `options-other` | legacy OpaqueReceiver | execution | `with_maintain_order(true)` succeeds, prints `before` once and exits 0 |
| `options-flag` | legacy OpaqueArgument | execution | wrong flag type, one `before`, same error and exit 1 |
| `options-arity` | legacy OpaqueReceiver | execution | missing method argument, one `before`, same error and exit 1 |
| `options-receiver` | execution | execution | missing method on a string, one `before`, same error and exit 1 |
| `options-factory-arity` | legacy Arity | legacy Arity | invalid constructor arity, one `before`, same error and exit 1 |
| `append-model-direct` | legacy OpaqueReceiver | execution | original model with one `model-start`, identical score and exit 0 |
| `direct-ordinary-copy` | legacy OpaqueReceiver | execution | unknown Tensor method, same diagnostic and exit 1 |
| `direct-height` | legacy OpaqueOperation | execution | identical frame height and exit 0 |
| `direct-empty-frame` | legacy OpaqueEntry | execution | identical empty frame width and exit 0 |
| `direct-sort-options` | legacy Native | execution | identical `default_().maintain_order()` value and exit 0 |

Keep `append-model-fallback` as an independent fallback check. Add
`polars::version()` at the end of the model to force legacy Native.
The first print must occur once, with the same score and exit 0.
The provider's raw `default_()` refusal stays pinned. The direct
test reads the boolean because the two renderings of the opaque
object differ by a leading root separator.

The early branch for producers with an existing credit check left
the original handler in the method table for `DataFrame::to_dense`
and also covers the qualified constructor `Tensor::from_dense`,
but no other stock method has that shape and validation stopped
execution with `InvalidCode` before the original could run.
Tensor export, pair and unary methods use separate file readers.
Exercise the general case in
`shared_producers_pin_checked_handlers_across_modules`. Pass a
receiver into a helper, return a block whose module supplies only
a display witness, and feed that block to a shared constructor.
Make both original handlers panic and count exactly one credited
call to each replacement.

## Direct comparison method

Use distinct forced VM and candidate binaries from the same
rebased source. Run each file with both native settings on both
binaries. Isolate output files. Prepare CSV, IPC, Parquet, NPY
and NPZ inputs before the call. Record the selected engine and
compare exit status, stdout and diagnostics independently.
Remove only the route line and the debugger's Unit marker from
the comparison streams. Separate failures to compile on both sides.

Split a failing batch down to individual probes. A successful
batch needs four successful exits, matching streams, a completion
line and one marker after each named call in order. Require a
marker in the returned Err arm with identical error text for
error-only evidence. A setup failure cannot supply such a marker.
Many probes drop the returned value. They show the wrapper ran
but do not establish equality of every payload.

## Runtime selection controls

1. Run all 15 ordinary Polars files and all three top-level demos.
   Compare a shared len site on Series, a script pair, Column and
   Series again. Compare a missing method, its hash and its location.
   Count matching runtime errors apart from successful results.
2. Try a reader through a capture and a helper. Withhold the reader
   grant. Check refusal before output and verify that a session, eval
   or another domain cannot reuse the file's authority.
3. Hold a frame across a timer wait, inside an async helper, and in
   a suspended generator. Drop each on every exit. Check snapshots
   of the value and of an enclosing container.
4. Mutate through an alias after a nested read. Pass an alias back
   during an exclusive write. Try a script value of the wrong type
   inside a sequence. Verify argument diagnostics, release and bytes.
5. Take an owner through a parameter and observe the moved state from
   a list, field and capture. Repeat with a later conversion failure.
6. Call a forbidden provider through a parameter. Keep the same name
   available on ordinary iterators when that provider is unreachable.
   Insert a hashable type through a parameter and compare with a plain
   tuple key, a map value and a receiver without HASH.
7. Compare binary operations, equality, nested clone and formatting,
   native indexing and iteration with the VM. Keep address differences
   in the strict comparison. Separately identify the changing bytes.
8. Recheck both native modes on the 348 plain programs, the 69 paths
   and each of the 177 paths with each original operation and one
   known method. Record reasons for fallback, including key refusals.
   Time compilation with identical modules and interleaved controls.

## Review controls

* Exercise the export layout test on the identity manifest and
  reverse the bridge additions to recover the script module layout,
  then undo script modules to recover the packed layout.
* Pass a TimeUnit and a Dimension through comparison helpers.
  Check the partial order through a vector and the total order with
  Dimension sorting. Include an unordered synthetic return and a
  registered handler with the wrong signature.
* Compare direct and held std::ops::hash with the same host operand.
* Put one native owner under an option, object and repeated vector
  elements. Observe growth once, an escaped alias, and final release.

## Runtime selection results

Each program ran with native off and on. Engine counts include
runtime errors. Different overlaps the route columns. Both failed
to compile includes identical build diagnostics without a source
position. None of those rows supplies a runtime comparison.

| Suite | Programs | Engine | Refused | Both failed to compile | Different |
| --- | ---: | ---: | ---: | ---: | ---: |
| Polars ordinary scripts | 15 | 15 | 0 | 0 | 0 |
| Top-level demos | 3 | 3 | 0 | 0 | 0 |
| Polars 69 × width | 69 | 69 | 0 | 0 | 0 |
| Polars 69 × len | 69 | 69 | 0 | 0 | 0 |
| Candle 69 × elem_count | 69 | 69 | 0 | 0 | 0 |
| Candle 69 × len | 69 | 69 | 0 | 0 | 0 |
| Polars 177 × width | 177 | 169 | 0 | 8 | 1 |
| Polars 177 × 8 original operations | 1,416 | 1,352 | 0 | 64 | 8 |
| Candle 177 × elem_count | 177 | 169 | 0 | 8 | 3 |
| Candle 177 × 8 original operations | 1,416 | 1,352 | 0 | 64 | 264 |
| Polars plain corpus | 348 | 348 | 0 | 0 | 0 |
| Candle plain corpus | 348 | 348 | 0 | 0 | 0 |

Twelve ordinary scripts and all three demos succeeded. The other
three scripts called height on a Result and matched the VM's
diagnostic. The mixed len call on Series, Pair, Column and Series
returned Ok(3), Ok(7), Ok(3) and Ok(3). Each adapter ran the same
348 plain programs against its earlier build. Each had 178 values
and 170 errors in each mode. The plain comparison normalizes
addresses, standard path prefixes and debugger result lines.

The strict receiver comparison failed on 276 rows. The original
operations are len, sum, zap, clone, get, to_string, shape and eq.
Every compilable case ran directly. The 144 compile failures include
36 identical build diagnostics for the two unresolved iterator
paths. Keep every raw difference, including changing addresses.

* In 18 tuple parameter probes, the VM tries to read tuple element
  one from the first element. The engine destructures the original
  pair as in ADR 0520. Its result or error agrees with binding the
  same argument through a one-element vector in all 18 controls.
* In 257 rows only the Tensor marker varies. Its address changes
  between processes and the engine uses the unprefixed type path.
  One more program observes length 43 where the VM reports 45.

### Native keys and ordering

The three former key refusals now run directly and match the VM.
Four separate map and set controls on DataFrame and Tensor report
the missing HASH protocol on the engine. The sorted report printed
`4`, collection printed `24 2` and a held hash compared equal to
the direct call. A moved DataType produced the same read error in
both engines. Test an invalid HASH result and a missing EQ separately.
Check direct and held hash, insertion, method collection, and
`std::slice::Iter::collect::<std::collections::HashSet>` both as a
call and as a function value. Include a file that constructs the
owner without hashing it. Each must refuse before entry with
OpaqueArgument.

In the serving registry all 97 Polars types with HASH had certified
HASH and EQ handlers. Both installed functions matched the certified
allocations for each owner. Candle registered no types with HASH.
Neither adapter therefore loses a type to this admission check.

Use distinct DataType values to check replacement, lookup, removal,
membership, map equality and collection into both containers.
Repeat under a tuple, a list and an option. Read back all 80 tuple
keys after growth. Force a panic in HASH and a collision followed
by a panic in EQ. Check the previous entry, both writable owners
and the final Store balance for both table types.

The counting control used a shared host key. Each simple lookup
used a distinct equal key. For growth, insert 11 with value 42,
change it to 22 through an alias, insert 100 through 131 and look
up 22. Both native settings gave the same observations.

| Operation | VM HASH | VM EQ | Engine HASH | Engine EQ | VM result | Engine result |
| --- | ---: | ---: | ---: | ---: | --- | --- |
| Map insert and get | 2 | 1 | 2 | 1 | 42 | 42 |
| Set insert and contains | 2 | 1 | 2 | 1 | true | true |
| Changed map key after growth | 86 | 4 | 34 | 0 | 42 | absent |

The VM hashed 22 five times including the lookup. The engine only
hashed it at lookup because ADR 0517 retains insertion hashes.
Growth counts above describe one run. Equality probes depend on
bucket collisions. Test repeated hashing of 22 on the VM and a
single call on the engine without depending on random placement.

To isolate growth after a move, insert `(0, k)` with a DataType
`k`, drop `k` through its alias and insert 64 more tuple keys with
distinct integer prefixes. Both native settings reached 65 entries.
The VM failed while rehashing the moved key. Separately, sorting
three TimeUnit values after moving the middle one gave the engine's
moved-value error and the VM's missing CMP error.

In a real asynchronous file, keep a frame across a timer. A normal
wake printed width 0. Ctrl-C during a ten-second wait exited with
status 130 before the second print. Repeated waits stopped at 500
work units. With 8,192 tuple keys containing a DataType, a checked
file failed with StoreCapacity at 1 MiB and succeeded at 128 MiB.
Both settings also reproduced the moved tensor difference in the ADR.

The registry comparison found four new typed bindings among the
5,865 planned names. These are INDEX_GET on DataFrame, PARTIAL_CMP
on TimeUnit and both CMP and PARTIAL_CMP on Dimension. The totals
are 5,270 typed, 549 direct, ten specialized and 36 unbound. A shared helper
indexed a frame by column name and number and a vector by position.
A converted string key became unreadable through its alias. Check
inline indices for conversion to usize before invoking the provider.

## Historical evidence before runtime selection

The following runs describe the original unsigned pair. They cannot
establish the routes or release readiness of the replacement.


The earlier controls supplied 2,155 names with execution evidence.
Those programs were not replayed in this sweep. The following
rows are disjoint. A matching error is never a value return.

| Scope | Names | Value or unit | Error only | Bound without evidence | Unbound |
| --- | ---: | ---: | ---: | ---: | ---: |
| Previously bound without evidence | 3,121 | 2,382 | 372 | 367 | 0 |
| Additional typed bindings | 549 | 508 | 9 | 32 | 0 |
| Remaining signatures | 40 | 0 | 0 | 0 | 40 |
| Total in this sweep | 3,710 | 2,890 | 381 | 399 | 40 |

Candle supplied 70 returns and 32 matching errors. Four probes
failed during model setup and three selected the VM. Polars
supplied 2,820 returns and 349 matching errors. The table below
reports strict differences by probe. Retry rows revisit names
in the preceding rows and cannot be added to them as new names.

| Run | Status and message | Message alone | Different stdout | Both failed to compile |
| --- | ---: | ---: | ---: | ---: |
| Candle | 0 | 0 | 0 | 0 |
| Polars first inputs | 42 | 122 | 0 | 0 |
| Polars corrected inputs | 32 | 23 | 0 | 0 |
| Polars timezone and list inputs | 0 | 0 | 0 | 0 |

The first two Polars runs failed strict equality. Each changed
status was a host panic. Panic diagnostics also contained process
identifiers. Each message-only difference was the path of a
returned Polars error during setup. Revised inputs included valid
JSON, a named grouping column and Arrow arrays of the right type.
The last retry exercised four timezone names and refused fifteen
list probes. Retain the original failures. Only independently
verified matching calls contribute to the evidence table.

## Earlier receiver and key controls

Apply both operations to each of the 69 receiver expressions.
For the other 177 expressions run the original eight operations
in async main, then use a separate probe with the adapter's known
method. This last probe uses ordinary main where possible. A
working method cannot validate another operation on the same path.

| Adapter and suite | Operation | Direct match | Different output after refusal | Other fallback | Both failed to compile |
| --- | --- | ---: | ---: | ---: | ---: |
| Candle, 69 | len | 0 | 0 | 69 | 0 |
| Candle, 69 | elem_count | 3 | 0 | 66 | 0 |
| Polars, 69 | len | 0 | 0 | 69 | 0 |
| Polars, 69 | width | 4 | 0 | 65 | 0 |
| Candle, 177 | eight original operations | 0 | 255 | 1,113 | 48 |
| Candle, 177 | elem_count | 7 | 2 | 162 | 6 |
| Polars, 177 | eight original operations | 0 | 0 | 1,368 | 48 |
| Polars, 177 | width | 7 | 0 | 164 | 6 |

The strict receiver comparison failed. In all 257 differences
the candidate selected the VM. The only changing bytes were
addresses in Tensor debug text. A second check removed only that
address inside the Tensor marker and verified every difference.
There were no status or message differences. All 108 failures
to compile on both sides are excluded from execution evidence.
Of 21 direct matches, 15 succeeded and six returned matching
failures. None of the fallbacks count as direct execution.

Insert a frame and a tensor separately into HashMap and HashSet.
All four files selected the VM with OpaqueArgument in both modes.
The forced VM synthetic control uses distinct equal keys. Insertion
and lookup invoke HASH twice and EQ once per collection. Test
`==` and `assert_eq!` separately from `std::ops::eq`.

## Ownership controls

Pass the same frame twice to vstack_mut and check the argument
number and access conflict. Consume an expression namespace
through one alias and verify the error through another. Compare
these diagnostics against the VM. A successful append from
49,152 rows must show 98,304 through the original alias. Allow
the inputs at 1 MiB, reject the growth there and allow the append
at 128 MiB. Observe a weak column reference after release on
success, conflict, capacity failure, unwind and cancellation.
Keep synthetic tests for repeated roots and nested aliases, a
failed later conversion, growth and shrinkage, bytes, graph
limits, cycles, implicit protocols and escaping values.

## Earlier names without a direct binding

Each line gives one complete registry name.

### A mutable frame argument needs a second write lease and retained-size reconciliation (3)

```text
polars::CsvWriter::finish
polars::IpcWriter::finish
polars::ParquetWriter::finish
```

### Ordering protocols now covered by the typed conversion (3)

```text
polars::TimeUnit::PARTIAL_CMP
polars::arrow::Dimension::CMP
polars::arrow::Dimension::PARTIAL_CMP
```

### Dense belongs to the interchange module. The local adapter has no type witness (4)

```text
candle::NliModel::score
candle::TextEncoder::embed
candle::similarity
polars::DataFrame::from_dense
```

### Dynamic or byte return needs an ownership and alias policy (10)

```text
candle::Tensor::to_scalar
candle::Tensor::to_vec
candle::Tensor::to_vec0
candle::Tensor::to_vec1
candle::Tensor::to_vec2
candle::Tensor::to_vec3
candle::Tensor::write_bytes
candle::TextGenerator::chat
candle::TextGenerator::chat_many
polars::Sink::bytes
```

### Index protocol needs checked lowering (1)

```text
polars::DataFrame::INDEX_GET
```

### Nested dynamic input `Option<(Value, Value)>` is outside the checked argument grammar (1)

```text
polars::Expr::over_with_options
```

### Raised error channel needs a separate plan (9)

```text
polars::CategoricalNameSpace::to
polars::Expr::cast
polars::Expr::cast_with_options
polars::Expr::strict_cast
polars::LazyCsvReader::new
polars::LazyFrame::cast_all
polars::LazyFrame::scan_parquet
polars::LazyJsonLineReader::new
polars::cast
```

### Receiverless call has no registered native output leaf. Needs a plain free function binding (9)

```text
candle::Tensor::write_npz
polars::deregister_object_store_builder
polars::fmt_group_by_column
polars::get_concurrency_limit
polars::get_request_budget
polars::register_polars_abort_mechanism
polars::set_callback_budget
polars::try_raise_polars_abort
polars::version
```

## Earlier bindings without execution evidence

Each line gives one complete registry name.

### Host panic in the earlier list builder control (2)

```text
polars::AnonymousOwnedListBuilder::fast_explode
polars::AnonymousOwnedListBuilder::field
```

### Host panic in the revised inputs (32)

```text
polars::BinaryChunked::prod_reduce
polars::BinaryChunked::sum_reduce
polars::BooleanChunked::prod_reduce
polars::Column::product
polars::ColumnStats::from_column_literal
polars::JoinBuilder::finish
polars::LazyCsvReader::finish_no_glob
polars::LazyJsonLineReader::finish_no_glob
polars::ListChunked::add_to
polars::ListChunked::divide
polars::ListChunked::join_literal
polars::ListChunked::join_many
polars::ListChunked::multiply
polars::ListChunked::remainder
polars::ListChunked::subtract
polars::ListChunked::with_inner_values
polars::ListNullChunkedBuilder::fast_explode
polars::ListNullChunkedBuilder::field
polars::NumericListOp::execute
polars::ScalarColumn::from_single_value_series
polars::ScalarColumn::unit_scalar_from_series
polars::ScanSources::gather
polars::Series::product
polars::Series::select_chunk
polars::StringChunked::prod_reduce
polars::StringChunked::sum_reduce
polars::arg_sort
polars::as_struct
polars::coerce_dtype
polars::concat_arr
polars::encode_rows_vertical_par_unordered
polars::encode_rows_vertical_par_unordered_broadcast_nulls
```

### Model or tokenizer setup failed on both sides (4)

```text
candle::CrossEncoder::score
candle::NliModel::labels
candle::TextEncoder::chunk
candle::TextEncoder::count_tokens
```

### No suitable constructor or argument in the fixture set (339)

```text
polars::AggExpr::CLONE
polars::AggExpr::PARTIAL_EQ
polars::AmortSeries::CLONE
polars::AmortSeries::deep_clone
polars::BinaryChunkedBuilder::finish
polars::BinaryOffsetType::CLONE
polars::BinaryType::CLONE
polars::BooleanType::CLONE
polars::Builder::Utf8
polars::CallbackSinkType::CLONE
polars::CallbackSinkType::PARTIAL_EQ
polars::CallbackSinkType::maintain_order
polars::CallbackSinkType::with_maintain_order
polars::CategoricalArrayToArrowConverter::build_values_array
polars::CategoricalMapping::cat_to_hash
polars::CategoricalMapping::cat_to_str
polars::CategoricalMapping::get_cat
polars::CategoricalMapping::get_cat_with_hash
polars::CategoricalMapping::insert_cat
polars::CategoricalMapping::insert_cat_with_hash
polars::CategoricalMapping::is_empty
polars::CategoricalMapping::len
polars::CategoricalMapping::max_categories
polars::CategoricalMapping::num_cats_upper_bound
polars::CategoricalMapping::set_max_categories
polars::CategoricalMapping::to_arrow
polars::CategoricalToArrowConverter::initialize
polars::CategoricalType::CLONE
polars::Categories::hash
polars::Categories::name
polars::Categories::namespace
polars::Categories::physical
polars::CloudLocation::new
polars::CloudWriterIoTraitWrap::from_cloud_writer
polars::CollectBatches::start
polars::ColumnMapping::CLONE
polars::ColumnMapping::EQ
polars::ColumnMapping::PARTIAL_EQ
polars::ColumnPredicateExpr::CLONE
polars::ConcurrencyController::record_io
polars::CredentialProviderFunction::CLONE
polars::CredentialProviderFunction::EQ
polars::CredentialProviderFunction::PARTIAL_EQ
polars::CredentialProviderFunction::storage_update_options
polars::CrossJoinOptions::CLONE
polars::CrossJoinOptions::EQ
polars::CrossJoinOptions::PARTIAL_EQ
polars::CsvSerializer::CLONE
polars::DataFrameBuilder::freeze
polars::DataFrameBuilder::freeze_reset
polars::DataFrameBuilder::is_empty
polars::DataFrameBuilder::len
polars::DataFrameBuilder::reserve
polars::DateType::CLONE
polars::DatetimeType::CLONE
polars::DefaultFieldValues::CLONE
polars::DefaultFieldValues::EQ
polars::DefaultFieldValues::PARTIAL_EQ
polars::DeletionFilesList::CLONE
polars::DeletionFilesList::EQ
polars::DeletionFilesList::PARTIAL_EQ
polars::DeletionFilesList::num_files_with_deletions
polars::DurationType::CLONE
polars::ErrString::CLONE
polars::Error::message
polars::Expr::Agg
polars::Expr::from_agg_expr
polars::FileCacheEntry::update_ttl
polars::FileCacheEntry::uri
polars::FileProviderFunction::get_path_or_file
polars::FileProviderType::CLONE
polars::FileProviderType::Function
polars::FileProviderType::Hive
polars::FileProviderType::Iceberg
polars::FileProviderType::PARTIAL_EQ
polars::FileProviderType::file_part_prefix_mut
polars::FileProviderType::get_path_or_file
polars::FileScanDsl::CLONE
polars::FileScanIR::CLONE
polars::FileScanIR::EQ
polars::FileScanIR::PARTIAL_EQ
polars::FileScanIR::flags
polars::FileScanIR::streamable
polars::FileSinkOptions::CLONE
polars::FileSinkOptions::PARTIAL_EQ
polars::FileSinkOptions::file_format
polars::FileSinkOptions::target
polars::FileSinkOptions::unified_sink_args
polars::FileSinkOptions::with_file_format
polars::FileSinkOptions::with_target
polars::FileSinkOptions::with_unified_sink_args
polars::Float32Type::CLONE
polars::Float64Type::CLONE
polars::FrozenCategories::hash
polars::FrozenCategories::physical
polars::HivePathProvider::CLONE
polars::HivePathProvider::PARTIAL_EQ
polars::HivePathProvider::extension
polars::HivePathProvider::get_path
polars::HivePathProvider::with_extension
polars::IcebergDefaultFieldValues::CLONE
polars::IcebergDefaultFieldValues::EQ
polars::IcebergDefaultFieldValues::PARTIAL_EQ
polars::IcebergDefaultFieldValues::is_empty
polars::IcebergPathProvider::CLONE
polars::IcebergPathProvider::PARTIAL_EQ
polars::IcebergPathProvider::extension
polars::IcebergPathProvider::file_part_prefix
polars::IcebergPathProvider::get_path
polars::IcebergPathProvider::with_extension
polars::IcebergPathProvider::with_file_part_prefix
polars::IcebergSinkState::CLONE
polars::IcebergSinkState::EQ
polars::IcebergSinkState::PARTIAL_EQ
polars::IcebergSinkState::catalog_name
polars::IcebergSinkState::mode
polars::IcebergSinkState::py_catalog_class_module
polars::IcebergSinkState::py_catalog_class_qualname
polars::IcebergSinkState::sink_uuid_str
polars::IcebergSinkState::table_name
polars::IcebergSinkState::with_catalog_name
polars::IcebergSinkState::with_mode
polars::IcebergSinkState::with_py_catalog_class_module
polars::IcebergSinkState::with_py_catalog_class_qualname
polars::IcebergSinkState::with_sink_uuid_str
polars::IcebergSinkState::with_table_name
polars::InProcessQuery::CLONE
polars::InProcessQuery::cancel
polars::InProcessQuery::fetch
polars::InProcessQuery::fetch_blocking
polars::Int16Type::CLONE
polars::Int32Type::CLONE
polars::Int64Type::CLONE
polars::Int8Type::CLONE
polars::IoSample::CLONE
polars::IoSample::n_bytes
polars::IoSample::with_n_bytes
polars::JoinTypeOptions::CLONE
polars::JoinTypeOptions::Cross
polars::JoinTypeOptions::EQ
polars::JoinTypeOptions::PARTIAL_EQ
polars::JoinTypeOptionsIR::CLONE
polars::JoinTypeOptionsIR::EQ
polars::JoinTypeOptionsIR::PARTIAL_EQ
polars::LazyFrame::sink
polars::LogicalPlanUdfOptions::CLONE
polars::LogicalPlanUdfOptions::EQ
polars::LogicalPlanUdfOptions::PARTIAL_EQ
polars::LogicalPlanUdfOptions::predicate_pd
polars::LogicalPlanUdfOptions::projection_pd
polars::LogicalPlanUdfOptions::with_predicate_pd
polars::LogicalPlanUdfOptions::with_projection_pd
polars::MatchToSchemaPerColumn::CLONE
polars::MatchToSchemaPerColumn::EQ
polars::MatchToSchemaPerColumn::PARTIAL_EQ
polars::MatchToSchemaPerColumn::extra_struct_fields
polars::MatchToSchemaPerColumn::float_cast
polars::MatchToSchemaPerColumn::integer_cast
polars::MatchToSchemaPerColumn::missing_columns
polars::MatchToSchemaPerColumn::missing_struct_fields
polars::MatchToSchemaPerColumn::with_extra_struct_fields
polars::MatchToSchemaPerColumn::with_float_cast
polars::MatchToSchemaPerColumn::with_integer_cast
polars::MatchToSchemaPerColumn::with_missing_columns
polars::MatchToSchemaPerColumn::with_missing_struct_fields
polars::Model::bw_hwm_bps
polars::Model::record
polars::Model::sample_count
polars::NDJsonReadOptions::CLONE
polars::NDJsonReadOptions::EQ
polars::NDJsonReadOptions::PARTIAL_EQ
polars::NDJsonReadOptions::ignore_errors
polars::NDJsonReadOptions::low_memory
polars::NDJsonReadOptions::n_threads
polars::NDJsonReadOptions::schema
polars::NDJsonReadOptions::schema_overwrite
polars::NDJsonReadOptions::with_ignore_errors
polars::NDJsonReadOptions::with_low_memory
polars::NDJsonReadOptions::with_n_threads
polars::NDJsonReadOptions::with_schema
polars::NDJsonReadOptions::with_schema_overwrite
polars::Null::lit
polars::ObjectStoreErrorContext::CLONE
polars::ObjectStoreErrorContext::new
polars::OptIOMetrics::CLONE
polars::OptIOMetrics::add_bytes_received
polars::OptIOMetrics::add_bytes_requested
polars::OptIOMetrics::add_bytes_sent
polars::ParquetReader::set_metadata
polars::ParquetWriteOptions::with_statistics
polars::ParquetWriter::with_statistics
polars::PartitionedSinkOptions::CLONE
polars::PartitionedSinkOptions::PARTIAL_EQ
polars::PartitionedSinkOptions::approximate_bytes_per_file
polars::PartitionedSinkOptions::base_path
polars::PartitionedSinkOptions::cloud_scheme
polars::PartitionedSinkOptions::file_format
polars::PartitionedSinkOptions::file_path_provider
polars::PartitionedSinkOptions::max_rows_per_file
polars::PartitionedSinkOptions::partition_strategy
polars::PartitionedSinkOptions::unified_sink_args
polars::PartitionedSinkOptions::with_approximate_bytes_per_file
polars::PartitionedSinkOptions::with_base_path
polars::PartitionedSinkOptions::with_file_format
polars::PartitionedSinkOptions::with_file_path_provider
polars::PartitionedSinkOptions::with_max_rows_per_file
polars::PartitionedSinkOptions::with_partition_strategy
polars::PartitionedSinkOptions::with_unified_sink_args
polars::PartitionedSinkOptionsIR::CLONE
polars::PartitionedSinkOptionsIR::PARTIAL_EQ
polars::PartitionedSinkOptionsIR::approximate_bytes_per_file
polars::PartitionedSinkOptionsIR::base_path
polars::PartitionedSinkOptionsIR::cloud_scheme
polars::PartitionedSinkOptionsIR::file_format
polars::PartitionedSinkOptionsIR::file_path_provider
polars::PartitionedSinkOptionsIR::max_rows_per_file
polars::PartitionedSinkOptionsIR::partition_strategy
polars::PartitionedSinkOptionsIR::unified_sink_args
polars::PartitionedSinkOptionsIR::with_approximate_bytes_per_file
polars::PartitionedSinkOptionsIR::with_base_path
polars::PartitionedSinkOptionsIR::with_file_format
polars::PartitionedSinkOptionsIR::with_file_path_provider
polars::PartitionedSinkOptionsIR::with_max_rows_per_file
polars::PartitionedSinkOptionsIR::with_partition_strategy
polars::PartitionedSinkOptionsIR::with_unified_sink_args
polars::PlCredentialProvider::CLONE
polars::PlCredentialProvider::EQ
polars::PlCredentialProvider::Function
polars::PlCredentialProvider::PARTIAL_EQ
polars::PlCredentialProvider::stable_cache_key
polars::PlCredentialProvider::storage_update_options
polars::PolarsError::AssertionError
polars::PolarsError::ColumnNotFound
polars::PolarsError::ComputeError
polars::PolarsError::Duplicate
polars::PolarsError::InvalidOperation
polars::PolarsError::NoData
polars::PolarsError::OutOfBounds
polars::PolarsError::SQLInterface
polars::PolarsError::SQLSyntax
polars::PolarsError::SchemaFieldNotFound
polars::PolarsError::SchemaMismatch
polars::PolarsError::ShapeMismatch
polars::PolarsError::StringCacheMismatch
polars::PolarsError::StructFieldNotFound
polars::PolarsError::context
polars::PolarsError::with_expr_context
polars::PolarsObjectStore::CLONE
polars::PolarsObjectStore::error_context
polars::PolarsObjectStore::io_metrics
polars::Regime::CLONE
polars::Regime::state
polars::RollingCovOptions::CLONE
polars::RollingCovOptions::EQ
polars::RollingCovOptions::PARTIAL_EQ
polars::RollingCovOptions::ddof
polars::RollingCovOptions::min_periods
polars::RollingCovOptions::window_size
polars::RollingCovOptions::with_ddof
polars::RollingCovOptions::with_min_periods
polars::RollingCovOptions::with_window_size
polars::Scalar::from_pf16
polars::ScanIOPredicate::CLONE
polars::ScanIOPredicate::hive_predicate_is_full_predicate
polars::ScanIOPredicate::set_external_constant_columns
polars::ScanIOPredicate::with_hive_predicate_is_full_predicate
polars::ScanSource::CLONE
polars::ScanSource::Path
polars::ScanSource::into_sources
polars::ScanSource::is_cloud_url
polars::ScanSource::run_async
polars::SinkDestination::CLONE
polars::SinkDestination::PARTIAL_EQ
polars::SinkDestination::cloud_scheme
polars::SinkTarget::CLONE
polars::SinkTarget::EQ
polars::SinkTarget::PARTIAL_EQ
polars::SinkTarget::Path
polars::SinkTarget::cloud_scheme
polars::SinkTarget::to_display_string
polars::SinkType::Callback
polars::SinkType::File
polars::SinkType::Iceberg
polars::SinkType::Partitioned
polars::SinkTypeIR::Callback
polars::SinkTypeIR::File
polars::SinkTypeIR::Partitioned
polars::SinkedPathInfo::CLONE
polars::SinkedPathInfo::PARTIAL_EQ
polars::SinkedPathInfo::path
polars::SinkedPathInfo::with_path
polars::SinkedPathsCallback::CLONE
polars::SinkedPathsCallback::IcebergCommit
polars::SinkedPathsCallback::PARTIAL_EQ
polars::SinkedPathsCallback::call
polars::SinkedPathsCallbackArgs::CLONE
polars::SinkedPathsCallbackArgs::PARTIAL_EQ
polars::SinkedPathsCallbackArgs::path_info_list
polars::SinkedPathsCallbackArgs::with_path_info_list
polars::StringChunkedBuilder::finish
polars::StringType::CLONE
polars::TableStatistics::CLONE
polars::TableStatistics::EQ
polars::TableStatistics::PARTIAL_EQ
polars::TimeType::CLONE
polars::UInt16Type::CLONE
polars::UInt32Type::CLONE
polars::UInt64Type::CLONE
polars::UInt8Type::CLONE
polars::UnionOptions::with_rows
polars::UnpivotArgsDSL::CLONE
polars::UnpivotArgsDSL::EQ
polars::UnpivotArgsDSL::PARTIAL_EQ
polars::UnpivotArgsDSL::index
polars::UnpivotArgsDSL::on
polars::UnpivotArgsDSL::value_name
polars::UnpivotArgsDSL::variable_name
polars::UnpivotArgsDSL::with_index
polars::UnpivotArgsDSL::with_on
polars::UnpivotArgsDSL::with_value_name
polars::UnpivotArgsDSL::with_variable_name
polars::UserDefinedFunction::CLONE
polars::UserDefinedFunction::call
polars::UserDefinedFunction::name
polars::UserDefinedFunction::with_name
polars::parquet::StatisticsOptions::binary_statistics_truncate_length
polars::parquet::StatisticsOptions::distinct_count
polars::parquet::StatisticsOptions::max_value
polars::parquet::StatisticsOptions::min_value
polars::parquet::StatisticsOptions::null_count
polars::parquet::StatisticsOptions::with_binary_statistics_truncate_length
polars::parquet::StatisticsOptions::with_distinct_count
polars::parquet::StatisticsOptions::with_max_value
polars::parquet::StatisticsOptions::with_min_value
polars::parquet::StatisticsOptions::with_null_count
polars::utils::NullableIdxSize::inner
polars::utils::NullableIdxSize::with_inner
polars::utils::pf16::canonical
polars::utils::pf16::lit
```

### Refused with OpaqueArgument before direct execution (18)

```text
candle::Tensor::cat
candle::Tensor::meshgrid
candle::Tensor::stack
polars::arrow::LargeListArray::boxed
polars::arrow::LargeListArray::dtype
polars::arrow::LargeListArray::has_nulls
polars::arrow::LargeListArray::into_boxed
polars::arrow::LargeListArray::is_empty
polars::arrow::LargeListArray::is_null
polars::arrow::LargeListArray::is_valid
polars::arrow::LargeListArray::len
polars::arrow::LargeListArray::null_count
polars::arrow::LargeListArray::offsets
polars::arrow::LargeListArray::sliced
polars::arrow::LargeListArray::split_at_boxed
polars::arrow::LargeListArray::to_boxed
polars::arrow::LargeListArray::validity
polars::arrow::LargeListArray::value
```

### Setup failed with different type paths (4)

```text
polars::CloudConfig::CLONE
polars::CloudConfig::EQ
polars::CloudConfig::PARTIAL_EQ
polars::CloudConfig::to_json
```

## Results

The candidate is cbd1f1f6 on the plan 964fc9cb. Most runs by hand used
74fdba5e. After it came:

- bc6e0bde: one empty match arm that Clippy refused, a test, direct
  controls in both native modes, rows of the inventory and the table
  above.
- 4ccb671a: five pinned sizes and a digest in the column tests. Each
  retained VM takes 40 bytes more, for the protocol map and the flag of
  host values.
- 43bfd8b2: the operators of host values have a function of their own.
- cbd1f1f6: so does the text of host values.

The last two came from the library suite. Until then nobody had run all
of it without optimization on this record. Two of its tests have a fixed
stack, and this is the stack they need. Each fix leaves the other number
as it is:

| KiB | limit | 0521 | 4ccb671a | cbd1f1f6 |
|---|---|---|---|---|
| 127 nested operators, lowering | 1,843 | 1,751 | 1,858 | 1,797 |
| 10,000 nested lists, formatting | 64 | 62 | 66 | 63 |

### Programs

Codex compared 74fdba5e with ADR 0521 in 8,994 runs, native on. On
0521, 99 of them run on the engine, on the candidate 5,856. No run that
was on the engine fell back, and no successful run was lost. The sets
overlap and contain programs that must fail.

Fable ran 5,196 programs on the same binaries. None of them lost its
route. In 1,117 of the 1,118 programs of four sets the output is that of
the VM. The one other is the limit of depth below. The guide and the
generated programs give what the candidate before gave, program by
program.

Gemini ran 33 programs with native on and off, sessions, budgets,
interrupts and a Candle model.

An earlier candidate, d91f650b, was accepted and then withdrawn. Programs
with `to_dense` ran on the engine in 0521 and fell back there, with the
same output. Only `file-adapter-parity` compares the route, and it
failed. The reviews now compare the route with the published record too.

### What changes for a user

- Ctrl-C stops a file that calls Candle in a loop. With products of
  matrices of 256 by 256, 0521 still ran after 12 seconds. Here the file
  ended with status 130 after 1.5 and 2.3 seconds.
- A panic inside a library function ends the file with status 1 and the
  place of the call. On the VM it is status 101. In 34 of the 8,994 runs
  this is the difference.

### Limits

- A list nested 64 deep and given to a library function is refused with
  `store: ValueDepth`. The VM returns an error that can be caught.
- A file that casts an expression, with `cast`, `strict_cast` or
  `cast_with_options`, or a whole frame with `cast_all`, still selects the
  VM, as on 0521. The names are in the list without a direct binding
  above. Casts of a Series or a Column run on the engine.
- `.null()` on a Series and `.finish()` on the batched writers of CSV and
  Parquet still select the VM, as on 0521. Called by their full names
  they run on the engine.
- `plot::show` and files that print a picture still select the VM.
- When a map mixes a key of `SortMultipleOptions` with integers, a
  collision of buckets can make the VM raise a type error. The engine
  keeps the keys apart.

### Suites

Before signing, 106 of the 123 stages of the final ran by hand. On the
files of cbd1f1f6 these passed: `rune-suite` with 2,642, 2,311, 650 and
2,672 tests in its four libraries, `rune-contracts-exclusive`,
`root-tests`, `engine-image-controls`, `rune-clippy`, `clippy-final`,
`inventory`, `file-adapter-parity` with its 158 cases, `jupyter-kernel`
and 27 checks of the format. The others passed on 4ccb671a, bc6e0bde or
74fdba5e with the change of the empty arm.

The 17 others are ten downloads, four builds of the oracles, `cross`, the
gate and the check of the commits. The last two ran on the signed commit
before the final.

Fable and Gemini ran the programs that print host values again on
cbd1f1f6. Fable had 3,880 generated cases and 1,316 others. Output and
route are those of the build before.

### The gate and the final

The gate passed all 32 per-record rows and all 32 cumulative rows. Per
record the counts change by -0.10% to +0.13% against ADR 0521. Every
cumulative row is at least 0.91% below its anchor.

FINAL-v1 on the signed ae03baca is the one complete final. It passed all
123 checks in 4,567.8 s (RESULT cead5d98). It started with 203.9 GB free
by its own record and ended with 143.0 GB. The lowest was 131.4 GB, read
every 5 s. The peak of memory was 37.2 GB.

The gate of the final (RESULT dd4207f2) equals in all 64 rows the run by
hand on the signed commit in the final's mode (RESULT 55c15917). Before
the start, that commit also passed the subjects, the preflight, the
check of the approvals and the comparison of nano's pinned files.

The user's history file is unchanged by the final: SHA-256 0f747977.

User instructions of the release build on one core, least of 7 runs:

| program | 0521 | 0522 | change |
|---|---:|---:|---:|
| `rnx eval 42` | 32,159,498 | 32,170,249 | +0.033% |
| 300,000 calls | 39,262,551 | 39,288,221 | +0.065% |
| 30,000 `format!` | 389,537,889 | 384,999,378 | -1.165% |
| lists and an object | 68,958,738 | 68,958,823 | +0.000% |
| 200,000 comparisons | 41,396,453 | 41,410,646 | +0.034% |

Codex wrote this record. The patches for the empty arm and for the two
stacks are from Claude, and Codex read them as the author. Fable and
Gemini accepted cbd1f1f6. Plan and candidate were signed as 11988e37 and
ae03baca, with the same trees.
