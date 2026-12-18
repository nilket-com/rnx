//! Internal management implementation; the runner is not a dependency.
mod artifact;
mod assembly;
mod cache_entry;
mod cache_identity;
mod cache_storage;
mod catalog;
mod commands;
mod dep_wire;
mod fingerprint;
mod generate;
mod git_inventory;
mod graph;
mod handshake;
mod input;
mod inventory;
mod maintenance;
mod manifest;
mod maps;
mod new_identity;
mod project_files;
mod runtime_install;
mod schemas;
mod wire;
mod workflow;

mod entry;
pub use entry::{Coordinates, dispatch, dispatch_builtin, is_builtin_runner, mark_builtin_runner};
#[cfg(all(test, target_os = "linux"))]
mod fork_hold;
#[cfg(test)]
mod tests;
pub fn failure_status() -> i32 {
	if commands::interrupted() {
		commands::signal_status()
	} else {
		1
	}
}
