//! Build-time refusal metadata from the same adapter installations that the
//! package selects. The independently built stock oracle compares the full
//! joined table (active and inactive) in the adapter integration controls.
use rnx::rune::{Context, Module, execution::domain::file::Installer};
use std::io::{self, Write};

fn header(out: impl Write) -> Result<(), Box<dyn std::error::Error>> {
	let mut context = Context::with_default_modules()?;
	let mut installer = Installer::new(&mut context);
	installer.install(rnx::interchange::module()?)?;
	let mut polars = Module::with_crate("polars")?;
	rnx_polars::build(&mut polars)?;
	installer.install(polars)?;
	let mut candle = Module::with_crate("candle")?;
	rnx_candle::build(&mut candle)?;
	installer.install(candle)?;
	let files = installer.finish().map_err(|e| format!("{e:?}"))?;
	let rows = files.inventory(&context).map_err(|e| format!("{e:?}"))?;
	write_header(rows.iter().map(String::as_str), out)
}

fn write_header<'a>(
	rows: impl IntoIterator<Item = &'a str>,
	mut out: impl Write,
) -> Result<(), Box<dyn std::error::Error>> {
	for row in rows {
		let fields: Vec<_> = row.split('\t').collect();
		let [path, shape, receiver, argument, output, error] = fields[..] else {
			return Err("invalid installed file declaration".into());
		};
		let descriptor = match (shape, receiver, argument, output, error) {
			// The direct producer has no installed operation yet.
			("direct-shape", "", "", "::candle::Tensor", "")
				if matches!(path, "::candle::Tensor::zeros" | "::candle::Tensor::ones") =>
			{
				(16, 0, 0)
			}
			// The installed unary table only contains the image-provider family.
			("unary", "::candle::Tensor", "", "::candle::Tensor", "")
				if matches!(
					path,
					"::candle::Tensor::zeros_like" | "::candle::Tensor::ones_like"
				) =>
			{
				(16, 0, 0)
			}
			// Only with_order_descending has an installed builder operation.
			(
				"bool-builder",
				"::polars::SortMultipleOptions",
				"",
				"::polars::SortMultipleOptions",
				"",
			) if matches!(
				path,
				"::polars::SortMultipleOptions::with_maintain_order"
					| "::polars::SortMultipleOptions::with_multithreaded"
					| "::polars::SortMultipleOptions::with_nulls_last"
			) =>
			{
				(16, 0, 0)
			}
			("resolution", "", "", "", "") => (16, 0, 0),
			("session-factory", "", "", "::polars::DataFrame", "") => (14, 0, 1),
			("session-result", "::polars::DataFrame", "", "", "::polars::Error") => (15, 1, 0),
			("session-error-text", "::polars::Error", "", "", "") => (17, 5, 0),
			(
				"csv" | "panic-csv" | "columns" | "convert" | "load" | "forward" | "native-pair"
				| "file-factory" | "bool-builder" | "unary" | "named-producer" | "integer" | "pair"
				| "triple" | "text" | "names" | "display",
				..,
			) => continue,
			_ => return Err(format!("unsupported file declaration: {row}").into()),
		};
		let path = path.strip_prefix("::").ok_or("invalid adapter path")?;
		if !path.split("::").all(|part| {
			!part.is_empty() && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
		}) {
			return Err(format!("invalid adapter symbol {path:?}").into());
		}
		let (shape, receiver, output) = descriptor;
		writeln!(out, "REFUSAL(\"{path}\",{shape},{receiver},0,{output}),")?;
	}
	out.flush()?;
	Ok(())
}

/// Build helper linked to this exact archive; errors abort package assembly.
#[unsafe(no_mangle)]
pub extern "C" fn rnx_write_file_registration() -> i32 {
	match std::panic::catch_unwind(|| header(io::BufWriter::new(io::stdout().lock()))) {
		Ok(Ok(())) => 0,
		Ok(Err(e)) => {
			eprintln!("adapter registration: {e}");
			1
		}
		Err(_) => 1,
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn registration_emits_refusals_and_skips_enrolled_functions() {
		let mut bytes = Vec::new();
		write_header(
			[
				"::candle::Tensor::zeros\tdirect-shape\t\t\t::candle::Tensor\t",
				"::polars::example\tresolution\t\t\t\t",
				"::candle::Tensor::sqr\tunary\t::candle::Tensor\t\t::candle::Tensor\t",
			],
			&mut bytes,
		)
		.unwrap();
		assert_eq!(bytes, b"REFUSAL(\"candle::Tensor::zeros\",16,0,0,0),\nREFUSAL(\"polars::example\",16,0,0,0),\n");
	}

	#[test]
	fn direct_producers_remain_individual_installed_refusals() {
		let mut rows = Vec::new();
		header(&mut rows).unwrap();
		let rows = std::str::from_utf8(&rows).unwrap();
		assert!(!rows.contains("polars::SortMultipleOptions::with_order_descending\""));
		for name in [
			"candle::Tensor::zeros",
			"candle::Tensor::ones",
			"candle::Tensor::zeros_like",
			"candle::Tensor::ones_like",
			"polars::SortMultipleOptions::with_maintain_order",
			"polars::SortMultipleOptions::with_multithreaded",
			"polars::SortMultipleOptions::with_nulls_last",
		] {
			let path = format!("\"{name}\"");
			let expected = format!("REFUSAL({path},16,0,0,0),");
			let mut matching = rows.lines().filter(|r| r.contains(&path));
			assert_eq!(matching.next(), Some(expected.as_str()));
			assert_eq!(matching.next(), None);
		}
	}

	#[test]
	fn unsupported_shapes_and_invalid_refusal_names_fail() {
		for row in [
			"::candle::Tensor::other\tdirect-shape\t\t\t::candle::Tensor\t",
			"::bad\tunknown\t\t\t\t",
			"::bad-name\tresolution\t\t\t\t",
			"missing columns",
		] {
			assert!(write_header([row], Vec::new()).is_err(), "{row}");
		}
	}
}
