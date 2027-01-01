//! A fixed-depth reader for borrowed VM values and execution snapshots.
//! Borrow strings until validation, especially before copying a text run.
mod chart;
mod poster;
mod shapes;
mod zone;

use rnx::rune::{
	Value,
	host::{OwnedTreeInput, TreeKind, TreeNode},
	runtime::{Bytes, Object, RuntimeError, TypeHash, Vec as RuneVec},
};
use rnx_plot_core::{
	Anchor, Color, Face, Font, Item, Line, MAX_ITEMS, MAX_TEXT_BYTES, Page, Rect, Stroke, Text,
};

type Result<T> = std::result::Result<T, String>;

// A face of the page is held as a u8.
const _: () = assert!(rnx_plot_core::MAX_FONTS <= 256);

/// The error of a value that cannot be borrowed. A legacy callback can run
/// while its caller writes the value. An execution snapshot has no such state.
fn refused(path: &str, expected: &str, error: RuntimeError) -> String {
	if error.to_string().ends_with("it is being written") {
		format!("{path}: is being written")
	} else {
		format!("{path}: expected {expected}")
	}
}

#[derive(Default)]
struct Budget {
	text: usize,
	points: usize,
	columns: usize,
	cells: usize,
	data_bytes: usize,
	// A field reference or label can itself be an arbitrarily long string.
	figure_bytes: usize,
}

fn charge(used: &mut usize, n: usize, limit: usize, what: &str, path: &str) -> Result<()> {
	if n > limit - *used {
		return Err(format!("{path}: at most {limit} {what} per page"));
	}
	*used += n;
	Ok(())
}

#[derive(Clone, Copy)]
pub(super) enum Input<'a> {
	Vm(&'a Value),
	Tree(&'a OwnedTreeInput, usize),
}

impl<'a> Input<'a> {
	pub(super) fn owned(tree: &'a OwnedTreeInput) -> Self {
		tree.leaf().map_or(Self::Tree(tree, 0), Self::Vm)
	}

	fn checked_node(
		tree: &'a OwnedTreeInput,
		id: usize,
	) -> std::result::Result<&'a TreeNode, &'static str> {
		let node = tree.node(id).ok_or("missing input node")?;
		if node.cycle() {
			return Err("cycle");
		}
		if node.frontier() || matches!(node.kind(), TreeKind::DepthCut) {
			return Err("cut input tree");
		}
		Ok(node)
	}

	fn node(tree: &'a OwnedTreeInput, id: usize, path: &str) -> Result<&'a TreeNode> {
		Self::checked_node(tree, id).map_err(|e| format!("{path}: {e}"))
	}

	fn numeric(value: &Value) -> Option<f64> {
		if value.type_hash() == i64::HASH {
			value.as_integer::<i64>().ok().map(|i| i as f64)
		} else {
			value.as_float().ok()
		}
	}

	fn scalar<T>(
		self,
		path: &str,
		expected: &str,
		read: impl FnOnce(&Value) -> Option<T>,
	) -> Result<T> {
		let error = || format!("{path}: expected {expected}");
		let value = match self {
			Self::Vm(v) => v,
			Self::Tree(tree, id) => match Self::node(tree, id, path)?.kind() {
				TreeKind::Scalar(v) => v,
				_ => return Err(error()),
			},
		};
		read(value).ok_or_else(error)
	}

	fn number(self, path: &str) -> Result<f64> {
		self.scalar(path, "i64 or f64", Self::numeric)
	}

	fn bytes<T>(self, path: &str, read: impl FnOnce(&[u8]) -> Result<T>) -> Result<T> {
		let error = || format!("{path}: expected Bytes");
		match self {
			Self::Vm(v) => read(
				v.borrow_ref::<Bytes>()
					.map_err(|e| refused(path, "Bytes", e))?
					.as_slice(),
			),
			Self::Tree(tree, id) => match Self::node(tree, id, path)?.kind() {
				TreeKind::Bytes(bytes) => read(bytes.as_slice()),
				_ => Err(error()),
			},
		}
	}

	fn color(self, path: &str) -> Result<Color> {
		self.string(path, |s| {
			Color::parse(s).ok_or_else(|| format!("{path}: expected #rrggbb"))
		})
	}

	fn string<T>(self, path: &str, parse: impl FnOnce(&str) -> Result<T>) -> Result<T> {
		let error = || format!("{path}: expected String");
		match self {
			Self::Vm(v) => parse(
				&v.borrow_string_ref()
					.map_err(|e| refused(path, "String", e))?,
			),
			Self::Tree(tree, id) => match Self::node(tree, id, path)?.kind() {
				TreeKind::String(s) => parse(s),
				_ => Err(error()),
			},
		}
	}

	fn is_object(self, path: &str) -> Result<bool> {
		Ok(match self {
			Self::Vm(v) => v.type_hash() == Object::HASH,
			Self::Tree(tree, id) => matches!(Self::node(tree, id, path)?.kind(), TreeKind::Object),
		})
	}

	fn object<T>(self, path: &str, read: impl FnOnce(Fields<'_>) -> Result<T>) -> Result<T> {
		let error = || format!("{path}: expected object");
		match self {
			Self::Vm(v) => {
				let obj = v
					.borrow_ref::<Object>()
					.map_err(|e| refused(path, "object", e))?;
				read(Fields {
					path,
					source: Source::Vm(&obj),
				})
			}
			Self::Tree(tree, id) => {
				let node = Self::node(tree, id, path)?;
				if !matches!(node.kind(), TreeKind::Object) {
					return Err(error());
				}
				read(Fields {
					path,
					source: Source::Tree(tree, node),
				})
			}
		}
	}

	pub(super) fn page(self) -> Result<Page> {
		self.object("page", |p| {
			p.only(&["width", "height", "background", "fonts", "items"])?;
			let fonts = p.fonts()?;
			Ok(Page {
				width: p.number("width")?,
				height: p.number("height")?,
				background: p.color("background")?,
				items: p.required("items")?.items(&p, &fonts)?,
				fonts,
			})
		})
	}

	fn vector<T>(self, path: &str, read: impl FnOnce(Vector<'_>) -> Result<T>) -> Result<T> {
		let error = || format!("{path}: expected Vec");
		match self {
			Self::Vm(v) => {
				let values = v
					.borrow_ref::<RuneVec>()
					.map_err(|e| refused(path, "Vec", e))?;
				read(Vector::Vm(&values))
			}
			Self::Tree(tree, id) => {
				let node = Self::node(tree, id, path)?;
				if !matches!(node.kind(), TreeKind::Vec) {
					return Err(error());
				}
				read(Vector::Tree(tree, node))
			}
		}
	}

	fn items(self, page: &Fields<'_>, fonts: &[Font]) -> Result<Vec<Item>> {
		self.vector("items", |values| {
			let n = values.len();
			if n > MAX_ITEMS {
				return Err(format!("items: {n} items, at most {MAX_ITEMS}"));
			}
			let mut budget = Budget::default();
			let mut items = Vec::with_capacity(n);
			for i in 0..n {
				let path = format!("items[{i}]");
				let item = values.get(i).map_err(|e| format!("{path}: {e}"))?;
				items.push(item.object(&path, |fields| {
					// Execution marks this edge in the packet.
					if let (Source::Vm(root), Source::Vm(obj)) = (&page.source, &fields.source)
						&& std::ptr::eq(*root, *obj)
					{
						return Err(format!("{path}: cycle"));
					}
					fields.item(&mut budget, fonts)
				})?);
			}
			Ok(items)
		})
	}
}

enum Vector<'a> {
	Vm(&'a RuneVec),
	Tree(&'a OwnedTreeInput, &'a TreeNode),
}

impl<'a> Vector<'a> {
	fn len(&self) -> usize {
		match self {
			Self::Vm(v) => v.len(),
			Self::Tree(_, node) => node.len(),
		}
	}

	fn get(&self, i: usize) -> std::result::Result<Input<'a>, &'static str> {
		match *self {
			Self::Vm(v) => {
				let value = v.get(i).ok_or("missing element")?;
				if value.type_hash() == RuneVec::HASH
					&& value
						.borrow_ref::<RuneVec>()
						.is_ok_and(|child| std::ptr::eq(v, &*child))
				{
					return Err("cycle");
				}
				Ok(Input::Vm(value))
			}
			Self::Tree(tree, node) => {
				let (_, child) = node.child(i).ok_or("missing element")?;
				Ok(Input::Tree(tree, child))
			}
		}
	}
}

enum Source<'a> {
	Vm(&'a Object),
	Tree(&'a OwnedTreeInput, &'a TreeNode),
}

struct Fields<'a> {
	path: &'a str,
	source: Source<'a>,
}

impl<'a> Fields<'a> {
	fn path(&self, key: &str) -> String {
		if self.path == "page" {
			key.to_owned()
		} else {
			format!("{}.{key}", self.path)
		}
	}

	/// Names the unknown field that sorts first, on both engines.
	fn only(&self, keys: &[&str]) -> Result<()> {
		let mut unknown: Option<&str> = None;
		let mut check = |key: &'a str| {
			if !keys.contains(&key) && unknown.is_none_or(|first| key < first) {
				unknown = Some(key);
			}
		};
		match self.source {
			Source::Vm(obj) => obj.keys().for_each(|key| check(key)),
			Source::Tree(_, node) => {
				for i in 0..node.len() {
					check(
						node.child(i)
							.and_then(|(k, _)| k)
							.ok_or("missing object key")?,
					);
				}
			}
		}
		let Some(key) = unknown else { return Ok(()) };
		// Unlike the schema fields, this key is untrusted and unbounded.
		let end = key.floor_char_boundary(128);
		let suffix = if end == key.len() { "" } else { "…" };
		Err(format!("{}{suffix}: unknown field", self.path(&key[..end])))
	}

	fn get(&self, key: &str) -> Option<Input<'a>> {
		match self.source {
			Source::Vm(obj) => obj.get(key).map(Input::Vm),
			Source::Tree(tree, node) => (0..node.len()).find_map(|i| {
				let (name, child) = node.child(i)?;
				(name == Some(key)).then_some(Input::Tree(tree, child))
			}),
		}
	}

	fn required(&self, key: &str) -> Result<Input<'a>> {
		self.get(key)
			.ok_or_else(|| format!("{}: missing field", self.path(key)))
	}
	fn number(&self, key: &str) -> Result<f64> {
		self.required(key)?.number(&self.path(key))
	}
	fn optional_number(&self, key: &str) -> Result<Option<f64>> {
		self.get(key).map(|v| v.number(&self.path(key))).transpose()
	}

	fn default_number(&self, key: &str, default: f64) -> Result<f64> {
		self.get(key)
			.map_or(Ok(default), |v| v.number(&self.path(key)))
	}
	fn flag(&self, key: &str) -> Result<bool> {
		self.get(key).map_or(Ok(false), |v| {
			v.scalar(&self.path(key), "bool", |v| v.as_bool().ok())
		})
	}

	fn parse<T>(&self, key: &str, parser: fn(&str) -> Option<T>, message: &str) -> Result<T> {
		let path = self.path(key);
		self.required(key)?.string(&path, |s| {
			parser(s).ok_or_else(|| format!("{path}: {message}"))
		})
	}
	fn color(&self, key: &str) -> Result<Color> {
		self.required(key)?.color(&self.path(key))
	}
	fn stroke(&self) -> Result<Stroke> {
		Ok(Stroke {
			color: self.color("stroke")?,
			width: self.default_number("stroke_width", 1.0)?,
		})
	}

	fn optional_stroke(&self) -> Result<Option<Stroke>> {
		if self.get("stroke_width").is_some() && self.get("stroke").is_none() {
			return Err(format!("{}.stroke_width: requires stroke", self.path));
		}
		self.get("stroke").map(|_| self.stroke()).transpose()
	}

	fn item(&self, budget: &mut Budget, fonts: &[Font]) -> Result<Item> {
		let item = self
			.required("kind")?
			.string(&self.path("kind"), |kind| match kind {
				"chart" => self.chart(budget).map(|c| Item::Chart(Box::new(c))),
				"gradient" => self.gradient(),
				"circle" => self.circle(),
				"path" => self.polyline(budget),
				"rect" => {
					self.only(&[
						"kind",
						"x",
						"y",
						"width",
						"height",
						"radius",
						"fill",
						"stroke",
						"stroke_width",
						"opacity",
					])?;
					let stroke = self.optional_stroke()?;
					Ok(Item::Rect(Rect {
						x: self.number("x")?,
						y: self.number("y")?,
						width: self.number("width")?,
						height: self.number("height")?,
						radius: self.default_number("radius", 0.0)?,
						fill: self.get("fill").map(|_| self.color("fill")).transpose()?,
						stroke,
					}))
				}
				"line" => {
					self.only(&[
						"kind",
						"x1",
						"y1",
						"x2",
						"y2",
						"stroke",
						"stroke_width",
						"opacity",
					])?;
					Ok(Item::Line(Line {
						x1: self.number("x1")?,
						y1: self.number("y1")?,
						x2: self.number("x2")?,
						y2: self.number("y2")?,
						stroke: self.stroke()?,
					}))
				}
				"text" => {
					self.only(&[
						"kind", "x", "y", "text", "font", "size", "fill", "anchor", "track",
						"opacity",
					])?;
					let text = self.required("text")?.string(&self.path("text"), |s| {
						budget.text = budget
							.text
							.checked_add(s.len())
							.filter(|&n| n <= MAX_TEXT_BYTES)
							.ok_or_else(|| {
								format!(
									"{}.text: the page has more than {MAX_TEXT_BYTES} bytes of text",
									self.path
								)
							})?;
						Ok(s.to_owned())
					})?;
					Ok(Item::Text(Text {
						x: self.number("x")?,
						y: self.number("y")?,
						text,
						font: self.required("font")?.string(&self.path("font"), |name| {
							Face::parse(name)
								.or_else(|| {
									fonts
										.iter()
										.position(|f| f.name == name)
										.map(|i| Face::Own(i as u8))
								})
								.ok_or_else(|| format!("{}.font: unknown face", self.path))
						})?,
						track: self.default_number("track", 0.0)?,
						size: self.number("size")?,
						fill: self.color("fill")?,
						anchor: if self.get("anchor").is_some() {
							self.parse("anchor", Anchor::parse, "expected start, middle or end")?
						} else {
							Anchor::Start
						},
					}))
				}
				_ => Err(format!(
					"{}.kind: expected rect, line, text, chart, gradient, circle or path",
					self.path
				)),
			})?;
		match self.optional_number("opacity")? {
			None | Some(1.0) => Ok(item),
			Some(alpha) => Ok(Item::Faded(alpha, Box::new(item))),
		}
	}
}

#[cfg(test)]
fn object<const N: usize>(pairs: [(&str, Value); N]) -> Value {
	use rnx::rune::{alloc::String as RuneString, to_value};
	let mut obj = Object::new();
	for (k, v) in pairs {
		obj.insert(RuneString::try_from(k).unwrap(), v).unwrap();
	}
	to_value(obj).unwrap()
}

#[cfg(test)]
mod tests {
	use super::*;
	use rnx::rune::to_value;

	#[test]
	fn a_value_that_is_being_written_is_not_a_wrong_type() {
		let list = to_value([1i64, 2]).unwrap();
		let read = |v: &Value| Input::Vm(v).vector("items", |v| Ok(v.len()));
		assert_eq!(read(&list), Ok(2));
		let writer = list.borrow_mut::<RuneVec>().unwrap();
		assert_eq!(read(&list).unwrap_err(), "items: is being written");
		drop(writer);
		assert_eq!(read(&list), Ok(2));
		assert_eq!(read(&1i64.into()).unwrap_err(), "items: expected Vec");
	}

	#[test]
	fn the_first_unknown_field_in_order_is_named() {
		let one = || Value::from(1i64);
		for pairs in [
			[("zeta", one()), ("beta", one()), ("known", one())],
			[("known", one()), ("beta", one()), ("zeta", one())],
		] {
			let error = Input::Vm(&object(pairs)).object("page", |f| f.only(&["known"]));
			assert_eq!(error.unwrap_err(), "beta: unknown field");
		}
	}
}
