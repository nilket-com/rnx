//! Shapes at positions of the axes.
use super::{Budget, Fields, Input, Result, RuneVec, TreeKind, TypeHash, charge};
use rnx_plot_core::{Anchor, Each, Form, MAX_CELLS, Place, Shapes, Stroke};

/// The shapes of `Part::Markers` in their order.
const POINTS: [&str; 8] = [
	"circle",
	"square",
	"diamond",
	"triangle",
	"triangle_down",
	"plus",
	"cross",
	"triangle_left",
];

impl Fields<'_> {
	pub(super) fn shapes(&self, kind: &str, budget: &mut Budget) -> Result<Shapes> {
		let common = ["kind", "x", "y", "color", "opacity"];
		let own: &[&str] = match kind {
			"path" => &["width", "dashed", "arrow"],
			"polygon" => &["hollow", "edge", "edge_width"],
			"text" => &["text", "font_size", "bold", "anchor", "shift", "arrow"],
			_ => &["shape", "point_size"],
		};
		self.only(&[&common, own].concat())?;
		let form = match kind {
			"path" => Form::Path {
				width: self.default_number("width", 1.5)?,
				dashed: self.flag("dashed")?,
				arrow: self.flag("arrow")?,
			},
			"polygon" => {
				let edge = match self.get("edge") {
					Some(_) => Some(Stroke {
						color: self.color("edge")?,
						width: self.default_number("edge_width", 1.0)?,
					}),
					None if self.get("edge_width").is_some() => {
						return Err(format!("{}: is missing", self.path("edge")));
					}
					None => None,
				};
				let hollow = self.flag("hollow")?;
				if hollow && edge.is_none() {
					return Err(format!("{}: needs an edge", self.path("hollow")));
				}
				if hollow && self.get("color").is_some() {
					return Err(format!(
						"{}: a hollow polygon has only the color of its edge",
						self.path("color")
					));
				}
				Form::Polygon {
					filled: !hollow,
					edge,
				}
			}
			"text" => Form::Text {
				texts: self.each("text", budget, |input, path, budget| {
					input.figure_string(path, budget)
				})?,
				size: self.default_number("font_size", 11.0)?,
				bold: self.flag("bold")?,
				anchor: match self.get("anchor") {
					Some(_) => {
						self.parse("anchor", Anchor::parse, "expected start, middle or end")?
					}
					None => Anchor::Middle,
				},
				shift: match self.get("shift") {
					Some(shift) => shift.bounds(&self.path("shift"))?,
					None => (0.0, 0.0),
				},
				arrow: self.flag("arrow")?,
			},
			_ => Form::Points {
				shape: match self.get("shape") {
					Some(_) => self.parse(
						"shape",
						|name| POINTS.iter().position(|p| *p == name),
						"expected circle, square, diamond, triangle, triangle_down, plus, cross or triangle_left",
					)?,
					None => 0,
				},
				size: self.default_number("point_size", 1.0)?,
			},
		};
		Ok(Shapes {
			form,
			x: self.each("x", budget, |place, path, budget| place.place(path, budget))?,
			y: self.each("y", budget, |place, path, budget| place.place(path, budget))?,
			color: match self.get("color") {
				None => None,
				Some(color) if color.is_vector(&self.path("color"))? => Some(Each::One(
					self.each("color", budget, |color, path, _| color.color(path))?,
				)),
				Some(color) => Some(Each::All(color.color(&self.path("color"))?)),
			},
			opacity: self.default_number("opacity", 1.0)?,
		})
	}

	/// Read every element of a vector.
	fn each<T>(
		&self,
		key: &str,
		budget: &mut Budget,
		read: impl Fn(Input<'_>, &str, &mut Budget) -> Result<T>,
	) -> Result<Vec<T>> {
		let path = self.path(key);
		self.required(key)?.vector(&path, |list| {
			charge(&mut budget.cells, list.len(), MAX_CELLS, "cells", &path)?;
			let mut out = Vec::with_capacity(list.len());
			for i in 0..list.len() {
				let at = format!("{path}[{i}]");
				let input = list.get(i).map_err(|e| format!("{at}: {e}"))?;
				out.push(read(input, &at, budget)?);
			}
			Ok(out)
		})
	}
}

impl Input<'_> {
	fn is_vector(self, path: &str) -> Result<bool> {
		Ok(match self {
			Self::Vm(v) => v.type_hash() == RuneVec::HASH,
			Self::Tree(tree, id) => matches!(Self::node(tree, id, path)?.kind(), TreeKind::Vec),
		})
	}

	/// A number, a name, a missing value, or an object for the other places.
	fn place(self, path: &str, budget: &mut Budget) -> Result<Option<Place>> {
		if self.is_object(path)? {
			return self.object(path, |place| {
				if place.get("fraction").is_some() {
					place.only(&["fraction"])?;
					return Ok(Some(Place::Part(place.number("fraction")?)));
				}
				place.only(&["name", "shift"])?;
				let name = place.required("name")?;
				let name = name.figure_string(&place.path("name"), budget)?;
				Ok(Some(Place::Name(name, place.default_number("shift", 0.0)?)))
			});
		}
		Ok(match self.position(path, budget)? {
			None => None,
			Some(Ok(number)) => Some(Place::Number(number)),
			Some(Err(name)) => Some(Place::Name(name, 0.0)),
		})
	}
}
