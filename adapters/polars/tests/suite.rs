//! Consolidated integration test suite for `rnx-polars`.

mod isolated;
#[path = "../../../tests/harness/owned_scratch.rs"]
mod owned_scratch;

#[path = "arg_extrema.rs"]
mod arg_extrema;
#[path = "array_snapshots.rs"]
mod array_snapshots;
#[path = "arrow_values.rs"]
mod arrow_values;
#[path = "bitmap_inputs.rs"]
mod bitmap_inputs;
#[path = "borrowed_slices.rs"]
mod borrowed_slices;
#[path = "callbacks.rs"]
mod callbacks;
#[path = "checked_readback.rs"]
mod checked_readback;
#[path = "chunk_lengths.rs"]
mod chunk_lengths;
#[path = "chunk_snapshots.rs"]
mod chunk_snapshots;
#[path = "clone_contract.rs"]
mod clone_contract;
#[path = "collect_dtypes.rs"]
mod collect_dtypes;
#[path = "column_reuse.rs"]
mod column_reuse;
#[path = "concrete_arrays.rs"]
mod concrete_arrays;
#[path = "cow_returns.rs"]
mod cow_returns;
#[path = "dense.rs"]
mod dense;
#[path = "dense_alloc.rs"]
mod dense_alloc;
#[path = "float_bounds.rs"]
mod float_bounds;
#[cfg(all(feature = "generated", feature = "test-support"))]
#[path = "generated.rs"]
mod generated;
#[path = "generic_impls.rs"]
mod generic_impls;
#[path = "generic_inputs.rs"]
mod generic_inputs;
#[path = "generic_methods.rs"]
mod generic_methods;
#[path = "group_by.rs"]
mod group_by;
#[path = "hash_tokens.rs"]
mod hash_tokens;
#[path = "in_memory_io.rs"]
mod in_memory_io;
#[path = "index_bounds.rs"]
mod index_bounds;
#[path = "indexed_chunk_snapshots.rs"]
mod indexed_chunk_snapshots;
#[path = "iter_snapshots.rs"]
mod iter_snapshots;
#[path = "json_boundary.rs"]
mod json_boundary;
#[path = "layout_snapshots.rs"]
mod layout_snapshots;
#[path = "lhs_div_rem.rs"]
mod lhs_div_rem;
#[path = "lhs_sub.rs"]
mod lhs_sub;
#[path = "limit_locks.rs"]
mod limit_locks;
#[path = "loading.rs"]
mod loading;
#[path = "move_semantics.rs"]
mod move_semantics;
#[path = "narrow_dtypes.rs"]
mod narrow_dtypes;
#[path = "null_aware.rs"]
mod null_aware;
#[path = "opaque_session.rs"]
mod opaque_session;
#[path = "oracle_fixtures.rs"]
mod oracle_fixtures;
#[path = "owned_iter_snapshots.rs"]
mod owned_iter_snapshots;
#[path = "peaks.rs"]
mod peaks;
#[cfg(feature = "test-support")]
#[path = "presentation.rs"]
mod presentation;
#[path = "preview_alloc.rs"]
mod preview_alloc;
#[path = "protocols.rs"]
mod protocols;
#[cfg(all(feature = "generated", feature = "test-support"))]
#[path = "regcost.rs"]
mod regcost;
#[cfg(all(feature = "generated", feature = "test-support"))]
#[path = "routing.rs"]
mod routing;
#[path = "scalar_chunk_snapshots.rs"]
mod scalar_chunk_snapshots;
#[path = "schema_and_cast.rs"]
mod schema_and_cast;
#[path = "sized_slices.rs"]
mod sized_slices;
#[path = "trait_arguments.rs"]
mod trait_arguments;
#[path = "trait_dispatch.rs"]
mod trait_dispatch;
#[path = "validity_bitmaps.rs"]
mod validity_bitmaps;
#[path = "view_snapshots.rs"]
mod view_snapshots;
#[path = "wide_shim.rs"]
mod wide_shim;
