//! The page counts repeated uses of a column, including packed data (ADR 0508).
use super::zone::zone;
use super::{Budget, Fields, Input, Result, Source, TreeKind, TypeHash, Value, Vector, charge};
use rnx::rune::alloc::String as RuneString;
use rnx_plot_core::{
	Axis, Chart, Color, Column, Kind, Legend, MAX_ACROSS, MAX_CELLS, MAX_COLUMNS, MAX_DATA_BYTES,
	MAX_PARTS, MAX_SERIES, Mark, Middle, Part, Reach, Rule, Scale, Title, Values,
};

impl Fields<'_> {
	pub(super) fn chart(&self, budget: &mut Budget) -> Result<Chart> {
		self.only(&["kind", "x", "y", "width", "height", "data", "figure"])?;
		let path = self.path("figure");
		Ok(Chart {
			x: self.number("x")?,
			y: self.number("y")?,
			width: self.number("width")?,
			height: self.number("height")?,
			data: self
				.required("data")?
				.object(&self.path("data"), |data| data.columns(budget))?,
			figure: self.required("figure")?.vector(&path, |parts| {
				if parts.len() > MAX_PARTS {
					return Err(format!(
						"{path}: {} parts, at most {MAX_PARTS}",
						parts.len()
					));
				}
				let mut out = Vec::with_capacity(parts.len());
				for i in 0..parts.len() {
					let at = format!("{path}[{i}]");
					let part = parts.get(i).map_err(|e| format!("{at}: {e}"))?;
					out.push(part.object(&at, |fields| fields.part(budget))?);
				}
				Ok(out)
			})?,
		})
	}

	fn columns(&self, budget: &mut Budget) -> Result<Vec<Column>> {
		let len = match self.source {
			Source::Vm(obj) => obj.len(),
			Source::Tree(_, node) => node.len(),
		};
		charge(&mut budget.columns, len, MAX_COLUMNS, "columns", self.path)?;
		// Sort borrowed pairs before reading values. Engine iteration order must
		// not determine which bad column is diagnosed first.
		let mut pairs = Vec::with_capacity(len);
		match self.source {
			Source::Vm(obj) => {
				pairs.extend(obj.iter().map(|(key, v)| (key.as_str(), Input::Vm(v))));
			}
			Source::Tree(tree, node) => {
				for i in 0..len {
					let Some((Some(name), id)) = node.child(i) else {
						return Err(format!("{}: missing column name", self.path));
					};
					pairs.push((name, Input::Tree(tree, id)));
				}
			}
		}
		pairs.sort_unstable_by_key(|&(key, _)| key);
		let mut columns = Vec::with_capacity(len);
		for (name, input) in pairs {
			charge(
				&mut budget.data_bytes,
				name.len(),
				MAX_DATA_BYTES,
				"column bytes",
				self.path,
			)?;
			let path = self.path(name);
			let values = input.column(&path, budget)?;
			columns.push(Column {
				name: name.to_owned(),
				values,
			});
		}
		Ok(columns)
	}

	fn packed(&self, budget: &mut Budget) -> Result<Values> {
		self.only(&["kind", "bytes", "validity"])?;
		self.parse("kind", |s| (s == "f64_le").then_some(()), "expected f64_le")?;
		let path = self.path("bytes");
		self.required("bytes")?.bytes(&path, |bytes| {
			let (rows, tail) = bytes.as_chunks::<8>();
			if !tail.is_empty() {
				return Err(format!("{path}: expected a multiple of 8 bytes"));
			}
			charge(&mut budget.cells, rows.len(), MAX_CELLS, "cells", self.path)?;
			let Some(mask) = self.get("validity") else {
				return Ok(decode(rows, None));
			};
			let path = self.path("validity");
			mask.bytes(&path, |bits| {
				let expected = rows.len().div_ceil(8);
				if bits.len() != expected {
					return Err(format!(
						"{path}: expected {expected} bytes for {} rows",
						rows.len()
					));
				}
				Ok(decode(rows, Some(bits)))
			})
		})
	}

	fn colors(&self) -> Result<Vec<Color>> {
		let path = self.path("colors");
		self.required("colors")?.vector(&path, |v| {
			if v.len() > MAX_SERIES {
				return Err(format!("{path}: at most {MAX_SERIES} colors"));
			}
			(0..v.len())
				.map(|i| {
					let at = format!("{path}[{i}]");
					v.get(i).map_err(|e| format!("{at}: {e}"))?.color(&at)
				})
				.collect()
		})
	}

	fn names(&self, budget: &mut Budget) -> Result<Vec<String>> {
		self.only(&["kind", "names"])?;
		self.list("names", MAX_SERIES, budget)
	}

	/// Names, but not more than `most`.
	fn list(&self, key: &str, most: usize, budget: &mut Budget) -> Result<Vec<String>> {
		let path = self.path(key);
		self.required(key)?.vector(&path, |names| {
			if names.len() > most {
				return Err(format!("{path}: at most {most} names"));
			}
			let mut out = Vec::with_capacity(names.len());
			for i in 0..names.len() {
				let at = format!("{path}[{i}]");
				out.push(
					names
						.get(i)
						.map_err(|e| format!("{at}: {e}"))?
						.figure_string(&at, budget)?,
				);
			}
			Ok(out)
		})
	}

	fn part(&self, budget: &mut Budget) -> Result<Part> {
		self.required("kind")?.string(&self.path("kind"), |kind| {
			let mut string = |key: &str| self.required(key)?.figure_string(&self.path(key), budget);
			let mark = match kind {
				"title" => {
					self.only(&["kind", "text", "font_size"])?;
					return Ok(Part::Title(Title {
						text: string("text")?,
						font_size: self.default_number("font_size", 16.0)?,
					}));
				}
				"markers" => {
					self.only(&["kind"])?;
					return Ok(Part::Markers);
				}
				"panel" => {
					self.only(&["kind", "color"])?;
					return Ok(Part::Panel(self.color("color")?));
				}
				"focus" => return self.names(budget).map(Part::Focus),
				"series_order" => return self.names(budget).map(Part::SeriesOrder),
				"palette" => {
					self.only(&["kind", "colors"])?;
					return Ok(Part::Palette(self.colors()?));
				}
				"legend" => {
					self.only(&["kind", "hide", "only"])?;
					return Ok(Part::Legend(Legend {
						only: self.flag("only")?,
						hide: self.flag("hide")?,
					}));
				}
				"x_axis" | "y_axis" => {
					self.only(&[
						"kind",
						"label",
						"bounds",
						"tick_step",
						"scale",
						"zone",
						"tick_every",
						"hide",
						"hide_labels",
					])?;
					let axis = Axis {
						hide_labels: self.flag("hide_labels")?,
						hide: self.flag("hide")?,
						scale: self
							.get("scale")
							.map(|_| {
								self.parse("scale", Scale::parse, "expected linear, log or time")
							})
							.transpose()?,
						label: self.get("label").map(|_| string("label")).transpose()?,
						bounds: self
							.get("bounds")
							.map(|v| v.bounds(&self.path("bounds")))
							.transpose()?,
						tick_step: self.optional_number("tick_step")?,
						zone: self
							.get("zone")
							.map(|_| {
								let name = string("zone")?;
								zone(&name).map_err(|e| format!("{}: {e}", self.path("zone")))
							})
							.transpose()?,
						tick_every: self
							.get("tick_every")
							.map(|_| string("tick_every"))
							.transpose()?,
					};
					return Ok(if kind == "x_axis" {
						Part::XAxis(axis)
					} else {
						Part::YAxis(axis)
					});
				}
				"x_rule" | "y_rule" => {
					self.only(&["kind", "value", "label"])?;
					return Ok(Part::Rule(Rule {
						on_x: kind == "x_rule",
						value: self.number("value")?,
						label: self.get("label").map(|_| string("label")).transpose()?,
					}));
				}
				"path" | "polygon" | "text" | "points" => {
					return self.shapes(kind, budget).map(Part::Shapes);
				}
				_ => self.mark_kind(kind)?,
			};
			let mut optional = |key: &str| self.get(key).map(|_| string(key)).transpose();
			let error = match (
				optional("error")?,
				optional("error_low")?,
				optional("error_high")?,
			) {
				(None, None, None) => None,
				(Some(by), None, None) => Some(Reach::By(by)),
				(None, Some(low), Some(high)) => Some(Reach::Between(low, high)),
				(Some(_), ..) => {
					let path = self.path("error");
					return Err(format!("{path}: cannot go with error_low or error_high"));
				}
				(None, low, _) => {
					let missing = if low.is_none() {
						"error_low"
					} else {
						"error_high"
					};
					return Err(format!("{}: is missing", self.path(missing)));
				}
			};
			let from = optional("from")?;
			let every = optional("every")?;
			let names = optional("names")?;
			let middle = optional("middle")?;
			let lower = match mark {
				Kind::Band => Some(string("lower")?),
				Kind::Candle => Some(string("low")?),
				_ => None,
			};
			let body = match mark {
				Kind::Candle => Some((string("open")?, string("close")?)),
				_ => None,
			};
			let wide = matches!(mark, Kind::Radar { .. } | Kind::Parallel);
			let mut mark = Mark {
				kind: mark,
				error,
				from,
				every,
				totals: Vec::new(),
				lower,
				middle,
				body,
				names,
				trend: self.flag("trend")?,
				columns: Vec::new(),
				maximum: if matches!(mark, Kind::Dial { .. }) {
					Some(string("maximum")?)
				} else {
					None
				},
				x: if wide { String::new() } else { string("x")? },
				y: match mark {
					Kind::Histogram { .. } | Kind::Radar { .. } | Kind::Parallel => String::new(),
					Kind::Band => string("upper")?,
					Kind::Candle => string("high")?,
					_ => string("y")?,
				},
				series: self.get("series").map(|_| string("series")).transpose()?,
				value: match mark {
					Kind::Heatmap { .. } => Some(string("value")?),
					_ => self.get("color").map(|_| string("color")).transpose()?,
				},
				size: if matches!(mark, Kind::Bubble { .. }) {
					Some(string("size")?)
				} else {
					None
				},
			};
			if self.get("totals").is_some() {
				mark.totals = self.list("totals", MAX_SERIES, budget)?;
			}
			if wide {
				mark.columns = self.list("columns", MAX_ACROSS, budget)?;
			}
			Ok(Part::Mark(mark))
		})
	}

	/// The significant digits of the values at bars.
	fn digits(&self, key: &str) -> Result<Option<u32>> {
		self.get(key)
			.map(|v| {
				v.scalar(&self.path(key), "a nonnegative whole number", |v| {
					let n = Input::numeric(v)?;
					(n == f64::from(n as u32)).then_some(n as u32)
				})
			})
			.transpose()
	}

	fn mark_kind(&self, kind: &str) -> Result<Kind> {
		Ok(match kind {
			"line" => {
				self.only(&[
					"kind",
					"x",
					"y",
					"series",
					"stroke_width",
					"point_size",
					"error",
					"error_low",
					"error_high",
				])?;
				Kind::Line {
					stroke_width: self.default_number("stroke_width", 1.0)?,
					point_size: self.optional_number("point_size")?,
				}
			}
			"scatter" => {
				self.only(&[
					"kind",
					"x",
					"y",
					"series",
					"color",
					"point_size",
					"names",
					"trend",
					"error",
					"error_low",
					"error_high",
				])?;
				Kind::Scatter {
					point_size: self.default_number("point_size", 1.0)?,
				}
			}
			"bubble" => {
				self.only(&[
					"kind",
					"x",
					"y",
					"size",
					"series",
					"color",
					"point_size",
					"names",
					"trend",
				])?;
				Kind::Bubble {
					point_size: self.default_number("point_size", 1.0)?,
				}
			}
			"histogram" => {
				self.only(&["kind", "x", "series", "bin_width", "every"])?;
				Kind::Histogram {
					bin_width: self.optional_number("bin_width")?,
				}
			}
			"box" => {
				self.only(&["kind", "x", "y", "series", "bar_width", "category_gap"])?;
				Kind::Box {
					bar_width: self.default_number("bar_width", 0.6)?,
					category_gap: self.default_number("category_gap", 0.0)?,
				}
			}
			"hexbin" => {
				self.only(&["kind", "x", "y", "series", "radius"])?;
				Kind::Hexbin {
					radius: self.default_number("radius", 10.0)?,
				}
			}
			"heatmap" => {
				self.only(&["kind", "x", "y", "value", "diverging", "diverging_at"])?;
				let zero = self.flag("diverging")?;
				let at = self.optional_number("diverging_at")?;
				if zero && at.is_some() {
					return Err(format!(
						"{}: does not go with diverging",
						self.path("diverging_at")
					));
				}
				Kind::Heatmap {
					middle: at.map(Middle::At).or(zero.then_some(Middle::Zero)),
				}
			}
			"fill_between" => {
				self.only(&["kind", "x", "lower", "upper", "middle", "series"])?;
				Kind::Band
			}
			"area" => {
				self.only(&["kind", "x", "y", "series", "percent"])?;
				Kind::Area {
					percent: self.flag("percent")?,
				}
			}
			"pie" => {
				self.only(&["kind", "x", "y", "inside", "percent"])?;
				Kind::Pie {
					inside: self.digits("inside")?,
					percent: self.flag("percent")?,
				}
			}
			"funnel" => {
				self.only(&["kind", "x", "y", "inside", "percent"])?;
				Kind::Funnel {
					inside: self.digits("inside")?,
					percent: self.flag("percent")?,
				}
			}
			"dial" => {
				self.only(&["kind", "x", "y", "maximum", "inside", "percent"])?;
				Kind::Dial {
					inside: self.digits("inside")?,
					percent: self.flag("percent")?,
				}
			}
			"radar" => {
				self.only(&["kind", "columns", "series", "bounds"])?;
				Kind::Radar {
					bounds: self
						.get("bounds")
						.map(|v| v.bounds(&self.path("bounds")))
						.transpose()?,
				}
			}
			"parallel" => {
				self.only(&["kind", "columns", "series"])?;
				Kind::Parallel
			}
			"candlestick" => {
				self.only(&["kind", "x", "open", "high", "low", "close"])?;
				Kind::Candle
			}
			"waterfall" => {
				self.only(&[
					"kind",
					"x",
					"y",
					"totals",
					"bar_width",
					"category_gap",
					"labels",
				])?;
				Kind::Waterfall {
					bar_width: self.default_number("bar_width", 0.9)?,
					category_gap: self.default_number("category_gap", 0.0)?,
					labels: self.digits("labels")?,
				}
			}
			"violin" => {
				self.only(&["kind", "x", "y", "series", "bar_width", "category_gap"])?;
				Kind::Violin {
					bar_width: self.default_number("bar_width", 0.8)?,
					category_gap: self.default_number("category_gap", 0.0)?,
				}
			}
			"bar" => {
				self.only(&[
					"kind",
					"x",
					"y",
					"series",
					"bar_width",
					"category_gap",
					"labels",
					"inside",
					"stacked",
					"percent",
					"from",
					"every",
					"error",
					"error_low",
					"error_high",
				])?;
				Kind::Bar {
					stacked: self.flag("stacked")?,
					percent: self.flag("percent")?,
					bar_width: self.default_number("bar_width", 0.9)?,
					category_gap: self.default_number("category_gap", 0.0)?,
					labels: self.digits("labels")?,
					inside: self.digits("inside")?,
				}
			}
			_ => {
				return Err(format!(
					"{}.kind: expected title, x_axis, y_axis, x_rule, y_rule, palette, markers, panel, focus, series_order, legend, line, fill_between, area, candlestick, pie, funnel, dial, radar, parallel, bar, waterfall, scatter, bubble, histogram, box, violin, hexbin, heatmap, path, polygon, text or points",
					self.path
				));
			}
		})
	}
}

fn decode(rows: &[[u8; 8]], validity: Option<&[u8]>) -> Values {
	let present = |i: usize| validity.is_none_or(|bits| bits[i / 8] & (1 << (i % 8)) != 0);
	let Some(first) = (0..rows.len()).find(|&i| present(i)) else {
		return Values::Missing(rows.len());
	};
	let mut values = vec![None; rows.len()];
	for i in first..rows.len() {
		if present(i) {
			values[i] = Some(f64::from_le_bytes(rows[i]));
		}
	}
	Values::Numbers(values)
}

enum Cell {
	Missing,
	Number(f64),
	Text(String),
}

impl Input<'_> {
	pub(super) fn figure_string(self, path: &str, budget: &mut Budget) -> Result<String> {
		self.string(path, |s| {
			charge(
				&mut budget.figure_bytes,
				s.len(),
				MAX_DATA_BYTES,
				"figure string bytes",
				path,
			)?;
			Ok(s.to_owned())
		})
	}

	fn column(self, path: &str, budget: &mut Budget) -> Result<Values> {
		if self.is_object(path)? {
			self.object(path, |fields| fields.packed(budget))
		} else {
			self.vector(path, |v| v.column(path, budget))
		}
	}

	pub(super) fn bounds(self, path: &str) -> Result<(f64, f64)> {
		self.vector(path, |v| {
			if v.len() != 2 {
				return Err(format!("{path}: expected [low, high]"));
			}
			let end = |i| {
				let at = format!("{path}[{i}]");
				v.get(i).map_err(|e| format!("{at}: {e}"))?.number(&at)
			};
			Ok((end(0)?, end(1)?))
		})
	}

	/// A number, a name or nothing.
	pub(super) fn position(
		self,
		path: &str,
		budget: &mut Budget,
	) -> Result<Option<std::result::Result<f64, String>>> {
		Ok(
			match self.cell(budget).map_err(|e| format!("{path}: {e}"))? {
				Cell::Missing => None,
				Cell::Number(number) => Some(Ok(number)),
				Cell::Text(name) => Some(Err(name)),
			},
		)
	}

	// Keep the numeric path allocation-free. Only the failing row needs a path.
	fn cell(self, budget: &mut Budget) -> std::result::Result<Cell, &'static str> {
		let mut text = |s: &str| {
			if s.len() > MAX_DATA_BYTES - budget.data_bytes {
				return Err("page exceeds the column byte limit");
			}
			budget.data_bytes += s.len();
			Ok(Cell::Text(s.to_owned()))
		};
		let bad = "expected i64, f64, String, () or None";
		let v = match self {
			Self::Vm(v) if v.type_hash() == RuneString::HASH => {
				return text(&v.borrow_string_ref().map_err(|_| bad)?);
			}
			Self::Vm(v) if v.type_hash() == Option::<Value>::HASH => {
				return if v.borrow_ref::<Option<Value>>().is_ok_and(|v| v.is_none()) {
					Ok(Cell::Missing)
				} else {
					Err(bad)
				};
			}
			Self::Vm(v) => v,
			Self::Tree(tree, id) => match Self::checked_node(tree, id)?.kind() {
				TreeKind::String(s) => return text(s),
				TreeKind::Option(false) => return Ok(Cell::Missing),
				TreeKind::Scalar(v) => v,
				_ => return Err(bad),
			},
		};
		if v.type_hash() == <()>::HASH && v.into_unit().is_ok() {
			return Ok(Cell::Missing);
		}
		Self::numeric(v).map(Cell::Number).ok_or(bad)
	}
}

impl Vector<'_> {
	fn column(&self, path: &str, budget: &mut Budget) -> Result<Values> {
		let len = self.len();
		charge(&mut budget.cells, len, MAX_CELLS, "cells", path)?;
		// Delay allocation until the first present value determines the type.
		let mut out = Values::Missing(len);
		for row in 0..len {
			let cell = self
				.get(row)
				.and_then(|v| v.cell(budget))
				.map_err(|e| format!("{path}[{row}]: {e}"))?;
			match (&mut out, cell) {
				(Values::Missing(_), Cell::Number(x)) => {
					let mut values = vec![None; len];
					values[row] = Some(x);
					out = Values::Numbers(values);
				}
				(Values::Missing(_), Cell::Text(x)) => {
					let mut values = vec![None; len];
					values[row] = Some(x);
					out = Values::Strings(values);
				}
				(_, Cell::Missing) => {}
				(Values::Numbers(v), Cell::Number(x)) => v[row] = Some(x),
				(Values::Strings(v), Cell::Text(x)) => v[row] = Some(x),
				(Values::Numbers(_), Cell::Text(_)) => {
					return Err(format!("{path}[{row}]: expected a number in this column"));
				}
				(Values::Strings(_), Cell::Number(_)) => {
					return Err(format!("{path}[{row}]: expected a string in this column"));
				}
			}
		}
		Ok(out)
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use rnx::rune::{runtime::Bytes, to_value};

	use crate::input::object;

	fn read_data(data: &Value, budget: &mut Budget) -> Result<Vec<Column>> {
		Input::Vm(data).object("items[1].data", |fields| fields.columns(budget))
	}

	#[test]
	fn columns_keep_missing_rows_and_infer_type_from_first_value() {
		let missing = to_value(None::<Value>).unwrap();
		let data = object([
			("z", to_value([(), (), ()]).unwrap()),
			(
				"y",
				to_value([
					missing.clone(),
					to_value("red").unwrap(),
					to_value(()).unwrap(),
				])
				.unwrap(),
			),
			(
				"x",
				to_value([missing, 4i64.into(), 2.5f64.into()]).unwrap(),
			),
			("empty", to_value([(); 0]).unwrap()),
		]);
		let cols = read_data(&data, &mut Budget::default()).unwrap();
		assert_eq!(
			cols.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
			["empty", "x", "y", "z"]
		);
		assert_eq!(cols[0].values, Values::Missing(0));
		assert_eq!(
			cols[1].values,
			Values::Numbers(vec![None, Some(4.0), Some(2.5)])
		);
		assert_eq!(
			cols[2].values,
			Values::Strings(vec![None, Some("red".into()), None])
		);
		assert_eq!(cols[3].values, Values::Missing(3));
	}

	#[test]
	fn packed_columns_count_each_use_and_preserve_missing_values() {
		let bytes = Bytes::try_from(
			[1.25f64, -0.0]
				.into_iter()
				.flat_map(f64::to_le_bytes)
				.collect::<Vec<_>>(),
		)
		.unwrap();
		let col = object([
			("kind", to_value("f64_le").unwrap()),
			("bytes", to_value(bytes).unwrap()),
		]);
		let data = object([("x", col)]);
		let mut budget = Budget {
			cells: MAX_CELLS - 4,
			data_bytes: MAX_DATA_BYTES - 3,
			..Budget::default()
		};
		for _ in 0..2 {
			let cols = read_data(&data, &mut budget).unwrap();
			let Values::Numbers(v) = &cols[0].values else {
				panic!()
			};
			assert_eq!(v[0], Some(1.25));
			assert!(v[1].unwrap().is_sign_negative());
		}
		assert_eq!(budget.cells, MAX_CELLS);
		assert_eq!(budget.data_bytes, MAX_DATA_BYTES - 1);
		assert!(
			read_data(&data, &mut budget)
				.unwrap_err()
				.starts_with("items[1].data.x:")
		);
		assert_eq!(decode(&[], None), Values::Missing(0));
		assert_eq!(decode(&[[0; 8]; 2], Some(&[0xfc])), Values::Missing(2));
	}

	#[test]
	fn repeated_figure_strings_are_bounded_before_copying() {
		let title = object([
			("kind", to_value("title").unwrap()),
			("text", to_value("é").unwrap()),
		]);
		let mut budget = Budget {
			figure_bytes: MAX_DATA_BYTES - 4,
			..Budget::default()
		};
		let mut read = || Input::Vm(&title).object("items[2].figure[0]", |p| p.part(&mut budget));
		let expected = Part::Title(Title {
			text: "é".into(),
			font_size: 16.0,
		});
		assert_eq!(read().unwrap(), expected);
		assert_eq!(read().unwrap(), expected);
		assert!(read().unwrap_err().starts_with("items[2].figure[0].text:"));
	}

	#[test]
	fn the_name_of_a_zone_uses_the_figure_budget() {
		let mut budget = Budget {
			figure_bytes: MAX_DATA_BYTES - 6,
			..Budget::default()
		};
		let mut read = |zone: &str| {
			let axis = object([
				("kind", to_value("x_axis").unwrap()),
				("scale", to_value("time").unwrap()),
				("zone", to_value(zone).unwrap()),
			]);
			Input::Vm(&axis).object("items[1].figure[0]", |p| p.part(&mut budget))
		};
		assert!(matches!(read("UTC").unwrap(), Part::XAxis(_)));
		let error = read("UTC+1").unwrap_err();
		assert!(error.contains("figure string bytes"), "{error}");
		assert!(error.starts_with("items[1].figure[0].zone:"), "{error}");
	}

	#[test]
	fn names_use_the_same_figure_budget_across_parts() {
		let names = to_value(["a", "é"]).unwrap();
		let mut budget = Budget {
			figure_bytes: MAX_DATA_BYTES - 5,
			..Budget::default()
		};
		let mut read = |kind: &str| {
			let part = object([("kind", to_value(kind).unwrap()), ("names", names.clone())]);
			Input::Vm(&part).object("items[1].figure[2]", |p| p.part(&mut budget))
		};
		assert!(matches!(read("focus").unwrap(), Part::Focus(_)));
		assert!(
			read("series_order")
				.unwrap_err()
				.starts_with("items[1].figure[2].names[1]:")
		);
	}

	#[test]
	fn repeated_data_charges_cells_keys_and_utf8_bytes_per_chart() {
		let data = object([("x", to_value(["é", ""]).unwrap())]);
		// Start near the limits to exercise the real reader without building a huge VM.
		let mut budget = Budget {
			columns: MAX_COLUMNS - 2,
			cells: MAX_CELLS - 4,
			data_bytes: MAX_DATA_BYTES - 6,
			..Budget::default()
		};
		for _ in 0..2 {
			read_data(&data, &mut budget).unwrap();
		}
		assert_eq!(
			(budget.columns, budget.cells, budget.data_bytes),
			(MAX_COLUMNS, MAX_CELLS, MAX_DATA_BYTES)
		);
		let error = read_data(&data, &mut budget).unwrap_err();
		assert!(error.starts_with("items[1].data:"), "{error}");
		for (cells, data_bytes, path) in [
			(MAX_CELLS - 1, 0, "items[1].data.x:"),
			(0, MAX_DATA_BYTES, "items[1].data:"),
			(0, MAX_DATA_BYTES - 2, "items[1].data.x[0]:"),
		] {
			let mut budget = Budget {
				cells,
				data_bytes,
				..Budget::default()
			};
			let error = read_data(&data, &mut budget).unwrap_err();
			assert!(error.starts_with(path), "{error}");
		}
	}
}
