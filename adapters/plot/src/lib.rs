//! ADR 0508. The same page reader and renderers serve both Rune engines.
mod input;
mod picture;
pub use picture::present;

use input::Input;
use rnx::rune::{
	self, Module, Value,
	host::{HostType, OutputCertificate, OutputShape, OwnedTreeInput},
	runtime::{Bytes, VmError},
};
use rnx_plot_core as core;

fn svg(input: Input<'_>) -> Result<String, String> {
	core::svg(&input.page()?).map_err(|e| e.to_string())
}

fn png(input: Input<'_>, scale: &str) -> Result<Bytes, String> {
	let scale = core::parse_scale(scale).map_err(|e| e.to_string())?;
	let bytes = core::png(&input.page()?, scale).map_err(|e| e.to_string())?;
	Bytes::try_from(bytes).map_err(|e| e.to_string())
}

// The byte producer returns the same Result as the VM handler, wrapped in
// the execution bridge's certified value representation.
const PNG_RESULT: OutputCertificate = OutputCertificate {
	nodes: &[
		OutputShape::Result(1, 2),
		OutputShape::Bytes,
		OutputShape::Scalar(HostType::String),
	],
	root: 0,
};

fn png_owned(page: OwnedTreeInput, scale: &str) -> Result<Result<Value, String>, VmError> {
	Ok(match png(Input::owned(&page), scale) {
		Ok(bytes) => Ok(rune::to_value(bytes)?),
		Err(message) => Err(message),
	})
}

/// The modules in Rune, `plot::chart` and `plot::page`. A script can also have
/// a copy of a file beside it and declare that.
const SCRIPTS: [(&str, &str); 2] = [
	("chart", include_str!("../rune/chart.rn")),
	("page", include_str!("../rune/page.rn")),
];

/// The public functions of a module in Rune, each with its call as its help.
fn calls(name: &str, source: &'static str) -> impl Iterator<Item = (String, &'static str)> {
	source.lines().filter_map(move |line| {
		let call = line.strip_prefix("pub fn ")?.strip_suffix(" {")?;
		let function = call.split('(').next()?;
		Some((format!("plot::{name}::{function}"), call))
	})
}

/// Register the opt-in plot namespace and its help entries.
pub fn build(module: &mut Module) -> Result<Vec<(String, &'static str)>, String> {
	picture::install(module)?;
	for (name, source) in SCRIPTS {
		module.script(name, source).map_err(|e| e.to_string())?;
	}
	module
		.host_function_binary_trees(
			"text_width",
			|text: &str, font: Value, size: Value| Input::Vm(&font).measure(text, Input::Vm(&size)),
			|text: &str, font: OwnedTreeInput, size: OwnedTreeInput| {
				Input::owned(&font).measure(text, Input::owned(&size))
			},
			None,
		)
		.map_err(|e| e.to_string())?;
	module
		.host_function_binary_tree(
			"svg",
			|page: Value| svg(Input::Vm(&page)),
			|page: OwnedTreeInput| svg(Input::owned(&page)),
		)
		.map_err(|e| e.to_string())?;
	module
		.host_function_producer_trees(
			"png",
			|page: Value, scale: &str| png(Input::Vm(&page), scale),
			png_owned,
			PNG_RESULT,
		)
		.map_err(|e| e.to_string())?;
	let mut help = vec![
		(
			"plot::show".into(),
			"show(page) -> Result<Picture>: display a 2x PNG as a notebook result",
		),
		(
			"plot::text_width".into(),
			"text_width(text, font, size) -> Result<f64>: width in page units for a bundled face name or font object",
		),
		(
			"plot::svg".into(),
			"svg(page) -> Result<String>: draw a page of shapes, text and charts as SVG",
		),
		(
			"plot::png".into(),
			"png(page, scale) -> Result<Bytes>: draw a PNG at a scale such as \"2x\" (files or the legacy REPL)",
		),
	];
	for (name, source) in SCRIPTS {
		help.extend(calls(name, source));
	}
	Ok(help)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn help_has_each_public_function_of_the_modules() {
		for (name, source) in SCRIPTS {
			let calls: Vec<_> = calls(name, source).collect();
			assert_eq!(calls.len(), source.matches("pub fn ").count(), "{name}");
		}
		let line = ("plot::chart::line".to_owned(), "line(x, y)");
		assert!(calls("chart", SCRIPTS[0].1).any(|call| call == line));
	}
}

#[test]
fn host_registry_covers_plot() {
	rnx::host_registry::check(rnx::Extensions::none().with("plot", build), &["plot"], &[]);
}
