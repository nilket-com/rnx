//! ADR 0508: bins of a histogram and the five numbers of a box. ADR 0518 A: the
//! density of a violin.
use crate::calendar::{Calendar, DAY, Every, Unit};
use crate::scale::{Domain, Step};

/// At most this many bins if a script sets their width.
pub(crate) const MAX_BINS: usize = 1_000;
/// At most this many otherwise.
const DEFAULT_BINS: usize = 100;

/// The value at a part of the way through sorted values, between the two
/// nearest ranks.
fn quantile(sorted: &[f64], part: f64) -> f64 {
	let rank = part * (sorted.len() - 1) as f64;
	let (low, high) = (sorted[rank.floor() as usize], sorted[rank.ceil() as usize]);
	let (t, span) = (rank.fract(), high - low);
	if span.is_infinite() {
		// two large numbers with different signs
		low * (1.0 - t) + high * t
	} else if t < 0.5 {
		// from the nearer end, so that equal values give that value
		low + span * t
	} else {
		high - span * (1.0 - t)
	}
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Summary {
	pub low: f64,
	pub quartiles: [f64; 3],
	pub high: f64,
	pub outliers: Vec<f64>,
}
impl Summary {
	/// `None` if there are no values.
	pub fn new(mut values: Vec<f64>) -> Option<Self> {
		values.sort_by(f64::total_cmp);
		let (first, last) = (*values.first()?, *values.last()?);
		let quartiles = [0.25, 0.5, 0.75].map(|part| quantile(&values, part));
		let [q1, _, q3] = quartiles;
		let reach = 1.5 * (q3 - q1);
		let inside = |v: &f64| (q1 - reach..=q3 + reach).contains(v);
		// a whisker never ends inside the box
		let low = values.iter().copied().find(inside).unwrap_or(first).min(q1);
		let high = values
			.iter()
			.rev()
			.copied()
			.find(inside)
			.unwrap_or(last)
			.max(q3);
		values.retain(|v| !inside(v));
		Some(Self {
			low,
			quartiles,
			high,
			outliers: values,
		})
	}
}

/// Beyond this many bandwidths a value adds less than one part in 10^17.
const REACH: f64 = 9.0;
/// At least and at most this many places on a curve, besides the median.
const PLACES: (usize, usize) = (128, 1_024);

/// How closely the values of a group lie at each place in their range.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Density {
	pub median: f64,
	/// The density at the median, or 0 if there is no curve.
	pub at_median: f64,
	/// Places from the lowest value to the highest, with the density there.
	/// Empty if all values are equal.
	pub curve: Vec<(f64, f64)>,
}
impl Density {
	/// `None` if there are no values. `unit` is the largest magnitude in all
	/// groups of a figure. Densities are for this unit, so that very
	/// large and very small values do not leave the range of `f64`.
	pub fn new(mut values: Vec<f64>, unit: f64) -> Option<Self> {
		values.sort_by(f64::total_cmp);
		let (low, high) = (*values.first()?, *values.last()?);
		let median = quantile(&values, 0.5);
		let flat = Self {
			median,
			at_median: 0.0,
			curve: Vec::new(),
		};
		if low == high {
			return Some(flat);
		}
		let scaled: Vec<f64> = values.iter().map(|v| v / unit).collect();
		let n = scaled.len() as f64;
		let width = 0.9 * spread(&scaled) * n.powf(-0.2);
		if width < f64::MIN_POSITIVE {
			// next to the other groups these values are equal
			return Some(flat);
		}
		let factor = 1.0 / ((2.0 * std::f64::consts::PI).sqrt() * n * width);
		let density = |place: f64| {
			let from = scaled.partition_point(|v| *v < place - REACH * width);
			let to = scaled.partition_point(|v| *v <= place + REACH * width);
			let sum = scaled[from..to].iter().map(|v| {
				let z = (place - v) / width;
				(-0.5 * z * z).exp()
			});
			factor * sum.sum::<f64>()
		};
		// two places to a bandwidth, so that no peak falls between them
		let steps = 2.0 * (high / unit - low / unit) / width;
		let last = (steps.ceil() as usize).clamp(PLACES.0 - 1, PLACES.1 - 1);
		let mut places: Vec<f64> = (0..=last)
			.map(|i| {
				let t = i as f64 / last as f64;
				(low * (1.0 - t) + high * t).clamp(low, high)
			})
			.collect();
		// the line of the median ends on the curve
		places.insert(places.partition_point(|p| *p < median), median);
		Some(Self {
			median,
			at_median: density(median / unit),
			curve: places.into_iter().map(|p| (p, density(p / unit))).collect(),
		})
	}
	pub fn peak(&self) -> f64 {
		self.curve.iter().map(|p| p.1).fold(0.0, f64::max)
	}
}
/// The standard deviation of a normal distribution with the quartiles of
/// these values, or with their outer tenths if the quartiles are equal. If
/// those are equal too, the standard deviation of the values.
fn spread(sorted: &[f64]) -> f64 {
	for (part, normal) in [(0.25, 1.349), (0.1, 2.563)] {
		let between = quantile(sorted, 1.0 - part) - quantile(sorted, part);
		if between > 0.0 {
			return between / normal;
		}
	}
	// in parts of the range, since the square of a small number can be 0
	let (low, n) = (sorted[0], sorted.len() as f64);
	let range = sorted[sorted.len() - 1] - low;
	if range <= 0.0 {
		return 0.0;
	}
	let parts = || sorted.iter().map(|v| (v - low) / range);
	let mean = parts().sum::<f64>() / n;
	let square = parts().map(|p| (p - mean) * (p - mean)).sum::<f64>() / n;
	range * square.sqrt()
}

/// Neighboring bins: one more edge than counts.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Bins {
	pub edges: Vec<f64>,
	pub counts: Vec<usize>,
}
impl Bins {
	pub fn new(mut values: Vec<f64>, width: Option<f64>) -> Result<Self, String> {
		values.sort_by(f64::total_cmp);
		let (Some(&low), Some(&high)) = (values.first(), values.last()) else {
			return Ok(Self {
				edges: vec![0.0, 1.0],
				counts: vec![0],
			});
		};
		let range = Domain::linear(low, high);
		let edges = match width {
			Some(width) => Step::exact(width)
				.around(range, MAX_BINS)?
				.ok_or_else(|| format!("gives more than {MAX_BINS} bins"))?,
			None => {
				let mut step = Self::width(&values)?;
				// The nearest step may be the smaller one. Near the smallest
				// numbers the edges are rounded, so they are counted themselves.
				loop {
					match step.around(range, DEFAULT_BINS) {
						Ok(Some(edges)) => break edges,
						Ok(None) => step = step.coarser(),
						// the script did not set the step whose edge is past the
						// largest number
						Err(_) => return Err("the range of the values is too large".into()),
					}
				}
			}
		};
		Ok(Self::count(edges, &values))
	}
	/// The same for moments, in periods of a calendar.
	pub fn moments(
		mut values: Vec<f64>,
		calendar: &Calendar,
		every: Option<Every>,
	) -> Result<(Self, Every), String> {
		values.sort_by(f64::total_cmp);
		let day = Every {
			unit: Unit::Day,
			n: 1,
		};
		let (Some(&low), Some(&high)) = (values.first(), values.last()) else {
			let edges = vec![0.0, DAY];
			return Ok((Self::count(edges, &[]), every.unwrap_or(day)));
		};
		let (edges, every) = match every {
			Some(every) => {
				let edges = calendar.edges(every, low, high, MAX_BINS)?;
				let edges = edges.ok_or_else(|| format!("gives more than {MAX_BINS} bins"))?;
				(edges, every)
			}
			None if low == high => {
				let edges = calendar.edges(day, low, high, 1)?;
				(edges.expect("one day"), day)
			}
			None => {
				let mut every = Every::nearest(Self::rule(&values, high - low));
				loop {
					if let Some(edges) = calendar.edges(every, low, high, DEFAULT_BINS)? {
						break (edges, every);
					}
					every = every.coarser().expect("a hundred steps fill the calendar");
				}
			}
		};
		let edges = edges.into_iter().map(|edge| edge as f64).collect();
		Ok((Self::count(edges, &values), every))
	}
	fn count(edges: Vec<f64>, values: &[f64]) -> Self {
		let mut counts = vec![0; edges.len() - 1];
		for v in values {
			// edges are exact, so a value on an edge is in the bin above it
			counts[edges.partition_point(|edge| edge <= v) - 1] += 1;
		}
		Self { edges, counts }
	}
	fn width(sorted: &[f64]) -> Result<Step, String> {
		let ends = [sorted[0], sorted[sorted.len() - 1]];
		let range = Domain::points(ends.into_iter(), 0.0)?;
		Ok(Step::near(Self::rule(sorted, range.span())))
	}
	/// About how wide the bins of a range with this span should be.
	fn rule(sorted: &[f64], span: f64) -> f64 {
		let n = sorted.len() as f64;
		let iqr = quantile(sorted, 0.75) - quantile(sorted, 0.25);
		let rule = if iqr > 0.0 {
			// in this order, since twice the quartiles can overflow
			iqr / n.cbrt() * 2.0
		} else {
			span / (n.log2() + 1.0)
		};
		rule.max(span / DEFAULT_BINS as f64)
	}
}

#[cfg(test)]
mod tests;
