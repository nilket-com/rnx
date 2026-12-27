//! The four bundled faces and those of a page, their widths and their
//! outlines.
use crate::{Anchor, Error, MAX_COORDINATE, MAX_TEXT_BYTES, Text};
use ttf_parser::{GlyphId, OutlineBuilder, Tag};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Face {
	Sans,
	SansBold,
	Mono,
	MonoBold,
	/// A font of the page, by its index.
	Own(u8),
}
impl Face {
	pub const ALL: [Face; 4] = [Face::Sans, Face::SansBold, Face::Mono, Face::MonoBold];
	pub fn parse(name: &str) -> Option<Self> {
		Self::ALL.into_iter().find(|face| face.name() == name)
	}
	/// The name a script uses. It includes the weight. A font of a page has
	/// its name there.
	pub fn name(self) -> &'static str {
		match self {
			Face::Own(_) => "own",
			Face::Sans => "sans",
			Face::SansBold => "sans-bold",
			Face::Mono => "mono",
			Face::MonoBold => "mono-bold",
		}
	}
	fn index(self) -> usize {
		match self {
			Face::Sans => 0,
			Face::SansBold => 1,
			Face::Mono => 2,
			Face::MonoBold => 3,
			Face::Own(i) => 4 + usize::from(i),
		}
	}
	fn bytes(self) -> &'static [u8] {
		match self {
			Face::Own(_) => &[],
			Face::Sans => include_bytes!("../fonts/DejaVuSans.ttf"),
			Face::SansBold => include_bytes!("../fonts/DejaVuSans-Bold.ttf"),
			Face::Mono => include_bytes!("../fonts/DejaVuSansMono.ttf"),
			Face::MonoBold => include_bytes!("../fonts/DejaVuSansMono-Bold.ttf"),
		}
	}
}

/// A font that a page brings: the bytes of a TrueType or OpenType file.
#[derive(Clone, Debug, PartialEq)]
pub struct Font {
	pub name: String,
	pub bytes: Vec<u8>,
	/// The weight to take from a variable font.
	pub weight: Option<f64>,
}
impl Font {
	fn parse(&self, path: &str) -> Result<ttf_parser::Face<'_>, Error> {
		let mut face = ttf_parser::Face::parse(&self.bytes, 0).map_err(|e| {
			Error::new(
				format!("{path}.bytes"),
				format!("is not a font that can be read: {e}"),
			)
		})?;
		if let Some(weight) = self.weight {
			let wrong = |e: &str| Error::new(format!("{path}.weight"), e);
			let tag = Tag::from_bytes(b"wght");
			let axis = face
				.variation_axes()
				.into_iter()
				.find(|axis| axis.tag == tag)
				.ok_or_else(|| wrong("the font has only one weight"))?;
			let (low, high) = (axis.min_value, axis.max_value);
			if !(f64::from(low)..=f64::from(high)).contains(&weight) {
				return Err(wrong(&format!("must be from {low} to {high}")));
			}
			face.set_variation(tag, weight as f32)
				.ok_or_else(|| wrong("the font does not take this weight"))?;
		}
		Ok(face)
	}
	/// The width of `text` in page units, as both outputs draw it.
	pub fn text_width(&self, text: &str, size: f64) -> Result<f64, Error> {
		measurable(text, size)?;
		let fonts = Fonts(vec![(&self.name, self.parse("font")?)]);
		// the only font here has the place of the first bundled one
		let (_, width) = fonts
			.run(text, Face::Sans, size)
			.map_err(|e| Error::new("text", e))?;
		Ok(width)
	}
}

/// The parsed faces with their names. Parsing reads table headers only.
pub(crate) struct Fonts<'a>(Vec<(&'a str, ttf_parser::Face<'a>)>);
/// One glyph and its left edge, in page units.
pub(crate) struct Placed {
	pub glyph: GlyphId,
	pub x: f64,
}
/// At most this many segments in the outline of one glyph.
const MAX_SEGMENTS: usize = 100_000;
/// Passes an outline on, up to a limit.
struct Limited<'a, B> {
	to: &'a mut B,
	left: usize,
	/// Whether a segment did not fit.
	cut: bool,
	/// Whether a point is not a finite number, as in a damaged font.
	broken: bool,
}
impl<B> Limited<'_, B> {
	fn next(&mut self, points: &[f32]) -> Option<&mut B> {
		self.cut |= self.left == 0;
		self.broken |= points.iter().any(|p| !p.is_finite());
		self.left = self.left.checked_sub(1)?;
		(!self.broken).then_some(&mut *self.to)
	}
}
impl<B: OutlineBuilder> OutlineBuilder for Limited<'_, B> {
	fn move_to(&mut self, x: f32, y: f32) {
		if let Some(to) = self.next(&[x, y]) {
			to.move_to(x, y);
		}
	}
	fn line_to(&mut self, x: f32, y: f32) {
		if let Some(to) = self.next(&[x, y]) {
			to.line_to(x, y);
		}
	}
	fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
		if let Some(to) = self.next(&[x1, y1, x, y]) {
			to.quad_to(x1, y1, x, y);
		}
	}
	fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
		if let Some(to) = self.next(&[x1, y1, x2, y2, x, y]) {
			to.curve_to(x1, y1, x2, y2, x, y);
		}
	}
	fn close(&mut self) {
		if let Some(to) = self.next(&[]) {
			to.close();
		}
	}
}

impl<'a> Fonts<'a> {
	pub fn new(own: &'a [Font]) -> Result<Self, Error> {
		let mut fonts = Vec::with_capacity(4 + own.len());
		for face in Face::ALL {
			let parsed = ttf_parser::Face::parse(face.bytes(), 0);
			fonts.push((face.name(), parsed.expect("a bundled font is well formed")));
		}
		for (i, font) in own.iter().enumerate() {
			fonts.push((&font.name, font.parse(&format!("fonts[{i}]"))?));
		}
		Ok(Self(fonts))
	}
	fn get(&self, face: Face) -> &ttf_parser::Face<'a> {
		&self.0[face.index()].1
	}
	/// Draw the outline of a glyph, in font units. False if it has none.
	pub fn outline(
		&self,
		face: Face,
		glyph: GlyphId,
		to: &mut impl OutlineBuilder,
	) -> Result<bool, String> {
		let mut limited = Limited {
			to,
			left: MAX_SEGMENTS,
			cut: false,
			broken: false,
		};
		let drawn = self.get(face).outline_glyph(glyph, &mut limited).is_some();
		if limited.cut {
			return Err(format!(
				"the font {:?} has a glyph with more than {MAX_SEGMENTS} segments",
				self.0[face.index()].0
			));
		}
		if limited.broken {
			return Err(format!(
				"the font {:?} has a glyph with a point that is not a number",
				self.0[face.index()].0
			));
		}
		Ok(drawn)
	}
	/// Page units per font unit.
	pub fn scale(&self, face: Face, size: f64) -> f64 {
		size / f64::from(self.get(face).units_per_em())
	}
	/// Glyphs from x = 0, and the width: the sum of the advances.
	fn run(&self, text: &str, face: Face, size: f64) -> Result<(Vec<Placed>, f64), String> {
		let font = self.get(face);
		let scale = self.scale(face, size);
		let mut units = 0u64;
		let mut run = Vec::with_capacity(text.len());
		for c in text.chars() {
			// a font can have glyphs for these, but an SVG cannot hold them
			if c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}') {
				return Err(format!("a text cannot hold {c:?}"));
			}
			let glyph = font.glyph_index(c).ok_or_else(|| {
				format!(
					"the font {:?} has no glyph for {c:?}",
					self.0[face.index()].0
				)
			})?;
			run.push(Placed {
				glyph,
				x: units as f64 * scale,
			});
			units += u64::from(font.glyph_hor_advance(glyph).unwrap_or(0));
		}
		Ok((run, units as f64 * scale))
	}
	pub fn width(&self, text: &str, face: Face, size: f64) -> Result<f64, String> {
		Ok(self.run(text, face, size)?.1)
	}
	/// The glyphs of an item where they are drawn.
	pub fn place(&self, item: usize, text: &Text) -> Result<Vec<Placed>, Error> {
		let (mut run, mut width) = self
			.run(&text.text, text.font, text.size)
			.map_err(|e| Error::new(format!("items[{item}].text"), e))?;
		width += text.track * run.len().saturating_sub(1) as f64;
		let left = match text.anchor {
			Anchor::Start => text.x,
			Anchor::Middle => text.x - width / 2.0,
			Anchor::End => text.x - width,
		};
		for (i, placed) in run.iter_mut().enumerate() {
			placed.x += left + text.track * i as f64;
		}
		Ok(run)
	}
}

fn measurable(text: &str, size: f64) -> Result<(), Error> {
	if !(0.0..=MAX_COORDINATE).contains(&size) {
		return Err(Error::new(
			"size",
			format!("must be from 0 to {MAX_COORDINATE}"),
		));
	}
	if text.len() > MAX_TEXT_BYTES {
		return Err(Error::new(
			"text",
			format!("{} bytes, at most {MAX_TEXT_BYTES}", text.len()),
		));
	}
	Ok(())
}
/// The width of `text` in a bundled face, in page units, as both outputs draw
/// it.
pub fn text_width(text: &str, face: Face, size: f64) -> Result<f64, Error> {
	measurable(text, size)?;
	let (_, width) = Fonts::new(&[])?
		.run(text, face, size)
		.map_err(|e| Error::new("text", e))?;
	Ok(width)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_text_holds_only_characters_of_xml() {
		let allowed = |c: &char| matches!(c, '\t' | '\n' | '\r' | ' '..='\u{d7ff}' | '\u{e000}'..='\u{fffd}' | '\u{10000}'..);
		let fonts = Fonts::new(&[]).unwrap();
		let mut glyphs = 0;
		let others = ('\0'..=char::MAX).filter(|c| !allowed(c));
		for c in others {
			for face in Face::ALL {
				glyphs += usize::from(fonts.get(face).glyph_index(c).is_some());
				assert!(fonts.width(&c.to_string(), face, 12.0).is_err(), "{c:?}");
			}
		}
		// the fonts have some of them, so the check above is not empty
		assert!(glyphs >= Face::ALL.len(), "{glyphs}");
		assert!(fonts.width("a\u{fffd}", Face::Sans, 12.0).is_ok());
	}

	#[test]
	fn an_outline_passes_only_finite_points_on() {
		struct Count(usize);
		impl OutlineBuilder for Count {
			fn move_to(&mut self, _: f32, _: f32) {
				self.0 += 1;
			}
			fn line_to(&mut self, _: f32, _: f32) {
				self.0 += 1;
			}
			fn quad_to(&mut self, _: f32, _: f32, _: f32, _: f32) {
				self.0 += 1;
			}
			fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) {
				self.0 += 1;
			}
			fn close(&mut self) {
				self.0 += 1;
			}
		}
		for bad in [f32::NAN, f32::INFINITY] {
			let mut count = Count(0);
			let mut limited = Limited {
				to: &mut count,
				left: 10,
				cut: false,
				broken: false,
			};
			limited.move_to(1.0, 2.0);
			limited.line_to(3.0, 4.0);
			assert!(!limited.broken);
			limited.curve_to(1.0, 1.0, 1.0, 1.0, 1.0, bad);
			limited.close();
			assert!(limited.broken && !limited.cut);
			assert_eq!(count.0, 2);
		}
	}
}
