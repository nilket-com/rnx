//! ADR 0508: the data and the figure of a chart, as a script gives them.

use crate::Color;

/// The values of one column. `None` is a missing value.
#[derive(Clone, Debug, PartialEq)]
pub enum Values {
	Numbers(Vec<Option<f64>>),
	Strings(Vec<Option<String>>),
	/// A column of this length without one value, so without a type.
	Missing(usize),
}
impl Values {
	pub fn len(&self) -> usize {
		match self {
			Values::Numbers(v) => v.len(),
			Values::Strings(v) => v.len(),
			Values::Missing(n) => *n,
		}
	}
	pub fn is_empty(&self) -> bool {
		self.len() == 0
	}
}

#[derive(Clone, Debug, PartialEq)]
pub struct Column {
	pub name: String,
	pub values: Values,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scale {
	Linear,
	/// Positions follow the logarithm of a value, so values are positive.
	Log,
}
impl Scale {
	pub fn parse(name: &str) -> Option<Self> {
		match name {
			"linear" => Some(Self::Linear),
			"log" => Some(Self::Log),
			_ => None,
		}
	}
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Axis {
	/// Linear if there is none. An axis of categories must have none.
	pub scale: Option<Scale>,
	/// The name of the field if there is none.
	pub label: Option<String>,
	pub bounds: Option<(f64, f64)>,
	pub tick_step: Option<f64>,
	/// Without ticks, labels and grid lines.
	pub hide: bool,
	/// With grid lines, and without labels.
	pub hide_labels: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
	/// A factor of a stroke of 2 page units, 1 by default.
	Line {
		stroke_width: f64,
		/// Points on the line, with the factor of a scatter. None by default.
		point_size: Option<f64>,
	},
	/// Fractions of a slot and of a band, 0.9 and 0 by default.
	Bar {
		bar_width: f64,
		category_gap: f64,
		/// Significant digits of the value at the end of a bar.
		labels: Option<u32>,
		/// Series share one slot, with a separate total on each side of zero.
		stacked: bool,
		/// Nonnegative shares of each category. Requires stacking.
		percent: bool,
	},
	/// Counts of the numbers on x. Its `y` is no column but the label.
	Histogram { bin_width: Option<f64> },
	/// Fractions of a slot and of a band, 0.6 and 0 by default.
	Box { bar_width: f64, category_gap: f64 },
	/// A factor of a radius of 3 page units, 1 by default.
	Scatter { point_size: f64 },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Title {
	pub text: String,
	/// 16 by default.
	pub font_size: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Legend {
	pub hide: bool,
	/// Draw the title and the legend, and no plot.
	pub only: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
	pub kind: Kind,
	pub x: String,
	pub y: String,
	pub series: Option<String>,
}

/// A line across the plot at a value of an axis.
#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
	/// Whether the value lies on the x axis, so that the line is upright.
	pub on_x: bool,
	pub value: f64,
	pub label: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Part {
	Title(Title),
	XAxis(Axis),
	YAxis(Axis),
	Mark(Mark),
	Rule(Rule),
	/// Colors in series order.
	Palette(Vec<Color>),
	Legend(Legend),
	/// A shape for the points of each series, in series order.
	Markers,
	/// The names of all series in their order, with or without rows.
	SeriesOrder(Vec<String>),
	/// Series that are drawn heavier, and over the others of their mark.
	Focus(Vec<String>),
	/// The color behind the plot.
	Panel(Color),
}

/// The parts keep their order, since an error names a part by its index.
#[derive(Clone, Debug, PartialEq)]
pub struct Chart {
	pub x: f64,
	pub y: f64,
	pub width: f64,
	pub height: f64,
	pub data: Vec<Column>,
	pub figure: Vec<Part>,
}
