//! PNG output, from the same page and the same glyph outlines.
use crate::font::{Face, Fonts};
use crate::layout::{AREA, BUBBLE, Shape, layout};
use crate::{
	Circle, Color, Error, Gradient, Item, Line, MAX_OUTPUT_BYTES, MAX_PIXELS, Page, Rect, Stroke,
	Text,
};
use std::collections::BTreeMap;
use std::io::Write;
use tiny_skia::{FillRule, LineJoin, Mask, Paint, Path, PathBuilder, Pixmap, Transform};
use ttf_parser::{GlyphId, OutlineBuilder};

/// Read a scale: a positive decimal integer and `x`, such as `2x`.
pub fn parse_scale(text: &str) -> Result<u32, Error> {
	text.strip_suffix('x')
		.filter(|n| n.bytes().all(|b| b.is_ascii_digit()) && !n.starts_with('0'))
		.and_then(|n| n.parse().ok())
		.ok_or_else(|| {
			Error::new(
				"scale",
				"must be a positive whole number and x, such as \"2x\"",
			)
		})
}

struct Builder(PathBuilder);
impl OutlineBuilder for Builder {
	fn move_to(&mut self, x: f32, y: f32) {
		self.0.move_to(x, y);
	}
	fn line_to(&mut self, x: f32, y: f32) {
		self.0.line_to(x, y);
	}
	fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
		self.0.quad_to(x1, y1, x, y);
	}
	fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
		self.0.cubic_to(x1, y1, x2, y2, x, y);
	}
	fn close(&mut self) {
		self.0.close();
	}
}

fn shade(color: Color, opacity: f64) -> tiny_skia::Color {
	let [r, g, b] = color.0;
	let mut shade = tiny_skia::Color::from_rgba8(r, g, b, 255);
	shade.set_alpha(opacity as f32);
	shade
}
fn paint(color: Color, opacity: f64) -> Paint<'static> {
	let mut paint = Paint {
		anti_alias: true,
		..Paint::default()
	};
	paint.set_color(shade(color, opacity));
	paint
}
fn rectangle(r: &Rect) -> Option<Path> {
	if r.width == 0.0 || r.height == 0.0 {
		return None;
	}
	let (l, t) = (r.x as f32, r.y as f32);
	let (e, b) = ((r.x + r.width) as f32, (r.y + r.height) as f32);
	let c = r.radius.min(r.width / 2.0).min(r.height / 2.0) as f32;
	let mut p = PathBuilder::new();
	if c == 0.0 {
		p.push_rect(tiny_skia::Rect::from_ltrb(l, t, e, b)?);
		return p.finish();
	}
	// the control distance that approximates a quarter circle
	let k = c * (1.0 - 0.552_284_8);
	p.move_to(l + c, t);
	p.line_to(e - c, t);
	p.cubic_to(e - k, t, e, t + k, e, t + c);
	p.line_to(e, b - c);
	p.cubic_to(e, b - k, e - k, b, e - c, b);
	p.line_to(l + c, b);
	p.cubic_to(l + k, b, l, b - k, l, b - c);
	p.line_to(l, t + c);
	p.cubic_to(l, t + k, l + k, t, l + c, t);
	p.close();
	p.finish()
}
/// An image in progress.
struct Canvas<'a> {
	map: Pixmap,
	view: Transform,
	fonts: Fonts<'a>,
	/// Of the item that is drawn now.
	opacity: f64,
	glyphs: BTreeMap<(Face, GlyphId), Option<Path>>,
	clip: Option<Mask>,
}
impl Canvas<'_> {
	fn fill(&mut self, path: &Path, color: Color) {
		let clip = self.clip.as_ref();
		self.map.fill_path(
			path,
			&paint(color, self.opacity),
			FillRule::Winding,
			self.view,
			clip,
		);
	}
	fn stroke(&mut self, path: &Path, stroke: Stroke, line_join: LineJoin) {
		if stroke.width > 0.0 {
			let line = tiny_skia::Stroke {
				width: stroke.width as f32,
				line_join,
				..tiny_skia::Stroke::default()
			};
			let clip = self.clip.as_ref();
			self.map.stroke_path(
				path,
				&paint(stroke.color, self.opacity),
				&line,
				self.view,
				clip,
			);
		}
	}
	fn rect(&mut self, r: &Rect) {
		let Some(path) = rectangle(r) else { return };
		if let Some(fill) = r.fill {
			self.fill(&path, fill);
		}
		if let Some(stroke) = r.stroke {
			self.stroke(&path, stroke, LineJoin::Miter);
		}
	}
	fn line(&mut self, l: &Line) {
		let ends = [Some((l.x1, l.y1)), Some((l.x2, l.y2))];
		self.path(&ends, l.stroke, LineJoin::Miter);
	}
	fn path(&mut self, points: &[Option<(f64, f64)>], stroke: Stroke, join: LineJoin) {
		let mut p = PathBuilder::new();
		for run in points.split(Option::is_none).filter(|run| run.len() > 1) {
			for (i, (x, y)) in run.iter().flatten().enumerate() {
				if i == 0 {
					p.move_to(*x as f32, *y as f32);
				} else {
					p.line_to(*x as f32, *y as f32);
				}
			}
		}
		if let Some(path) = p.finish() {
			self.stroke(&path, stroke, join);
		}
	}
	fn both(&mut self, path: &Path, fill: Option<Color>, stroke: Option<Stroke>, join: LineJoin) {
		if let Some(fill) = fill {
			self.fill(path, fill);
		}
		if let Some(stroke) = stroke {
			self.stroke(path, stroke, join);
		}
	}
	fn circle(&mut self, c: &Circle) {
		if let Some(path) = PathBuilder::from_circle(c.x as f32, c.y as f32, c.radius as f32) {
			self.both(&path, c.fill, c.stroke, LineJoin::Miter);
		}
	}
	fn polygon(&mut self, p: &crate::Path) {
		let mut b = PathBuilder::new();
		for (i, (x, y)) in p.points.iter().enumerate() {
			if i == 0 {
				b.move_to(*x as f32, *y as f32);
			} else {
				b.line_to(*x as f32, *y as f32);
			}
		}
		if p.closed {
			b.close();
		}
		if let Some(path) = b.finish() {
			self.both(&path, p.fill, p.stroke, LineJoin::Round);
		}
	}
	fn gradient(&mut self, g: &Gradient) {
		let area = Rect {
			x: g.x,
			y: g.y,
			width: g.width,
			height: g.height,
			radius: g.radius,
			fill: None,
			stroke: None,
		};
		let point = |p: (f64, f64)| tiny_skia::Point::from_xy(p.0 as f32, p.1 as f32);
		let shader = tiny_skia::LinearGradient::new(
			point(g.from),
			point(g.to),
			vec![
				tiny_skia::GradientStop::new(0.0, shade(g.colors[0], self.opacity)),
				tiny_skia::GradientStop::new(1.0, shade(g.colors[1], self.opacity)),
			],
			tiny_skia::SpreadMode::Pad,
			Transform::from_row(
				g.width as f32,
				0.0,
				0.0,
				g.height as f32,
				g.x as f32,
				g.y as f32,
			),
		);
		if let (Some(path), Some(shader)) = (rectangle(&area), shader) {
			let paint = Paint {
				shader,
				anti_alias: true,
				..Paint::default()
			};
			self.map
				.fill_path(&path, &paint, FillRule::Winding, self.view, None);
		}
	}
	fn item(&mut self, i: usize, item: &Item) -> Result<(), Error> {
		match item {
			Item::Rect(r) => self.rect(r),
			Item::Line(l) => self.line(l),
			Item::Text(t) => self.text(i, t)?,
			Item::Path(p) => self.polygon(p),
			Item::Circle(c) => self.circle(c),
			Item::Gradient(g) => self.gradient(g),
			Item::Faded(opacity, item) => {
				self.opacity = *opacity;
				let done = self.item(i, item);
				self.opacity = 1.0;
				done?;
			}
			Item::Chart(_) => unreachable!("a chart is laid out first"),
		}
		Ok(())
	}
	fn text(&mut self, item: usize, t: &Text) -> Result<(), Error> {
		let unit = self.fonts.scale(t.font, t.size) as f32;
		let paint = paint(t.fill, self.opacity);
		for placed in self.fonts.place(item, t)? {
			let key = (t.font, placed.glyph);
			if !self.glyphs.contains_key(&key) {
				let mut b = Builder(PathBuilder::new());
				let drawn = self
					.fonts
					.outline(t.font, placed.glyph, &mut b)
					.map_err(|e| Error::new(format!("items[{item}].text"), e))?;
				self.glyphs
					.insert(key, if drawn { b.0.finish() } else { None });
			}
			let path = &self.glyphs[&key];
			if let Some(path) = path {
				let at = Transform::from_row(unit, 0.0, 0.0, -unit, placed.x as f32, t.y as f32)
					.post_concat(self.view);
				let clip = self.clip.as_ref();
				self.map
					.fill_path(path, &paint, FillRule::Winding, at, clip);
			}
		}
		Ok(())
	}
	fn shape(&mut self, item: usize, shape: &Shape) -> Result<(), Error> {
		match shape {
			Shape::Rect(r) => self.rect(r),
			Shape::Line(l) => self.line(l),
			Shape::Text(t) => self.text(item, t)?,
			Shape::Path(points, stroke) => self.path(points, *stroke, LineJoin::Round),
			Shape::Circle(x, y, r, fill) => {
				if let Some(path) = PathBuilder::from_circle(*x as f32, *y as f32, *r as f32) {
					self.fill(&path, *fill);
				}
			}
			Shape::Bubble(x, y, r, color) => {
				let (fill, edge, width) = BUBBLE;
				if let Some(path) = PathBuilder::from_circle(*x as f32, *y as f32, *r as f32) {
					let color = *color;
					self.opacity = fill;
					self.fill(&path, color);
					self.opacity = edge;
					self.stroke(&path, Stroke { color, width }, LineJoin::Miter);
					self.opacity = 1.0;
				}
			}
			Shape::Polygon(points, color) | Shape::Area(points, color) => {
				let mut b = PathBuilder::new();
				for (i, (x, y)) in points.iter().enumerate() {
					if i == 0 {
						b.move_to(*x as f32, *y as f32);
					} else {
						b.line_to(*x as f32, *y as f32);
					}
				}
				b.close();
				if let Some(path) = b.finish() {
					if matches!(shape, Shape::Area(..)) {
						self.opacity = AREA;
					}
					self.fill(&path, *color);
					self.opacity = 1.0;
				}
			}
			Shape::Outline(path) => self.polygon(path),
			Shape::Faded(opacity, shape) => {
				self.opacity = *opacity;
				let done = self.shape(item, shape);
				self.opacity = 1.0;
				done?;
			}
			Shape::Clip(r) => {
				let mut mask = Mask::new(self.map.width(), self.map.height())
					.ok_or_else(|| Error::new("", "cannot allocate a clip"))?;
				if let Some(path) = rectangle(r) {
					mask.fill_path(&path, FillRule::Winding, true, self.view);
				}
				self.clip = Some(mask);
			}
			Shape::Unclip => self.clip = None,
		}
		Ok(())
	}
}

/// Encoded bytes that never grow past the output limit.
struct Bounded(Vec<u8>);
impl Write for Bounded {
	fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
		if bytes.len() > MAX_OUTPUT_BYTES - self.0.len() {
			return Err(std::io::Error::other(format!(
				"the PNG is larger than {MAX_OUTPUT_BYTES} bytes"
			)));
		}
		self.0.extend_from_slice(bytes);
		Ok(bytes.len())
	}
	fn flush(&mut self) -> std::io::Result<()> {
		Ok(())
	}
}

/// Draw the page as an opaque PNG with `scale` pixels per page unit.
pub fn png(page: &Page, scale: u32) -> Result<Vec<u8>, Error> {
	let mut budget = page.budget()?;
	if scale == 0 {
		return Err(Error::new("scale", "must be positive"));
	}
	// a side is at most 20,000 and a scale below 2^32, so these are exact enough and finite
	let side = |units: f64| (units * f64::from(scale)).ceil();
	let (w, h) = (side(page.width), side(page.height));
	if w * h > MAX_PIXELS as f64 {
		return Err(Error::new(
			"scale",
			format!("{w} x {h} pixels, at most {MAX_PIXELS} in all"),
		));
	}
	let (w, h) = (w as u32, h as u32);
	let mut map = Pixmap::new(w, h).ok_or_else(|| Error::new("", "cannot allocate the image"))?;
	let [r, g, b] = page.background.0;
	map.fill(tiny_skia::Color::from_rgba8(r, g, b, 255));
	let mut canvas = Canvas {
		map,
		view: Transform::from_scale(scale as f32, scale as f32),
		fonts: Fonts::new(&page.fonts)?,
		opacity: 1.0,
		glyphs: BTreeMap::new(),
		clip: None,
	};
	for (i, item) in page.items.iter().enumerate() {
		match item {
			Item::Chart(c) => {
				for shape in layout(i, c, page.background, &canvas.fonts, &mut budget)? {
					canvas.shape(i, &shape)?;
				}
			}
			item => canvas.item(i, item)?,
		}
	}
	// every pixel is opaque, so premultiplied and plain colors are equal
	let mut out = Bounded(Vec::new());
	let failed = |e: png::EncodingError| Error::new("", e.to_string());
	let mut encoder = png::Encoder::new(&mut out, w, h);
	encoder.set_color(png::ColorType::Rgba);
	encoder.set_depth(png::BitDepth::Eight);
	let mut writer = encoder.write_header().map_err(failed)?;
	writer.write_image_data(canvas.map.data()).map_err(failed)?;
	writer.finish().map_err(failed)?;
	Ok(out.0)
}
