//! Consolidated integration test suite for `rnx-candle`.

mod isolated;
#[path = "../../../tests/harness/owned_scratch.rs"]
mod owned_scratch;

#[path = "alloc.rs"]
mod alloc;
#[path = "composition_alloc.rs"]
mod composition_alloc;
#[path = "composition_script.rs"]
mod composition_script;
#[path = "count_alloc.rs"]
mod count_alloc;
#[path = "cross_encoder_alloc.rs"]
mod cross_encoder_alloc;
#[path = "cross_encoder_model.rs"]
mod cross_encoder_model;
#[path = "display_alloc.rs"]
mod display_alloc;
#[path = "generate_alloc.rs"]
mod generate_alloc;
#[path = "generate_cleanup.rs"]
mod generate_cleanup;
#[path = "generate_model.rs"]
mod generate_model;
#[path = "interchange.rs"]
mod interchange;
#[path = "interchange_alloc.rs"]
mod interchange_alloc;
#[path = "isolation_audit.rs"]
mod isolation_audit;
#[path = "nli_alloc.rs"]
mod nli_alloc;
#[path = "nli_model.rs"]
mod nli_model;
#[path = "signal.rs"]
mod signal;
#[path = "signal_alloc.rs"]
mod signal_alloc;
#[path = "tensor_alloc.rs"]
mod tensor_alloc;
#[path = "tensor_script.rs"]
mod tensor_script;
