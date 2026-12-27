//! ADR 0508: bins of a histogram and the five numbers of a box.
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
		let mut counts = vec![0; edges.len() - 1];
		for v in &values {
			// edges are exact, so a value on an edge is in the bin above it
			counts[edges.partition_point(|edge| edge <= v) - 1] += 1;
		}
		Ok(Self { edges, counts })
	}
	fn width(sorted: &[f64]) -> Result<Step, String> {
		let (low, high) = (sorted[0], sorted[sorted.len() - 1]);
		let range = Domain::points([low, high].into_iter(), 0.0)?;
		let n = sorted.len() as f64;
		let iqr = quantile(sorted, 0.75) - quantile(sorted, 0.25);
		let rule = if iqr > 0.0 {
			// in this order, since twice the quartiles can overflow
			iqr / n.cbrt() * 2.0
		} else {
			range.span() / (n.log2() + 1.0)
		};
		Ok(Step::near(rule.max(range.span() / DEFAULT_BINS as f64)))
	}
}

#[cfg(test)]
mod tests;
