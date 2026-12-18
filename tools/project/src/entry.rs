//! Executable-specific routing, separate from the runner and persisted identity.
use std::{cell::Cell, ffi::OsString, path::Path};
#[derive(Clone, Copy)]
pub struct Coordinates {
	pub url: &'static str,
	pub revision: &'static str,
	pub state: &'static str,
	pub source_hint: &'static str,
}
thread_local! {static BUILTIN_COORDINATES:Cell<Option<Coordinates>>=const{Cell::new(None)};}
thread_local! {static BUILTIN_RUNNER: Cell<bool> = const { Cell::new(false) };}
/// Called only by the built-in CLI before entering the runner; no tool startup.
pub fn mark_builtin_runner() {
	BUILTIN_RUNNER.set(true);
}
pub fn is_builtin_runner() -> bool {
	BUILTIN_RUNNER.get()
}

pub(crate) fn coordinates() -> Option<Coordinates> {
	BUILTIN_COORDINATES.get()
}
pub(crate) fn builtin() -> bool {
	coordinates().is_some()
}
pub fn dispatch(args: Vec<OsString>) -> Result<(), String> {
	crate::workflow::cli(args)
}
pub fn dispatch_builtin(args: Vec<OsString>, coordinates: Coordinates) -> Result<(), String> {
	struct Restore(Option<Coordinates>);
	impl Drop for Restore {
		fn drop(&mut self) {
			BUILTIN_COORDINATES.set(self.0);
		}
	}
	let _restore = Restore(BUILTIN_COORDINATES.replace(Some(coordinates)));
	dispatch(args)
}
pub(crate) fn quote(path: &Path) -> Result<String, String> {
	let s = path.to_str().ok_or("command path is not Unicode")?;
	if s.contains('\0') {
		return Err("command path contains NUL".into());
	}
	Ok(format!("'{}'", s.replace('\'', "'\\''")))
}
pub(crate) fn project_prefix() -> Result<String, String> {
	let exe = std::env::current_exe().map_err(|e| e.to_string())?;
	Ok(format!(
		"{}{}",
		quote(&exe)?,
		if builtin() { " project" } else { "" }
	))
}
pub(crate) fn recovery_for_engine(
	manifest: &Path,
	engine: Option<crate::dep_wire::EngineChoice>,
) -> Result<String, String> {
	let suffix = engine
		.map(|e| format!(" {}", e.argument()))
		.unwrap_or_default();
	let prefix = project_prefix()?;
	let manifest = quote(manifest)?;
	Ok(format!(
		"{prefix} lock --manifest {manifest}\n{prefix} build --manifest {manifest}\n{prefix} session --manifest {manifest}{suffix}"
	))
}
impl Coordinates {
	pub(crate) fn override_help(self) -> String {
		let path = Path::new(self.source_hint);
		let usable = path.is_absolute() && crate::catalog::supported_runtime(path);
		let (p, label) = if usable {
			(
				path,
				"Build-time checkout suggestion (not selected automatically):",
			)
		} else {
			(
				Path::new("/absolute/path/to/rnx"),
				"Replace this placeholder with a supported rnx checkout:",
			)
		};
		format!(
			"{label}\nexport RNX_DEP_RUNTIME={}",
			quote(p).unwrap_or_default()
		)
	}
	pub(crate) fn acquisition_help(self, error: &str) -> String {
		if error.starts_with("Cargo Git acquisition failed:") {
			format!("\n{}", self.override_help())
		} else {
			String::new()
		}
	}
	pub(crate) fn notice(self) -> Result<String, String> {
		if !matches!(self.state, "acquired" | "unverified")
			|| self.revision.len() != 40
			|| !self.revision.bytes().all(|b| b.is_ascii_hexdigit())
			|| self.url.is_empty()
		{
			return Err(format!(
				"default runtime coordinates refused: {} {} ({}).\n{}",
				self.url,
				self.revision,
				self.state,
				self.override_help()
			));
		}
		Ok(format!(
			"Runtime: Git {} at {} ({})\nCargo/Rust, Git and native build tools are required.",
			self.url,
			self.revision,
			if self.state == "acquired" {
				"acquired; remote availability may change"
			} else {
				"not yet confirmed reachable"
			}
		))
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn recovery_session_preserves_engine_without_changing_build_commands() {
		let path = Path::new("/project with spaces/rnx.toml");
		let old = recovery_for_engine(path, None).unwrap();
		for engine in [
			crate::dep_wire::EngineChoice::Legacy,
			crate::dep_wire::EngineChoice::Execution,
		] {
			let new = recovery_for_engine(path, Some(engine)).unwrap();
			assert_eq!(new, format!("{old} {}", engine.argument()));
			assert_eq!(new.matches(engine.argument()).count(), 1);
		}
	}
	#[test]
	fn checkout_hint_is_only_for_acquisition_failure() {
		let c = Coordinates {
			url: "https://example.invalid/rnx",
			revision: "0123456789012345678901234567890123456789",
			state: "unverified",
			source_hint: "",
		};
		for error in [
			"unsupported Cargo configuration key patch in /cargo/config.toml",
			"startup probe failed",
			"build failed",
		] {
			assert!(c.acquisition_help(error).is_empty());
		}
		assert!(
			c.acquisition_help("Cargo Git acquisition failed: revision missing")
				.contains("export RNX_DEP_RUNTIME=")
		);
	}

	#[test]
	fn coordinates_gate_dirty_not_unverified_and_restore_frontend() {
		let clean = Coordinates {
			url: "https://github.com/nilket-com/rnx",
			revision: "1111111111111111111111111111111111111111",
			state: "unverified",
			source_hint: "/does/not/exist",
		};
		assert!(
			clean
				.notice()
				.unwrap()
				.contains("not yet confirmed reachable")
		);
		for state in ["dirty", "unknown"] {
			let c = Coordinates { state, ..clean };
			let e = c.notice().unwrap_err();
			assert!(e.contains("placeholder"));
			assert!(e.contains("export RNX_DEP_RUNTIME='/absolute/path/to/rnx'"));
		}
		assert!(!builtin());
		assert!(dispatch_builtin(vec!["not-a-command".into()], clean).is_err());
		assert!(!builtin());
	}
	#[test]
	fn command_prefix_quotes_the_executable_and_selects_only_the_project_group() {
		assert_eq!(quote(Path::new("/a b/o'ne")).unwrap(), "'/a b/o'\\''ne'");
		assert!(!project_prefix().unwrap().ends_with(" project"));
	}
}
