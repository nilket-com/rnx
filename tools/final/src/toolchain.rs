//! Stable Rust selectors for the controller checkout and compared revisions.
use anyhow::{Context as _, Result, ensure};
use std::path::Path;
use std::sync::LazyLock;

#[derive(serde::Deserialize)]
struct ToolchainFile {
	toolchain: Toolchain,
}

#[derive(serde::Deserialize)]
struct Toolchain {
	channel: String,
}

fn parse(text: &str) -> Result<String> {
	let channel = toml::from_str::<ToolchainFile>(text)?.toolchain.channel;
	let parts: Vec<_> = channel.split('.').collect();
	ensure!(
		parts.len() == 3
			&& parts
				.iter()
				.all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit())),
		"expected an exact stable Rust channel, got {channel:?}"
	);
	Ok(channel)
}

static CHANNEL: LazyLock<String> = LazyLock::new(|| {
	parse(include_str!("../../../rust-toolchain.toml")).expect("the controller's Rust pin")
});
static ARGUMENT: LazyLock<String> = LazyLock::new(|| format!("+{}", stable_toolchain()));

pub fn stable_toolchain() -> &'static str {
	&CHANNEL
}

pub fn cargo_arg() -> &'static str {
	&ARGUMENT
}

/// Stable comparison commands follow each checkout's pin. Dated nightly
/// commands keep the toolchain declared by the recipe.
pub(crate) fn uses_checkout_pin(command: &[String]) -> bool {
	crate::scheduler::toolchain(command) == Some(stable_toolchain())
}

pub(crate) const NO_STD_LINT: &str = "lint-package-no-std";

#[derive(serde::Deserialize)]
pub(crate) struct NightlyLint {
	pub writer: String,
	pub runner: String,
}

/// Both compared roles use the same dated nightly, independent of the two
/// checkouts' stable pins. Static preflight validates this routing file.
pub(crate) fn nightly_lint(root: &Path) -> Result<NightlyLint> {
	let path = root.join("tools/final/lint-package-no-std.json");
	serde_json::from_slice(&std::fs::read(&path)?)
		.with_context(|| format!("read {}", path.display()))
}

pub fn at(root: &Path) -> Result<String> {
	let path = root.join("rust-toolchain.toml");
	parse(&std::fs::read_to_string(&path)?).with_context(|| format!("read {}", path.display()))
}

pub fn at_revision(root: &Path, revision: &str) -> Result<String> {
	let output = crate::child::git_command()
		.args(["show", &format!("{revision}:rust-toolchain.toml")])
		.current_dir(root)
		.output()?;
	ensure!(
		output.status.success(),
		"read Rust pin from {revision}: {}",
		String::from_utf8_lossy(&output.stderr)
	);
	parse(std::str::from_utf8(&output.stdout)?).with_context(|| format!("Rust pin at {revision}"))
}

pub(crate) fn comparison(
	root: &Path,
	baseline: &str,
	candidate: &str,
	source_only: bool,
) -> Result<(String, String)> {
	let candidate = at_revision(root, candidate)?;
	let baseline = if source_only {
		candidate.clone()
	} else {
		at_revision(root, baseline)?
	};
	Ok((baseline, candidate))
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::fs;

	#[test]
	fn a_source_only_override_cannot_change_the_anchor_or_historical_pin() -> Result<()> {
		let root = std::env::temp_dir().join(crate::receipt::invocation_id());
		fs::create_dir(&root)?;
		let result = (|| -> Result<()> {
			let git = |args: &[&str]| -> Result<String> {
				let output = crate::child::git_command()
					.current_dir(&root)
					.args([
						"-c",
						"user.name=toolchain control",
						"-c",
						"user.email=control@example.invalid",
					])
					.args(args)
					.output()?;
				ensure!(
					output.status.success(),
					"{}",
					String::from_utf8_lossy(&output.stderr)
				);
				Ok(String::from_utf8(output.stdout)?.trim().to_owned())
			};
			let commit = |minor| -> Result<String> {
				fs::write(
					root.join("rust-toolchain.toml"),
					format!("[toolchain]\nchannel = \"1.{minor}.0\"\n"),
				)?;
				git(&["add", "rust-toolchain.toml"])?;
				git(&["commit", "-q", "--no-gpg-sign", "-m", "pin"])?;
				git(&["rev-parse", "HEAD"])
			};
			git(&["init", "-q"])?;
			let anchor = commit(81)?;
			let base = commit(82)?;
			let changed_base = commit(83)?;
			let candidate = commit(84)?;
			let changed_candidate = commit(85)?;
			let (baseline_pin, candidate_pin) = comparison(&root, &base, &candidate, false)?;
			assert_eq!(
				comparison(&root, &changed_base, &candidate, false)?,
				(at_revision(&root, &changed_base)?, candidate_pin.clone())
			);
			assert_eq!(
				comparison(&root, &base, &changed_candidate, false)?,
				(
					baseline_pin.clone(),
					at_revision(&root, &changed_candidate)?
				)
			);
			assert_eq!(
				comparison(&root, &base, &candidate, true)?,
				(candidate_pin.clone(), candidate_pin)
			);
			assert_eq!(at_revision(&root, &base)?, baseline_pin);
			assert_eq!(at_revision(&root, &anchor)?, format!("1.{}.0", 81));
			Ok(())
		})();
		fs::remove_dir_all(root)?;
		result
	}
}
