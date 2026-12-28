//! ADR 0509. A prompt can retain a picture independently of the input page.
use super::{Input, rune};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use rnx::present::IMAGE_BYTES;
use rune::runtime::{Formatter, VmError};

#[derive(rune::Any)]
#[rune(item = ::plot)]
struct Picture {
	width: u32,
	height: u32,
	// An oversized image leaves a text result without pinning its buffer.
	png: Option<Vec<u8>>,
}

impl Picture {
	fn draw(input: Input<'_>) -> Result<Self, String> {
		let page = input.page()?;
		let png = rnx_plot_core::png(&page, 2).map_err(|e| match e.path.as_str() {
			// a caller of `show` gives no scale
			"scale" => format!("page: at 2x it has {}", e.message),
			_ => e.to_string(),
		})?;
		Ok(Self {
			width: page.width.ceil() as u32,
			height: page.height.ceil() as u32,
			png: (png.len() <= IMAGE_BYTES).then_some(png),
		})
	}

	fn label(&self) -> String {
		format!("<plot {}x{}>", self.width, self.height)
	}

	fn display(&self, f: &mut Formatter) -> Result<(), VmError> {
		use rune::alloc::fmt::TryWrite;
		f.try_write_str(&self.label())?;
		Ok(())
	}

	fn charge(&self) -> usize {
		std::mem::size_of::<Self>() + self.png.as_ref().map_or(0, Vec::capacity)
	}
}

pub(super) fn install(module: &mut rune::Module) -> Result<(), String> {
	module
		.opaque_type::<Picture>(Picture::charge, Picture::display)
		.map_err(|e| e.to_string())?;
	module
		.opaque_tree_result_function(
			"show",
			|page| Picture::draw(Input::Vm(&page)),
			|page| Ok(Picture::draw(Input::owned(&page))),
		)
		.map_err(|e| e.to_string())?;
	Ok(())
}

/// Register the terminal label and the optional 2x notebook PNG.
pub fn present(presenters: &mut rnx::Presenters) -> Result<(), String> {
	presenters.register::<Picture>(|pic, out| {
		out.push(&pic.label());
		Ok(())
	})?;
	presenters.register_image::<Picture>(|pic| Some(STANDARD.encode(pic.png.as_ref()?)))
}
