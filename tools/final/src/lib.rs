//! rnx's final: selection, concurrent stages under one budget, receipts,
//! release and revalidation.
pub mod approval_origin;
#[path = "../../../ci/execute_guard/src/module_paths.rs"]
pub mod module_paths;
pub mod recipe_anchor;
pub mod runtime_anchor;
mod strix_anchor;

pub mod bootstrap;
pub mod build_targets;
mod capture_content;
pub mod catalog;
pub mod checkpoint;
pub mod child;
pub mod clean;
pub mod cli;
pub mod compare;
pub mod compare_oracle;
pub mod compare_route;
pub mod contracts;
pub mod controller;
pub mod corpus;
pub mod cross;
pub mod evidence;
pub mod export;
pub mod failure;
pub mod file_adapter_parity;
pub mod fixed_route;
mod fixed_route_images;
pub mod fixed_route_stage;
mod gate_inputs;
pub mod guardian;
mod host_contract;
pub mod jobs;
mod legacy_file_oracle;
#[path = "../../../rune/tools/xtask/src/native_shadow.rs"]
mod native_shadow;
pub mod outputs;
pub mod owned;
pub mod producer;
pub mod pyjson;
pub mod pylist;
pub mod receipt;
pub mod routes;
pub mod rune_suite;
pub mod schedule;
pub mod scheduler;
pub mod selection;
pub mod stage;
pub mod suite_compare;
pub mod toolchain;
pub mod two_phase;
pub mod types;

mod space;
mod storage;
mod storage_counters;
#[cfg(test)]
#[path = "../tests/common/witness.rs"]
mod witness;
