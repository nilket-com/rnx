//! ADR 0508. Bound page-supplied fonts and paths before copying them.
use super::{Budget, Fields, Input, Result, charge};
use rnx_plot_core::{
	Circle, Face, Font, Gradient, Item, MAX_FONT_BYTES, MAX_FONTS, MAX_SHAPES, Path,
};

impl Input<'_> {
	pub(crate) fn measure(self, text: &str, size: Input<'_>) -> Result<f64> {
		let size = size.number("size")?;
		if self.is_object("font")? {
			self.font("font", &mut 0)?
				.text_width(text, size)
				.map_err(|e| e.to_string())
		} else {
			self.string("font", |name| {
				let face = Face::parse(name).ok_or("font: unknown face")?;
				rnx_plot_core::text_width(text, face, size).map_err(|e| e.to_string())
			})
		}
	}

	fn pair<T>(
		self,
		path: &str,
		mut read: impl FnMut(Input<'_>, &str) -> Result<T>,
	) -> Result<[T; 2]> {
		self.vector(path, |v| {
			if v.len() != 2 {
				return Err(format!("{path}: expected two elements"));
			}
			let mut element = |i| {
				let at = format!("{path}[{i}]");
				read(v.get(i).map_err(|e| format!("{at}: {e}"))?, &at)
			};
			Ok([element(0)?, element(1)?])
		})
	}

	fn point(self, path: &str) -> Result<(f64, f64)> {
		self.pair(path, |v, at| v.number(at)).map(Into::into)
	}

	fn font(self, path: &str, used: &mut usize) -> Result<Font> {
		self.object(path, |f| {
			f.only(&["name", "bytes", "weight"])?;
			let name = f.required("name")?.string(&f.path("name"), |name| {
				if !(1..=64).contains(&name.len()) {
					return Err(format!("{path}.name: expected 1 to 64 bytes"));
				}
				Ok(name.to_owned())
			})?;
			let weight = f.optional_number("weight")?;
			let bytes_path = f.path("bytes");
			let bytes = f.required("bytes")?.bytes(&bytes_path, |b| {
				charge(used, b.len(), MAX_FONT_BYTES, "font bytes", &bytes_path)?;
				Ok(b.to_vec())
			})?;
			Ok(Font {
				name,
				bytes,
				weight,
			})
		})
	}
}

impl Fields<'_> {
	pub(super) fn fonts(&self) -> Result<Vec<Font>> {
		let Some(input) = self.get("fonts") else {
			return Ok(Vec::new());
		};
		input.vector("fonts", |v| {
			if v.len() > MAX_FONTS {
				return Err(format!("fonts: at most {MAX_FONTS} fonts"));
			}
			let mut used = 0;
			(0..v.len())
				.map(|i| {
					let path = format!("fonts[{i}]");
					v.get(i)
						.map_err(|e| format!("{path}: {e}"))?
						.font(&path, &mut used)
				})
				.collect()
		})
	}

	pub(super) fn circle(&self) -> Result<Item> {
		self.only(&[
			"kind",
			"x",
			"y",
			"radius",
			"fill",
			"stroke",
			"stroke_width",
			"opacity",
		])?;
		let circle = Circle {
			x: self.number("x")?,
			y: self.number("y")?,
			radius: self.number("radius")?,
			fill: self.get("fill").map(|_| self.color("fill")).transpose()?,
			stroke: self.optional_stroke()?,
		};
		if circle.fill.is_none() && circle.stroke.is_none() {
			return Err(format!("{}: requires fill or stroke", self.path));
		}
		Ok(Item::Circle(circle))
	}

	pub(super) fn polyline(&self, budget: &mut Budget) -> Result<Item> {
		self.only(&[
			"kind",
			"points",
			"closed",
			"fill",
			"stroke",
			"stroke_width",
			"opacity",
		])?;
		let path = self.path("points");
		let points = self.required("points")?.vector(&path, |v| {
			charge(
				&mut budget.points,
				v.len(),
				MAX_SHAPES,
				"path points",
				&path,
			)?;
			(0..v.len())
				.map(|i| {
					let at = format!("{path}[{i}]");
					v.get(i).map_err(|e| format!("{at}: {e}"))?.point(&at)
				})
				.collect::<Result<Vec<_>>>()
		})?;
		let path = Path {
			points,
			closed: self.flag("closed")?,
			fill: self.get("fill").map(|_| self.color("fill")).transpose()?,
			stroke: self.optional_stroke()?,
		};
		if path.fill.is_none() && path.stroke.is_none() {
			return Err(format!("{}: requires fill or stroke", self.path));
		}
		Ok(Item::Path(path))
	}

	pub(super) fn gradient(&self) -> Result<Item> {
		self.only(&[
			"kind", "x", "y", "width", "height", "radius", "from", "to", "colors", "opacity",
		])?;
		Ok(Item::Gradient(Gradient {
			x: self.number("x")?,
			y: self.number("y")?,
			width: self.number("width")?,
			height: self.number("height")?,
			radius: self.default_number("radius", 0.0)?,
			from: self.required("from")?.point(&self.path("from"))?,
			to: self.required("to")?.point(&self.path("to"))?,
			colors: self
				.required("colors")?
				.pair(&self.path("colors"), |v, at| v.color(at))?,
		}))
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::input::object;
	use rnx::rune::{runtime::Bytes, to_value};

	#[test]
	fn each_use_counts_before_copying_font_bytes_or_points() {
		let font = object([
			("name", to_value("test").unwrap()),
			(
				"bytes",
				to_value(Bytes::try_from(vec![0, 1, 2]).unwrap()).unwrap(),
			),
		]);
		let mut used = MAX_FONT_BYTES - 6;
		let read = |n: usize, used: &mut usize| Input::Vm(&font).font(&format!("fonts[{n}]"), used);
		read(0, &mut used).unwrap();
		read(1, &mut used).unwrap();
		assert_eq!(used, MAX_FONT_BYTES);
		assert!(
			read(2, &mut used)
				.unwrap_err()
				.starts_with("fonts[2].bytes:")
		);

		let path = object([
			("kind", to_value("path").unwrap()),
			("points", to_value([[1i64, 2], [3, 4]]).unwrap()),
			("stroke", to_value("#000000").unwrap()),
		]);
		let mut budget = Budget {
			points: MAX_SHAPES - 4,
			..Budget::default()
		};
		let mut read =
			|n| Input::Vm(&path).object(&format!("items[{n}]"), |f| f.item(&mut budget, &[]));
		read(0).unwrap();
		read(1).unwrap();
		assert!(read(2).unwrap_err().starts_with("items[2].points:"));
		assert_eq!(budget.points, MAX_SHAPES);
	}
}
