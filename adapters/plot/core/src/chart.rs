//! ADR 0508: the data and the figure of a chart, as a script gives them.

use crate::{Anchor, Color, Stroke};
use jiff::tz::TimeZone;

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
	/// Numbers are moments: milliseconds since 1970 in UTC.
	Time,
}
impl Scale {
	pub fn parse(name: &str) -> Option<Self> {
		match name {
			"linear" => Some(Self::Linear),
			"log" => Some(Self::Log),
			"time" => Some(Self::Time),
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
	/// The zone of the ticks and the labels of moments. UTC if there is none.
	pub zone: Option<TimeZone>,
	/// An amount and a unit from one tick to the next, such as `3 months`.
	pub tick_every: Option<String>,
	/// Without ticks, labels and grid lines.
	pub hide: bool,
	/// With grid lines, and without labels.
	pub hide_labels: bool,
}

/// The value in the middle of the colors of a heatmap.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Middle {
	/// Zero if it lies between the values, and halfway between them otherwise.
	Zero,
	/// This number, which must lie between the values.
	At(f64),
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
		/// Significant digits of the value of each segment of a stack, or of
		/// its share, inside the segment where it fits.
		inside: Option<u32>,
		/// Series share one slot, with a separate total on each side of zero.
		stacked: bool,
		/// Nonnegative shares of each category. Requires stacking.
		percent: bool,
	},
	/// Changes of a running total, each a bar from the total before it to the
	/// one after it. Fractions of a slot and of a band, 0.9 and 0 by default.
	Waterfall {
		bar_width: f64,
		category_gap: f64,
		/// Significant digits of the change, or of the total, at each bar.
		labels: Option<u32>,
	},
	/// The area between two numbers at each x, which increase in a series.
	/// `y` is the column of the upper one.
	Band,
	/// The numbers of each series on those of the series before it, from
	/// zero. The rows may have any order.
	Area {
		/// Shares of the total at each x.
		percent: bool,
	},
	/// The parts of a total, from the names on x and the numbers on y. A
	/// figure with a pie has no other mark and no axes.
	Pie {
		/// Significant digits of the value or the share in each slice.
		inside: Option<u32>,
		/// Write shares in the slices. Requires `inside`.
		percent: bool,
	},
	/// Each row as a closed line around a center, with an axis for each of the
	/// columns. `x` and `y` are not read. A figure with a radar has no other
	/// mark and no axes.
	Radar {
		/// The numbers at the center and at the rim. Without them each column
		/// has a range of its own.
		bounds: Option<(f64, f64)>,
	},
	/// Each row as a line across upright axes, one for each of the columns.
	/// `x` and `y` are not read. It has the figure for itself too.
	Parallel,
	/// What is left of the first number from stage to stage, from the names
	/// on x and the numbers on y. It has no axes either.
	Funnel {
		/// Significant digits of the value or the share of each stage.
		inside: Option<u32>,
		/// Write shares of the first stage. Requires `inside`.
		percent: bool,
	},
	/// The part of its own maximum that each number reaches, from the names on
	/// x and the numbers on y. It has no axes either.
	Dial {
		/// Significant digits of the value or the share of each ring.
		inside: Option<u32>,
		/// Write shares of the maximum. Requires `inside`.
		percent: bool,
	},
	/// The opening, highest, lowest and closing price at each x, which
	/// increases. `y` is the column of the highest one.
	Candle,
	/// Counts of the numbers on x. Its `y` is no column but the label. On an
	/// axis of moments the bins are periods, and `bin_width` is for numbers.
	Histogram { bin_width: Option<f64> },
	/// Fractions of a slot and of a band, 0.6 and 0 by default.
	Box { bar_width: f64, category_gap: f64 },
	/// Fractions of a slot and of a band, 0.8 and 0 by default.
	Violin { bar_width: f64, category_gap: f64 },
	/// Counts of points in hexagons of this radius in page units, 10 by
	/// default. It is the only mark of its figure.
	Hexbin { radius: f64 },
	/// A cell for each pair of names, colored by the value of its row. It is
	/// the only mark of its figure. The colors go from the lowest to the
	/// highest value, and over the middle if there is one.
	Heatmap { middle: Option<Middle> },
	/// A factor of a radius of 3 page units, 1 by default.
	Scatter { point_size: f64 },
	/// Circles that show the numbers of a column by their size. A factor of a
	/// radius from 2 to 30 page units, 1 by default.
	Bubble { point_size: f64 },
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
	/// The column of numbers that the colors show. A heatmap needs one, and a
	/// scatter and a bubble can have one. Such a mark is the only one of its
	/// figure.
	pub value: Option<String>,
	/// The column that the size of a bubble shows. Other marks have none.
	pub size: Option<String>,
	/// The error bars of a line, a scatter or a bar without a stack. Other
	/// marks have none.
	pub error: Option<Reach>,
	/// The column of the numbers where bars start, in the place of zero. A
	/// stack has none, nor have other marks.
	pub from: Option<String>,
	/// The period of the calendar that each bar or bin covers, as an amount
	/// and a unit such as `1 month`. Bars need it to stand at moments. Other
	/// marks have none.
	pub every: Option<String>,
	/// The names where a waterfall shows its total in the place of a change.
	/// Other marks have none.
	pub totals: Vec<String>,
	/// The column of the lower number of a band or the lowest of a candle,
	/// which both need, and of a line in a band. Other marks have none.
	pub lower: Option<String>,
	pub middle: Option<String>,
	/// The columns where the body of a candle opens and closes. Only a candle
	/// has them, and it needs them.
	pub body: Option<(String, String)>,
	/// The column of the names that stand beside points. Only a scatter and a
	/// bubble have them, and at most 500.
	pub names: Option<String>,
	/// A straight line through the points of each series. Only a scatter and
	/// a bubble have it.
	pub trend: bool,
	/// The columns of a radar, from 3 to 12, or of parallel axes, from 2 to
	/// 12. Other marks have none.
	pub columns: Vec<String>,
	/// The column of the numbers where the rings of a dial are full. Only a
	/// dial has it, and it needs it.
	pub maximum: Option<String>,
}

/// The columns of the error bars of a mark.
#[derive(Clone, Debug, PartialEq)]
pub enum Reach {
	/// How far they go to both sides of the value.
	By(String),
	/// Where they end, on the axis of the value.
	Between(String, String),
}

/// A line across the plot at a value of an axis.
#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
	/// Whether the value lies on the x axis, so that the line is upright.
	pub on_x: bool,
	pub value: f64,
	pub label: Option<String>,
}

/// A position on an axis.
#[derive(Clone, Debug, PartialEq)]
pub enum Place {
	/// A number of the axis.
	Number(f64),
	/// A name of the axis and a part of its band, from the middle and in the
	/// direction in which the names are read.
	Name(String, f64),
	/// A part of the plot, from its left or lower edge. It does not count for
	/// the range of the axis.
	Part(f64),
}

/// One value for all shapes of a part, or one for each.
#[derive(Clone, Debug, PartialEq)]
pub enum Each<T> {
	All(T),
	One(Vec<T>),
}

/// What a script draws between the axes. Sizes are in page units.
#[derive(Clone, Debug, PartialEq)]
pub enum Form {
	/// A line through the positions of each piece.
	Path {
		/// 1.5 by default.
		width: f64,
		dashed: bool,
		/// A head at the end of each piece.
		arrow: bool,
	},
	/// An area around the positions of each piece.
	Polygon {
		filled: bool,
		/// An edge of this color and width.
		edge: Option<Stroke>,
	},
	/// A text at each position.
	Text {
		texts: Vec<String>,
		/// 11 by default.
		size: f64,
		bold: bool,
		anchor: Anchor,
		/// From the position to the middle of the text, to the right and
		/// downward.
		shift: (f64, f64),
		/// An arrow from the text to its position.
		arrow: bool,
	},
	/// A point at each position.
	Points {
		/// The number of a shape of `Markers`. Every other number is a circle.
		shape: usize,
		/// A factor of a radius of 3.
		size: f64,
	},
}

/// Shapes at positions of the axes. They take no column and no series.
#[derive(Clone, Debug, PartialEq)]
pub struct Shapes {
	pub form: Form,
	/// A path and a polygon end where one of the two is missing, and the next
	/// position begins another piece.
	pub x: Vec<Option<Place>>,
	pub y: Vec<Option<Place>>,
	/// The ink of the plot if there is none. One for each piece or position.
	pub color: Option<Each<Color>>,
	pub opacity: f64,
}

// a figure has few parts, so the size of a mark does not matter
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq)]
pub enum Part {
	Title(Title),
	XAxis(Axis),
	YAxis(Axis),
	Mark(Mark),
	Rule(Rule),
	Shapes(Shapes),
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
