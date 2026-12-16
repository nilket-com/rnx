//! Test-only command boundary for the frozen export controls.
use anyhow::Result;
use std::path::Path;
fn main() -> Result<()> {
	let args = std::env::args().skip(1).collect::<Vec<_>>();
	let code = match args.as_slice() {
		[action, repo, id, out] if action == "cold" || action == "verify" => {
			rnx_final::export::exercise(action, Path::new(repo), id, Path::new(out))?
		}
		[op, dir, rest @ ..] => rnx_final::export::fixture(op, Path::new(dir), rest)?,
		_ => anyhow::bail!("expected exercise arguments"),
	};
	std::process::exit(code);
}
