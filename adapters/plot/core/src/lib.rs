//! ADR 0508: a page of rectangles, lines, text and charts, drawn to
//! SVG and PNG.
//!
//! One page unit is one SVG user unit, and `scale` pixels in a PNG. The
//! origin is the top left corner. A text's `y` is its baseline. Both outputs
//! draw the same bundled glyph outlines, so no installed font is used.
mod calendar;
mod chart;
mod font;
mod layout;
mod raster;
mod scale;
mod stats;
mod svg;
#[cfg(test)]
mod sweep;

pub use chart::{
	Axis, Chart, Column, Each, Form, Kind, Legend, Mark, Middle, Part, Place, Reach, Rule, Scale,
	Shapes, Title, Values,
};
pub use font::{Face, Font, text_width};
pub use raster::{parse_scale, png};
pub use svg::svg;

/// At most this many items on a page.
pub const MAX_ITEMS: usize = 100_000;
/// At most this many bytes of text on a page, all items together.
pub const MAX_TEXT_BYTES: usize = 1 << 20;
/// A page side is at least this many page units. SVG numbers have four
/// decimals, so a much smaller side would be written as 0.
pub const MIN_SIDE: f64 = 1.0;
/// A page side is at most this many page units.
pub const MAX_SIDE: f64 = 20_000.0;
/// Every other length and coordinate lies within plus or minus this.
pub const MAX_COORDINATE: f64 = 1_000_000.0;
/// At most this many pixels in a PNG: 128 MiB while drawing.
pub const MAX_PIXELS: u64 = 1 << 25;
/// At most this many bytes of output, in either format.
pub const MAX_OUTPUT_BYTES: usize = 64 << 20;

/// At most this many fonts on a page.
pub const MAX_FONTS: usize = 16;
/// At most this many bytes in the fonts of a page.
pub const MAX_FONT_BYTES: usize = 32 << 20;

/// At most this many parts in a figure.
pub const MAX_PARTS: usize = 32;
/// At most this many columns on a page, all charts together.
pub const MAX_COLUMNS: usize = 1_000;
/// At most this many values in all columns of a page.
pub const MAX_CELLS: usize = 2_000_000;
/// At most this many bytes of strings in all columns of a page, names
/// included.
pub const MAX_DATA_BYTES: usize = 16 << 20;
/// At most this many shapes and line vertices in all charts and paths of a
/// page, with their ticks, labels and legends.
pub const MAX_SHAPES: usize = 1 << 20;
/// At most this many ticks on an axis.
pub const MAX_TICKS: usize = 1_000;
/// At most this many categories times series on a page.
pub const MAX_SLOTS: usize = 100_000;
/// At most this many columns in a radar or in parallel columns.
pub const MAX_ACROSS: usize = 12;
/// A chart has this many series colors, and at most this many series.
pub const MAX_SERIES: usize = 8;

/// What is wrong, and the field it is in, such as `items[3].width`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
	pub path: String,
	pub message: String,
}
impl Error {
	pub fn new(path: impl Into<String>, message: impl Into<String>) -> Self {
		Self {
			path: path.into(),
			message: message.into(),
		}
	}
}
impl std::fmt::Display for Error {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		if self.path.is_empty() {
			f.write_str(&self.message)
		} else {
			write!(f, "{}: {}", self.path, self.message)
		}
	}
}
impl std::error::Error for Error {}

/// An opaque color, written `#rrggbb`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color(pub [u8; 3]);
impl Color {
	pub fn parse(text: &str) -> Option<Self> {
		let hex = text.strip_prefix('#')?;
		if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
			return None;
		}
		let part = |i| u8::from_str_radix(&hex[i..i + 2], 16).ok();
		Some(Self([part(0)?, part(2)?, part(4)?]))
	}
}
impl std::fmt::Display for Color {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		let [r, g, b] = self.0;
		write!(f, "#{r:02x}{g:02x}{b:02x}")
	}
}

/// A stroke centered on its path.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
	pub color: Color,
	pub width: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
	pub x: f64,
	pub y: f64,
	pub width: f64,
	pub height: f64,
	/// Cut to half of the shorter side when drawn.
	pub radius: f64,
	pub fill: Option<Color>,
	pub stroke: Option<Stroke>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
	pub x1: f64,
	pub y1: f64,
	pub x2: f64,
	pub y2: f64,
	pub stroke: Stroke,
}

/// The part of a text that lies at its `x`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
	Start,
	Middle,
	End,
}
impl Anchor {
	pub fn parse(name: &str) -> Option<Self> {
		Some(match name {
			"start" => Self::Start,
			"middle" => Self::Middle,
			"end" => Self::End,
			_ => return None,
		})
	}
}

#[derive(Clone, Debug, PartialEq)]
pub struct Text {
	pub x: f64,
	pub y: f64,
	pub text: String,
	pub font: Face,
	pub size: f64,
	pub fill: Color,
	pub anchor: Anchor,
	/// Page units added after each letter but the last.
	pub track: f64,
}

/// Straight lines from point to point.
#[derive(Clone, Debug, PartialEq)]
pub struct Path {
	pub points: Vec<(f64, f64)>,
	/// Whether the last point is joined to the first. A fill always is.
	pub closed: bool,
	pub fill: Option<Color>,
	pub stroke: Option<Stroke>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Circle {
	pub x: f64,
	pub y: f64,
	pub radius: f64,
	pub fill: Option<Color>,
	pub stroke: Option<Stroke>,
}

/// A rectangle whose color changes along a line from `from` to `to`. Both are
/// fractions of its width and height, as in the bounding box units of SVG.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gradient {
	pub x: f64,
	pub y: f64,
	pub width: f64,
	pub height: f64,
	pub radius: f64,
	pub from: (f64, f64),
	pub to: (f64, f64),
	pub colors: [Color; 2],
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
	Rect(Rect),
	Line(Line),
	Text(Text),
	Path(Path),
	Circle(Circle),
	Gradient(Gradient),
	Chart(Box<Chart>),
	/// Any other item but a chart, with an opacity from 0 to 1. A fill and the
	/// stroke over it are both seen through.
	Faded(f64, Box<Item>),
}

/// Items are drawn in order over the background.
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
	pub width: f64,
	pub height: f64,
	pub background: Color,
	pub fonts: Vec<Font>,
	pub items: Vec<Item>,
}

fn coordinate(path: impl Fn() -> String, name: &str, value: f64) -> Result<(), Error> {
	let field = || format!("{}.{name}", path());
	if !value.is_finite() {
		return Err(Error::new(field(), "must be a finite number"));
	}
	if value.abs() > MAX_COORDINATE {
		return Err(Error::new(
			field(),
			format!("must be within plus or minus {MAX_COORDINATE}"),
		));
	}
	Ok(())
}
fn length(path: impl Fn() -> String, name: &str, value: f64) -> Result<(), Error> {
	coordinate(&path, name, value)?;
	if value < 0.0 {
		return Err(Error::new(
			format!("{}.{name}", path()),
			"must not be negative",
		));
	}
	Ok(())
}

impl Page {
	/// Every rule that does not depend on the output. Both renderers call it.
	/// A chart is checked further when it is laid out.
	pub fn check(&self) -> Result<(), Error> {
		self.budget().map(drop)
	}
	/// Check the page, and return what its charts may use.
	pub(crate) fn budget(&self) -> Result<layout::Budget, Error> {
		for (name, side) in [("width", self.width), ("height", self.height)] {
			if !(MIN_SIDE..=MAX_SIDE).contains(&side) {
				return Err(Error::new(
					name,
					format!("must be from {MIN_SIDE} to {MAX_SIDE}"),
				));
			}
		}
		if self.items.len() > MAX_ITEMS {
			return Err(Error::new(
				"items",
				format!("{} items, at most {MAX_ITEMS}", self.items.len()),
			));
		}
		self.check_fonts()?;
		let mut bytes = 0usize;
		let mut points = 0usize;
		let (mut columns, mut cells, mut data_bytes) = (0usize, 0usize, 0usize);
		for (i, item) in self.items.iter().enumerate() {
			let path = || format!("items[{i}]");
			let item = match item {
				Item::Faded(opacity, inner) => {
					let wrong = |e: &str| Err(Error::new(format!("items[{i}].opacity"), e));
					if !(0.0..=1.0).contains(opacity) {
						return wrong("must be from 0 to 1");
					}
					if matches!(**inner, Item::Chart(_) | Item::Faded(..)) {
						return wrong("this item has none");
					}
					inner
				}
				item => item,
			};
			match item {
				Item::Faded(..) => unreachable!("refused above"),
				Item::Path(p) => {
					points = points.saturating_add(p.points.len());
					if points > MAX_SHAPES {
						return Err(Error::new(
							format!("items[{i}].points"),
							format!("the page has more than {MAX_SHAPES} shapes and points"),
						));
					}
					for (n, (x, y)) in p.points.iter().enumerate() {
						let path = || format!("items[{i}].points[{n}]");
						coordinate(path, "x", *x)?;
						coordinate(path, "y", *y)?;
					}
					if let Some(s) = p.stroke {
						length(path, "stroke_width", s.width)?;
					}
				}
				Item::Circle(c) => {
					coordinate(path, "x", c.x)?;
					coordinate(path, "y", c.y)?;
					length(path, "radius", c.radius)?;
					if let Some(s) = c.stroke {
						length(path, "stroke_width", s.width)?;
					}
				}
				Item::Gradient(g) => {
					coordinate(path, "x", g.x)?;
					coordinate(path, "y", g.y)?;
					length(path, "width", g.width)?;
					length(path, "height", g.height)?;
					length(path, "radius", g.radius)?;
					for (name, (x, y)) in [("from", g.from), ("to", g.to)] {
						if !(0.0..=1.0).contains(&x) || !(0.0..=1.0).contains(&y) {
							return Err(Error::new(
								format!("items[{i}].{name}"),
								"must hold two fractions from 0 to 1",
							));
						}
					}
					// closer points are one point in the numbers of the outputs
					if (g.from.0 - g.to.0).hypot(g.from.1 - g.to.1) < 0.001 {
						return Err(Error::new(
							format!("items[{i}].to"),
							"must be at least 0.001 away from the start",
						));
					}
				}
				Item::Rect(r) => {
					coordinate(path, "x", r.x)?;
					coordinate(path, "y", r.y)?;
					length(path, "width", r.width)?;
					length(path, "height", r.height)?;
					length(path, "radius", r.radius)?;
					if let Some(s) = r.stroke {
						length(path, "stroke_width", s.width)?;
					}
				}
				Item::Line(l) => {
					coordinate(path, "x1", l.x1)?;
					coordinate(path, "y1", l.y1)?;
					coordinate(path, "x2", l.x2)?;
					coordinate(path, "y2", l.y2)?;
					length(path, "stroke_width", l.stroke.width)?;
				}
				Item::Text(t) => {
					coordinate(path, "x", t.x)?;
					coordinate(path, "y", t.y)?;
					length(path, "size", t.size)?;
					coordinate(path, "track", t.track)?;
					if let Face::Own(n) = t.font
						&& usize::from(n) >= self.fonts.len()
					{
						return Err(Error::new(format!("items[{i}].font"), "is not on the page"));
					}
					bytes = bytes.saturating_add(t.text.len());
					if bytes > MAX_TEXT_BYTES {
						return Err(Error::new(
							format!("items[{i}].text"),
							format!("the page has more than {MAX_TEXT_BYTES} bytes of text"),
						));
					}
				}
				Item::Chart(c) => {
					coordinate(path, "x", c.x)?;
					coordinate(path, "y", c.y)?;
					length(path, "width", c.width)?;
					length(path, "height", c.height)?;
					if c.figure.len() > MAX_PARTS {
						return Err(Error::new(
							format!("items[{i}].figure"),
							format!("{} parts, at most {MAX_PARTS}", c.figure.len()),
						));
					}
					for column in &c.data {
						columns += 1;
						cells = cells.saturating_add(column.values.len());
						data_bytes = data_bytes.saturating_add(column.name.len());
						if let Values::Strings(list) = &column.values {
							for text in list.iter().flatten() {
								data_bytes = data_bytes.saturating_add(text.len());
							}
						}
					}
					for (n, limit, what) in [
						(columns, MAX_COLUMNS, "columns"),
						(cells, MAX_CELLS, "values in columns"),
						(data_bytes, MAX_DATA_BYTES, "bytes of strings in columns"),
					] {
						if n > limit {
							return Err(Error::new(
								format!("items[{i}].data"),
								format!("the page has more than {limit} {what}"),
							));
						}
					}
				}
			}
		}
		Ok(layout::Budget::new(bytes, points))
	}
	fn check_fonts(&self) -> Result<(), Error> {
		if self.fonts.len() > MAX_FONTS {
			return Err(Error::new(
				"fonts",
				format!("{} fonts, at most {MAX_FONTS}", self.fonts.len()),
			));
		}
		let mut bytes = 0usize;
		for (i, font) in self.fonts.iter().enumerate() {
			let wrong = |field: &str, e: &str| Err(Error::new(format!("fonts[{i}].{field}"), e));
			if font.name.is_empty() || font.name.len() > 64 {
				return wrong("name", "must have from 1 to 64 bytes");
			}
			let taken = self.fonts[..i].iter().any(|f| f.name == font.name);
			if taken || Face::parse(&font.name).is_some() {
				return wrong("name", "is the name of another font");
			}
			bytes = bytes.saturating_add(font.bytes.len());
			if bytes > MAX_FONT_BYTES {
				return wrong(
					"bytes",
					&format!("the page has more than {MAX_FONT_BYTES} bytes of fonts"),
				);
			}
		}
		Ok(())
	}
}
