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

/// Register the opt-in plot namespace and its help entries.
pub fn build(module: &mut Module) -> Result<Vec<(String, &'static str)>, String> {
	picture::install(module)?;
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
	Ok(vec![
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
	])
}
