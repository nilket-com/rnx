//! SVG output. Each glyph is defined once and placed with `use`.
use crate::font::{Face, Fonts};
use crate::layout::{AREA, BUBBLE, Shape, layout};
use crate::{
	Circle, Color, Error, Gradient, Item, Line, MAX_OUTPUT_BYTES, Page, Rect, Stroke, Text,
};
use std::collections::BTreeMap;
use std::fmt::Write;
use ttf_parser::{GlyphId, OutlineBuilder};

/// Text that never grows past the output limit.
struct Out(String);
impl Out {
	fn push(&mut self, text: &str) -> Result<(), Error> {
		if text.len() > MAX_OUTPUT_BYTES - self.0.len() {
			return Err(Error::new(
				"",
				format!("the SVG is larger than {MAX_OUTPUT_BYTES} bytes"),
			));
		}
		self.0.push_str(text);
		Ok(())
	}
}

/// At most four decimals, without trailing zeros.
fn num(v: f64) -> String {
	let mut s = format!("{v:.4}");
	s.truncate(s.trim_end_matches('0').trim_end_matches('.').len());
	if s == "-0" { "0".into() } else { s }
}
/// Nine significant digits, for a glyph scale that may be very small.
fn factor(v: f64) -> String {
	let digits = if v > 0.0 {
		8 - v.log10().floor() as i32
	} else {
		0
	};
	format!("{v:.*}", digits.max(0) as usize)
}
fn escape(text: &str) -> String {
	let mut out = String::with_capacity(text.len());
	for c in text.chars() {
		match c {
			'&' => out.push_str("&amp;"),
			'<' => out.push_str("&lt;"),
			'>' => out.push_str("&gt;"),
			'"' => out.push_str("&quot;"),
			c => out.push(c),
		}
	}
	out
}
/// Path data in font units.
#[derive(Default)]
struct Data(String);
impl Data {
	fn add(&mut self, command: char, points: &[f32]) {
		self.0.push(command);
		for (i, p) in points.iter().enumerate() {
			let gap = if i > 0 { " " } else { "" };
			let _ = write!(self.0, "{gap}{}", num(f64::from(*p)));
		}
	}
}
impl OutlineBuilder for Data {
	fn move_to(&mut self, x: f32, y: f32) {
		self.add('M', &[x, y]);
	}
	fn line_to(&mut self, x: f32, y: f32) {
		self.add('L', &[x, y]);
	}
	fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
		self.add('Q', &[x1, y1, x, y]);
	}
	fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
		self.add('C', &[x1, y1, x2, y2, x, y]);
	}
	fn close(&mut self) {
		self.0.push('Z');
	}
}

/// A document in progress.
struct Document<'a> {
	out: Out,
	fonts: Fonts<'a>,
	/// Of the item that is drawn now.
	opacity: f64,
	gradients: usize,
	/// None: a glyph without an outline, such as a space
	glyphs: BTreeMap<(Face, GlyphId), Option<usize>>,
	defined: usize,
	clips: usize,
}
impl Document<'_> {
	fn alpha(&self, what: &str) -> String {
		if self.opacity < 1.0 {
			format!(" {what}-opacity=\"{}\"", num(self.opacity))
		} else {
			String::new()
		}
	}
	/// The value of a fill, with the quote after it and its opacity.
	fn fill(&self, color: Option<Color>) -> String {
		match color {
			Some(color) => format!("\"{color}\"{}", self.alpha("fill")),
			None => "\"none\"".into(),
		}
	}
	fn stroke(&self, s: Option<Stroke>) -> String {
		s.map_or(String::new(), |s| {
			format!(
				" stroke=\"{}\" stroke-width=\"{}\"{}",
				s.color,
				num(s.width),
				self.alpha("stroke")
			)
		})
	}
	fn circle(&mut self, c: &Circle) -> Result<(), Error> {
		self.out.push(&format!(
			"<circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill={}{}/>\n",
			num(c.x),
			num(c.y),
			num(c.radius),
			self.fill(c.fill),
			self.stroke(c.stroke)
		))
	}
	fn polygon(&mut self, p: &crate::Path) -> Result<(), Error> {
		if p.points.is_empty() {
			return Ok(());
		}
		let name = if p.closed { "polygon" } else { "polyline" };
		self.out.push(&format!("<{name} points=\""))?;
		for (i, (x, y)) in p.points.iter().enumerate() {
			let gap = if i > 0 { " " } else { "" };
			self.out.push(&format!("{gap}{},{}", num(*x), num(*y)))?;
		}
		self.out.push(&format!(
			"\" fill={} stroke-linejoin=\"round\"{}/>\n",
			self.fill(p.fill),
			self.stroke(p.stroke)
		))
	}
	fn gradient(&mut self, g: &Gradient) -> Result<(), Error> {
		let id = self.gradients;
		self.gradients += 1;
		let radius = if g.radius > 0.0 {
			format!(" rx=\"{}\"", num(g.radius))
		} else {
			String::new()
		};
		self.out.push(&format!(
			"<linearGradient id=\"l{id}\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"><stop stop-color=\"{}\"/><stop offset=\"1\" stop-color=\"{}\"/></linearGradient><rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"{radius} fill=\"url(#l{id})\"{}/>\n",
			num(g.from.0),
			num(g.from.1),
			num(g.to.0),
			num(g.to.1),
			g.colors[0],
			g.colors[1],
			num(g.x),
			num(g.y),
			num(g.width),
			num(g.height),
			self.alpha("fill")
		))
	}
	fn item(&mut self, i: usize, item: &Item) -> Result<(), Error> {
		match item {
			Item::Rect(r) => self.rect(r),
			Item::Line(l) => self.line(l),
			Item::Text(t) => self.text(i, t),
			Item::Path(p) => self.polygon(p),
			Item::Circle(c) => self.circle(c),
			Item::Gradient(g) => self.gradient(g),
			Item::Faded(opacity, item) => {
				self.opacity = *opacity;
				let done = self.item(i, item);
				self.opacity = 1.0;
				done
			}
			Item::Chart(_) => unreachable!("a chart is laid out first"),
		}
	}
	fn rect(&mut self, r: &Rect) -> Result<(), Error> {
		let fill = self.fill(r.fill);
		let radius = if r.radius > 0.0 {
			format!(" rx=\"{}\"", num(r.radius))
		} else {
			String::new()
		};
		self.out.push(&format!(
			"<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"{radius} fill={fill}{}/>\n",
			num(r.x),
			num(r.y),
			num(r.width),
			num(r.height),
			self.stroke(r.stroke)
		))
	}
	fn line(&mut self, l: &Line) -> Result<(), Error> {
		self.out.push(&format!(
			"<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"{}/>\n",
			num(l.x1),
			num(l.y1),
			num(l.x2),
			num(l.y2),
			self.stroke(Some(l.stroke))
		))
	}
	fn text(&mut self, item: usize, t: &Text) -> Result<(), Error> {
		let run = self.fonts.place(item, t)?;
		let scale = factor(self.fonts.scale(t.font, t.size));
		let y = num(t.y);
		self.out.push(&format!(
			"<g role=\"img\" aria-label=\"{}\" fill={}>",
			escape(&t.text),
			self.fill(Some(t.fill))
		))?;
		for placed in run {
			let key = (t.font, placed.glyph);
			let id = match self.glyphs.get(&key) {
				Some(id) => *id,
				None => {
					let mut data = Data::default();
					let drawn = self
						.fonts
						.outline(t.font, placed.glyph, &mut data)
						.map_err(|e| Error::new(format!("items[{item}].text"), e))?
						&& !data.0.is_empty();
					let id = drawn.then_some(self.defined);
					if drawn {
						self.out.push(&format!(
							"<defs><path id=\"g{}\" d=\"{}\"/></defs>",
							self.defined, data.0
						))?;
						self.defined += 1;
					}
					self.glyphs.insert(key, id);
					id
				}
			};
			if let Some(id) = id {
				self.out.push(&format!(
					"<use href=\"#g{id}\" transform=\"translate({} {y}) scale({scale} -{scale})\"/>",
					num(placed.x)
				))?;
			}
		}
		self.out.push("</g>\n")
	}
	fn path(&mut self, points: &[Option<(f64, f64)>], line: Stroke) -> Result<(), Error> {
		let mut open = false;
		for run in points.split(Option::is_none).filter(|run| run.len() > 1) {
			if !open {
				self.out.push("<path d=\"")?;
				open = true;
			}
			for (i, (x, y)) in run.iter().flatten().enumerate() {
				let command = if i == 0 { 'M' } else { 'L' };
				self.out
					.push(&format!("{command}{} {}", num(*x), num(*y)))?;
			}
		}
		if open {
			self.out.push(&format!(
				"\" fill=\"none\" stroke-linejoin=\"round\"{}/>\n",
				self.stroke(Some(line))
			))?;
		}
		Ok(())
	}
	fn shape(&mut self, item: usize, shape: &Shape) -> Result<(), Error> {
		match shape {
			Shape::Rect(r) => self.rect(r),
			Shape::Line(l) => self.line(l),
			Shape::Text(t) => self.text(item, t),
			Shape::Path(points, line) => self.path(points, *line),
			Shape::Circle(x, y, r, fill) => self.out.push(&format!(
				"<circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill={}/>\n",
				num(*x),
				num(*y),
				num(*r),
				self.fill(Some(*fill))
			)),
			Shape::Outline(path) => self.polygon(path),
			Shape::Faded(opacity, shape) => {
				self.opacity = *opacity;
				let done = self.shape(item, shape);
				self.opacity = 1.0;
				done
			}
			Shape::Bubble(x, y, r, color) => {
				let (fill, edge, width) = BUBBLE;
				self.out.push(&format!(
					"<circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"{color}\" fill-opacity=\"{fill}\" stroke=\"{color}\" stroke-width=\"{width}\" stroke-opacity=\"{edge}\"/>\n",
					num(*x),
					num(*y),
					num(*r)
				))
			}
			Shape::Polygon(points, fill) | Shape::Area(points, fill) => {
				self.out.push("<path d=\"")?;
				for (i, (x, y)) in points.iter().enumerate() {
					let command = if i == 0 { 'M' } else { 'L' };
					self.out
						.push(&format!("{command}{} {}", num(*x), num(*y)))?;
				}
				let seen = match shape {
					Shape::Area(..) => format!(" fill-opacity=\"{AREA}\""),
					_ => self.alpha("fill"),
				};
				self.out.push(&format!("Z\" fill=\"{fill}\"{seen}/>\n"))
			}
			Shape::Clip(r) => {
				let id = self.clips;
				self.clips += 1;
				self.out.push(&format!(
					"<clipPath id=\"c{id}\"><rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"/></clipPath><g clip-path=\"url(#c{id})\">\n",
					num(r.x),
					num(r.y),
					num(r.width),
					num(r.height)
				))
			}
			Shape::Unclip => self.out.push("</g>\n"),
		}
	}
}

/// Draw the page as one SVG document.
pub fn svg(page: &Page) -> Result<String, Error> {
	let mut budget = page.budget()?;
	let mut doc = Document {
		out: Out(String::new()),
		fonts: Fonts::new(&page.fonts)?,
		opacity: 1.0,
		gradients: 0,
		glyphs: BTreeMap::new(),
		defined: 0,
		clips: 0,
	};
	let (w, h) = (num(page.width), num(page.height));
	doc.out.push(&format!(
		"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\">\n<rect width=\"{w}\" height=\"{h}\" fill=\"{}\"/>\n",
		page.background
	))?;
	for (i, item) in page.items.iter().enumerate() {
		match item {
			Item::Chart(c) => {
				for shape in layout(i, c, page.background, &doc.fonts, &mut budget)? {
					doc.shape(i, &shape)?;
				}
			}
			item => doc.item(i, item)?,
		}
	}
	doc.out.push("</svg>\n")?;
	Ok(doc.out.0)
}
