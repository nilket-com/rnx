//! Domains, ticks and tick labels of linear and logarithmic axes.
//!
//! A tick is a whole number times a power of ten. Its value is the nearest
//! `f64` to that decimal and its label is written from the same digits, so
//! neither collects rounding errors.
use crate::MAX_TICKS;
use crate::calendar::DAY;

/// A span below this part of its magnitude counts as constant. It keeps
/// tick numbers far below 2^53.
const NARROW: f64 = 1e-12;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Domain {
	pub low: f64,
	pub high: f64,
	/// Both ends are positive if this is set.
	pub log: bool,
}
/// The natural logarithm of `a / b`, exact enough for close numbers and
/// without a quotient that overflows for distant ones.
pub(crate) fn ln_ratio(a: f64, b: f64) -> f64 {
	let change = (a - b) / b;
	if change.abs() < 0.5 {
		change.ln_1p()
	} else {
		a.ln() - b.ln()
	}
}
impl Domain {
	pub const UNIT: Domain = Domain::linear(0.0, 1.0);
	/// The range of a logarithmic axis without values.
	pub const LOG: Domain = Domain {
		low: 1.0,
		high: 10.0,
		log: true,
	};
	/// The range of an axis of moments without values.
	pub const DAY: Domain = Domain::linear(0.0, DAY);
	pub const fn linear(low: f64, high: f64) -> Self {
		Self {
			low,
			high,
			log: false,
		}
	}
	fn new(low: f64, high: f64) -> Result<Self, &'static str> {
		if (high - low).is_finite() {
			Ok(Self::linear(low, high))
		} else {
			Err("the range of the values is too large")
		}
	}
	fn narrow(low: f64, high: f64) -> bool {
		high - low < NARROW * low.abs().max(high.abs())
	}
	pub fn span(self) -> f64 {
		self.high - self.low
	}
	/// 0 at the low end and 1 at the high end.
	pub fn at(self, v: f64) -> f64 {
		if !self.log {
			(v - self.low) / self.span()
		} else if v == self.high {
			1.0
		} else {
			ln_ratio(v, self.low) / ln_ratio(self.high, self.low)
		}
	}
	/// Where bars start.
	pub fn base(self) -> f64 {
		if self.log { self.low } else { 0.0 }
	}
	/// The logarithmic range of positive points, with `pad` of its length on
	/// both sides.
	pub fn log_points(values: impl Iterator<Item = f64>, pad: f64) -> Result<Self, &'static str> {
		let (low, high) = match extent(values) {
			None => (1.0, 10.0),
			Some((low, high)) if Self::narrow(low, high) || low == high => {
				(low / 10.0, high * 10.0)
			}
			Some((low, high)) => {
				let by = (ln_ratio(high, low) * pad).exp();
				(low / by, high * by)
			}
		};
		if low > 0.0 && high.is_finite() {
			Ok(Self {
				low,
				high,
				log: true,
			})
		} else {
			Err("the range of the values leaves no room at its ends; set bounds")
		}
	}
	/// The logarithmic range that a script sets.
	pub fn log_bounds(low: f64, high: f64) -> Result<Self, &'static str> {
		let domain = Self::bounds(low, high)?;
		if low <= 0.0 {
			return Err("must be positive on a logarithmic axis");
		}
		Ok(Self {
			log: true,
			..domain
		})
	}
	/// The range of points, with `pad` of the span on both sides.
	pub fn points(values: impl Iterator<Item = f64>, pad: f64) -> Result<Self, &'static str> {
		let Some((low, high)) = extent(values) else {
			return Ok(Self::UNIT);
		};
		let by = if low == high || Self::narrow(low, high) {
			(low.abs().max(high.abs()) * 0.05).max(1.0)
		} else {
			Self::new(low, high)?.span() * pad
		};
		Self::new(low - by, high + by)
	}
	/// The same for moments. One moment alone gets a day on both sides, and
	/// none the first day of 1970.
	pub fn moments(values: impl Iterator<Item = f64>, pad: f64) -> Result<Self, &'static str> {
		let Some((low, high)) = extent(values) else {
			return Ok(Self::DAY);
		};
		let by = if high - low < 1.0 {
			DAY
		} else {
			(high - low) * pad
		};
		Self::new(low - by, high + by)
	}
	/// The range of bars. It always holds zero.
	pub fn bars(values: impl Iterator<Item = f64>) -> Result<Self, &'static str> {
		let (low, high) = extent(values).unwrap_or((0.0, 0.0));
		let (low, high) = (low.min(0.0), high.max(0.0));
		if low == high {
			return Ok(Self::UNIT);
		}
		Self::new(low * 1.1, high * 1.1)
	}
	/// The range that a script sets.
	pub fn bounds(low: f64, high: f64) -> Result<Self, &'static str> {
		if !low.is_finite() || !high.is_finite() {
			return Err("must be two finite numbers");
		}
		if low >= high {
			return Err("the first number must be smaller than the second");
		}
		if Self::narrow(low, high) {
			return Err("the two numbers are too close to each other");
		}
		Self::new(low, high).map_err(|_| "the two numbers are too far apart")
	}
}
fn extent(values: impl Iterator<Item = f64>) -> Option<(f64, f64)> {
	values.fold(None, |range, v| {
		let (low, high) = range.unwrap_or((v, v));
		Some((low.min(v), high.max(v)))
	})
}

/// The nearest `f64` to `n` times ten to the power of `exponent`.
fn decimal(n: i128, exponent: i32) -> f64 {
	format!("{n}e{exponent}")
		.parse()
		.expect("a decimal number is an f64")
}

/// `digits` times ten to the power of `exponent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Step {
	digits: i128,
	exponent: i32,
}
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Tick {
	pub value: f64,
	pub label: String,
}
impl Step {
	/// The shortest decimal that reads back as `v`, which is positive.
	pub fn exact(v: f64) -> Self {
		let text = format!("{v:e}");
		let (mantissa, exponent) = text.split_once('e').expect("an exponent");
		let decimals = mantissa.split_once('.').map_or(0, |(_, d)| d.len());
		Self {
			digits: mantissa.replace('.', "").parse().expect("digits"),
			exponent: exponent.parse::<i32>().expect("an exponent") - decimals as i32,
		}
	}
	/// The step nearest to a fifth of the span.
	pub fn nearest(span: f64) -> Self {
		Self::near(span / 5.0)
	}
	/// 1, 2 or 5 times a power of ten: the nearest to a width by ratio, the
	/// larger one on a tie.
	pub fn near(width: f64) -> Self {
		// a width can have been rounded to 0 or to infinity
		let goal = width.clamp(f64::from_bits(1), f64::MAX).log10();
		let distance = |s: &Self| ((s.digits as f64).log10() + f64::from(s.exponent) - goal).abs();
		let mut best = Self {
			digits: 5,
			exponent: goal.floor() as i32 - 1,
		};
		let mut next = best;
		for _ in 0..6 {
			next = next.coarser();
			if distance(&next) <= distance(&best) {
				best = next;
			}
		}
		best
	}
	/// The next larger step out of 1, 2 and 5 times a power of ten.
	pub fn coarser(self) -> Self {
		let (digits, exponent) = match self.digits {
			1 => (2, self.exponent),
			2 => (5, self.exponent),
			_ => (1, self.exponent + 1),
		};
		Self { digits, exponent }
	}
	pub fn larger_than(self, span: f64) -> bool {
		decimal(self.digits, self.exponent) > span
	}
	/// The number of the first multiple that is not below `low`, which has to be
	/// `countable`. `step` is the value of this step.
	fn first(self, low: f64, step: f64) -> i128 {
		// The quotient is an estimate only: a very small step is itself rounded.
		// Close in on the first multiple inside by comparing exact decimals.
		let inside = |n: i128| decimal(n * self.digits, self.exponent) >= low;
		let estimate = (low / step).ceil() as i128;
		let mut by = 1;
		while inside(estimate - by) {
			by *= 2;
		}
		let mut below = estimate - by;
		by = 1;
		while !inside(estimate + by) {
			by *= 2;
		}
		let mut n = estimate + by;
		while n - below > 1 {
			let middle = below + (n - below) / 2;
			if inside(middle) {
				n = middle;
			} else {
				below = middle;
			}
		}
		n
	}
	/// Whether the numbers of the multiples in a domain can be counted. From
	/// number 2^53 on, a step is smaller than the distance between two
	/// neighboring `f64`, and larger numbers would leave their integers. Below
	/// it two multiples can still be one `f64`, which the callers check.
	fn countable(self, domain: Domain, step: f64) -> Result<(), String> {
		if domain.low.abs().max(domain.high.abs()) / step < 2f64.powi(53) {
			Ok(())
		} else {
			Err("is too small for numbers of this size".into())
		}
	}
	/// How often it fits in a span, about.
	pub fn count(self, span: f64) -> f64 {
		span / decimal(self.digits, self.exponent)
	}
	/// Multiples from the last one that is not above the domain's low end to
	/// the first one above its high end. `None` if there are more than `most`
	/// between them.
	pub fn around(self, domain: Domain, most: usize) -> Result<Option<Vec<f64>>, String> {
		if !domain.span().is_finite() {
			return Err("the range of the values is too large".into());
		}
		if self.count(domain.span()) >= most as f64 {
			return Ok(None);
		}
		let step = decimal(self.digits, self.exponent);
		self.countable(domain, step)?;
		let mut n = self.first(domain.low, step);
		if decimal(n * self.digits, self.exponent) > domain.low {
			n -= 1;
		}
		let mut edges = vec![decimal(n * self.digits, self.exponent)];
		while edges[edges.len() - 1] <= domain.high {
			if edges.len() > most {
				return Ok(None);
			}
			n += 1;
			let edge = decimal(n * self.digits, self.exponent);
			if edge <= edges[edges.len() - 1] {
				return Err("is too small for numbers of this size".into());
			}
			edges.push(edge);
		}
		if edges.iter().all(|edge| edge.is_finite()) {
			Ok(Some(edges))
		} else {
			Err("reaches past the largest number".into())
		}
	}
	/// Every multiple inside the closed domain.
	pub fn ticks(self, domain: Domain) -> Result<Vec<Tick>, String> {
		let step = decimal(self.digits, self.exponent);
		// infinite if the step rounds to 0
		let count = domain.span() / step;
		if count >= MAX_TICKS as f64 {
			return Err(format!("gives more than {MAX_TICKS} ticks"));
		}
		self.countable(domain, step)?;
		let mut n = self.first(domain.low, step);
		let mut units = Vec::new();
		let mut values: Vec<f64> = Vec::new();
		loop {
			let unit = n * self.digits;
			let value = decimal(unit, self.exponent);
			if value > domain.high {
				break;
			}
			if value >= domain.low {
				if values.last().is_some_and(|last| *last >= value) {
					return Err("is too small for numbers of this size".into());
				}
				if values.len() == MAX_TICKS {
					return Err(format!("gives more than {MAX_TICKS} ticks"));
				}
				units.push(unit);
				values.push(value);
			}
			n += 1;
		}
		let labels = if domain.log {
			let numbers: Vec<_> = units.iter().map(|u| (*u, self.exponent)).collect();
			shortest(&numbers)
		} else {
			labels(&units, self.exponent)
		};
		Ok(values
			.into_iter()
			.zip(labels)
			.map(|(value, label)| Tick { value, label })
			.collect())
	}
}

/// The ticks of a logarithmic axis: numbers as digits and a power of ten.
pub(crate) struct LogTicks {
	/// Powers of ten, or multiples by 1, 2 and 5 if there are few powers.
	first: Vec<(i128, i32)>,
	/// What is left when `first` does not fit, before it is thinned.
	kept: Vec<(i128, i32)>,
}
impl LogTicks {
	/// `None` if fewer than two such numbers lie in the domain.
	pub fn new(domain: Domain) -> Option<Self> {
		let from = domain.low.log10().floor() as i32 - 1;
		let to = domain.high.log10().ceil() as i32 + 1;
		let inside = |digits: &[i128]| {
			let mut last = 0.0;
			let mut list = Vec::new();
			for exponent in from..=to {
				for &d in digits {
					let value = decimal(d, exponent);
					// two decimals can round to one very small number
					if value > last && (domain.low..=domain.high).contains(&value) {
						last = value;
						list.push((d, exponent));
					}
				}
			}
			list
		};
		let powers = inside(&[1]);
		let first = if powers.len() >= 4 {
			powers.clone()
		} else {
			inside(&[1, 2, 5])
		};
		let kept = if powers.len() >= 2 {
			powers
		} else {
			first.clone()
		};
		(first.len() >= 2).then_some(Self { first, kept })
	}
	/// Whole sets of ticks, from the most to the fewest.
	pub fn sets(&self) -> impl Iterator<Item = Vec<Tick>> + '_ {
		let all = (self.kept.len() < self.first.len()).then_some(1);
		let thinner = 2..self.kept.len();
		std::iter::once(self.first.clone())
			.chain(
				all.into_iter()
					.chain(thinner)
					.map(|by| self.kept.iter().copied().step_by(by).collect::<Vec<_>>()),
			)
			.map(|set| ticks(&set))
	}
}
fn ticks(numbers: &[(i128, i32)]) -> Vec<Tick> {
	numbers
		.iter()
		.zip(shortest(numbers))
		.map(|((digits, exponent), label)| Tick {
			value: decimal(*digits, *exponent),
			label,
		})
		.collect()
}
/// The two ends of a domain, where nothing rounder is inside.
pub(crate) fn ends(domain: Domain) -> Vec<Tick> {
	let ends = [domain.low, domain.high].map(|v| {
		let Step { digits, exponent } = Step::exact(v);
		(digits, exponent)
	});
	ticks(&ends)
}
/// Labels of positive numbers with the decimals that each needs. One very
/// small or large number makes all of them scientific.
fn shortest(numbers: &[(i128, i32)]) -> Vec<String> {
	let numbers: Vec<(i128, i32, i32)> = numbers
		.iter()
		.map(|&(mut digits, mut exponent)| {
			while digits % 10 == 0 {
				digits /= 10;
				exponent += 1;
			}
			(digits, exponent, digits.ilog10() as i32 + exponent)
		})
		.collect();
	let scientific = numbers.iter().any(|n| !(-3..7).contains(&n.2));
	let grouped = numbers.iter().any(|n| n.2 >= 4);
	numbers
		.into_iter()
		.map(|(digits, exponent, power)| {
			if scientific {
				let decimals = (power - exponent) as usize;
				format!("{}e{power}", fixed(digits, decimals, false))
			} else if exponent >= 0 {
				fixed(digits * 10i128.pow(exponent as u32), 0, grouped)
			} else {
				fixed(digits, -exponent as usize, grouped)
			}
		})
		.collect()
}

/// A number with this many significant digits, without trailing zeros.
pub(crate) fn significant(v: f64, digits: usize) -> String {
	let rounded: f64 = format!("{v:.*e}", digits - 1)
		.parse()
		.expect("a number reads back");
	if rounded == 0.0 {
		return "0".into();
	}
	let rounded = if rounded.is_finite() { rounded } else { v };
	let Step { digits, exponent } = Step::exact(rounded.abs());
	let label = shortest(&[(digits, exponent)]).remove(0);
	if v < 0.0 { format!("-{label}") } else { label }
}

/// `unit` with its last `decimals` digits behind a point, and commas between
/// thousands if `grouped`.
fn fixed(unit: i128, decimals: usize, grouped: bool) -> String {
	let digits = format!("{:0>1$}", unit.unsigned_abs(), decimals + 1);
	let (whole, part) = digits.split_at(digits.len() - decimals);
	let mut out = String::from(if unit < 0 { "-" } else { "" });
	for (i, c) in whole.chars().enumerate() {
		if grouped && i > 0 && (whole.len() - i) % 3 == 0 {
			out.push(',');
		}
		out.push(c);
	}
	if decimals > 0 {
		out.push('.');
		out.push_str(part);
	}
	out
}
/// All labels of an axis have the same number of decimals and one style.
fn labels(units: &[i128], exponent: i32) -> Vec<String> {
	let largest = units.iter().map(|u| u.unsigned_abs()).max().unwrap_or(0);
	if largest == 0 {
		return vec!["0".into(); units.len()];
	}
	// the power of ten of the first digit of the largest label
	let power = largest.ilog10() as i32 + exponent;
	units
		.iter()
		.map(|&unit| {
			if unit == 0 {
				"0".into()
			} else if !(-3..7).contains(&power) {
				let decimals = (power - exponent) as usize;
				format!("{}e{power}", fixed(unit, decimals, false))
			} else if exponent >= 0 {
				fixed(unit * 10i128.pow(exponent as u32), 0, power >= 4)
			} else {
				fixed(unit, -exponent as usize, power >= 4)
			}
		})
		.collect()
}

#[cfg(test)]
mod tests {
	use super::*;

	fn of(low: f64, high: f64, step: Step) -> Vec<String> {
		let ticks = step.ticks(Domain::linear(low, high)).unwrap();
		ticks.into_iter().map(|t| t.label).collect()
	}
	fn auto(low: f64, high: f64) -> Vec<String> {
		of(low, high, Step::nearest(high - low))
	}

	#[test]
	fn automatic_steps_are_1_2_or_5() {
		assert_eq!(auto(2.0, 46.0), ["10", "20", "30", "40"]);
		assert_eq!(auto(0.0, 44.0), ["0", "10", "20", "30", "40"]);
		assert_eq!(auto(0.0, 88.0), ["0", "20", "40", "60", "80"]);
		assert_eq!(auto(0.0, 24.0), ["0", "5", "10", "15", "20"]);
		assert_eq!(
			auto(-0.3, 0.3),
			["-0.3", "-0.2", "-0.1", "0", "0.1", "0.2", "0.3"]
		);
	}

	#[test]
	fn labels_share_a_style() {
		assert_eq!(
			auto(2019.0, 2024.0),
			["2019", "2020", "2021", "2022", "2023", "2024"]
		);
		assert_eq!(
			auto(0.0, 60_000.0),
			[
				"0", "10,000", "20,000", "30,000", "40,000", "50,000", "60,000"
			]
		);
		assert_eq!(auto(0.0, 2.2e7), ["0", "0.5e7", "1.0e7", "1.5e7", "2.0e7"]);
		assert_eq!(
			auto(0.0, 5e-4),
			["0", "1e-4", "2e-4", "3e-4", "4e-4", "5e-4"]
		);
		assert_eq!(
			auto(-0.002, 0.003),
			["-0.002", "-0.001", "0", "0.001", "0.002", "0.003"]
		);
	}

	#[test]
	fn decimal_endpoints_are_inside() {
		// 0.3 / 0.1 is 2.9999999999999996
		assert_eq!(of(0.0, 0.3, Step::exact(0.1)), ["0", "0.1", "0.2", "0.3"]);
		assert_eq!(of(0.0, 0.29, Step::exact(0.1)), ["0", "0.1", "0.2"]);
		assert_eq!(of(0.7, 1.2, Step::exact(0.25)), ["0.75", "1.00"]);
		assert_eq!(of(-0.3, -0.1, Step::exact(0.1)), ["-0.3", "-0.2", "-0.1"]);
	}

	#[test]
	fn subnormal_ranges_have_ticks() {
		assert_eq!(auto(0.0, 1e-310).len(), 6);
		for quanta in 1..200 {
			let domain = Domain::linear(0.0, f64::from_bits(quanta));
			let ticks = Step::nearest(domain.span()).ticks(domain).unwrap();
			assert!(ticks.len() >= 2, "{quanta}: {ticks:?}");
		}
	}

	#[test]
	fn a_step_can_be_refused() {
		let unit = Domain::UNIT;
		assert_eq!(Step::exact(1.0 / 998.0).ticks(unit).unwrap().len(), 999);
		assert!(Step::exact(1e-3 / 1.01).ticks(unit).is_err());
		assert!(Step::exact(f64::from_bits(1)).ticks(unit).is_err());
		// neighbors near 1e18 are 128 apart
		// the end rounds to the 1,001st multiple
		let over = Domain::linear(1e18, 1e18 + 1e6);
		assert!(Step::exact(1e3).ticks(over).is_err());
		let far = Domain::linear(1e18, 1e18 + 9.95e5);
		assert!(Step::exact(1e3).ticks(far).unwrap().len() > 990);
		let near = Domain::linear(1e18, 1e18 + 5e3);
		assert_eq!(
			Step::exact(10.0).ticks(near).unwrap_err(),
			"is too small for numbers of this size"
		);
	}

	#[test]
	fn ten_thousand_ranges_have_good_ticks() {
		let mut state = 1u64;
		let mut random = || {
			state = state
				.wrapping_mul(6_364_136_223_846_793_005)
				.wrapping_add(1);
			(state >> 11) as f64 / (1u64 << 53) as f64
		};
		for _ in 0..10_000 {
			let span = 10f64.powf(random() * 600.0 - 300.0);
			let low = (random() * 20.0 - 10.0) * span;
			let domain = Domain::linear(low, low + span);
			let ticks = Step::nearest(domain.span()).ticks(domain).unwrap();
			assert!(
				(2..=12).contains(&ticks.len()),
				"{domain:?}: {}",
				ticks.len()
			);
			assert!(
				ticks
					.iter()
					.all(|t| (domain.low..=domain.high).contains(&t.value))
			);
			for pair in ticks.windows(2) {
				assert!(pair[0].value < pair[1].value, "{domain:?}");
				assert_ne!(pair[0].label, pair[1].label, "{domain:?}");
			}
			// a label is the tick, not something near it
			for t in &ticks {
				let read: f64 = t.label.replace(',', "").parse().unwrap();
				assert_eq!(read, t.value, "{}", t.label);
			}
		}
	}

	#[test]
	fn domains() {
		let points = |v: &[f64], pad| Domain::points(v.iter().copied(), pad);
		let bars = |v: &[f64]| Domain::bars(v.iter().copied());
		let is = |low, high| Ok(Domain::linear(low, high));
		assert_eq!(points(&[44.0, 4.0, 24.0], 0.05), is(2.0, 46.0));
		assert_eq!(points(&[], 0.05), is(0.0, 1.0));
		assert_eq!(points(&[0.0], 0.05), is(-1.0, 1.0));
		assert_eq!(points(&[-100.0, -100.0], 0.1), is(-105.0, -95.0));
		// a rounding error is not a range
		assert_eq!(points(&[0.3, 0.1 + 0.2], 0.05).unwrap().span().round(), 2.0);
		assert_eq!(bars(&[]), is(0.0, 1.0));
		assert_eq!(bars(&[0.0, 0.0]), is(0.0, 1.0));
		assert_eq!(bars(&[10.0, 30.0]), is(0.0, 33.0));
		assert_eq!(bars(&[-10.0]), is(-11.0, 0.0));
		assert_eq!(bars(&[-10.0, 20.0]), is(-11.0, 22.0));
		for v in [&[f64::MAX][..], &[-f64::MAX, f64::MAX], &[0.0, f64::MAX]] {
			assert!(points(v, 0.05).is_err(), "{v:?}");
			assert!(bars(v).is_err(), "{v:?}");
		}
		for v in [
			&[1e308, 1.1e308][..],
			&[1e-310, 3e-310],
			&[f64::from_bits(1), 0.0],
		] {
			let domain = points(v, 0.05).unwrap();
			assert!(domain.span() > 0.0);
			assert!(Step::nearest(domain.span()).ticks(domain).is_ok(), "{v:?}");
		}
	}

	#[test]
	fn bounds_are_checked() {
		assert!(Domain::bounds(0.0, 1.0).is_ok());
		for (low, high) in [
			(1.0, 1.0),
			(2.0, 1.0),
			(f64::NAN, 1.0),
			(0.0, f64::INFINITY),
			(1.0, 1.0 + f64::EPSILON),
			(-f64::MAX, f64::MAX),
		] {
			assert!(Domain::bounds(low, high).is_err(), "{low} {high}");
		}
	}

	fn log(low: f64, high: f64) -> Domain {
		Domain::log_bounds(low, high).unwrap()
	}

	#[test]
	fn log_ticks_are_powers_then_multiples() {
		let first = |low, high| -> Vec<String> {
			let ticks = match LogTicks::new(log(low, high)) {
				Some(t) => t.sets().next().unwrap(),
				None => Step::nearest(high - low).ticks(log(low, high)).unwrap(),
			};
			ticks.into_iter().map(|t| t.label).collect()
		};
		assert_eq!(first(1.0, 1000.0), ["1", "10", "100", "1000"]);
		assert_eq!(first(0.1, 10.0), ["0.1", "0.2", "0.5", "1", "2", "5", "10"]);
		assert_eq!(first(0.2, 3.0), ["0.2", "0.5", "1", "2"]);
		assert_eq!(first(2.0, 5.0), ["2", "5"]);
		assert_eq!(first(3.0, 4.0), ["3", "3.2", "3.4", "3.6", "3.8", "4"]);
		assert_eq!(first(1e-4, 1e-3), ["1e-4", "2e-4", "5e-4", "1e-3"]);
		assert_eq!(first(1.0, 1e5)[3..], ["1,000", "10,000", "100,000"]);
		assert_eq!(
			first(1e5, 2e7),
			["1e5", "2e5", "5e5", "1e6", "2e6", "5e6", "1e7", "2e7"]
		);
	}

	#[test]
	fn a_rounded_step_skips_no_tick() {
		// 5e-324 is the smallest f64, and 1e-323 is stored as 9.88e-324
		let at = |power: i32| {
			let step = Step {
				digits: 5,
				exponent: power,
			};
			(decimal(1500, power), decimal(1525, power), step)
		};
		for power in [-324, -323, -33] {
			let (low, high, step) = at(power);
			for domain in [Domain::linear(low, high), log(low, high)] {
				let ticks = step.ticks(domain).unwrap();
				assert_eq!(ticks.len(), 6, "{power}");
				assert_eq!((ticks[0].value, ticks[5].value), (low, high));
			}
		}
		// the first tick is the first multiple inside, wherever the range is
		for quanta in (1..40_000u64).step_by(37) {
			let low = f64::from_bits(quanta);
			let domain = Domain::linear(low, f64::from_bits(quanta + 60));
			for step in [
				Step {
					digits: 1,
					exponent: -323,
				},
				Step {
					digits: 5,
					exponent: -323,
				},
			] {
				let ticks = step.ticks(domain).unwrap();
				let mut n = 0;
				while decimal(n * step.digits, step.exponent) < low {
					n += 1;
				}
				assert_eq!(ticks[0].value, decimal(n * step.digits, step.exponent));
			}
		}
	}

	#[test]
	fn log_ticks_are_thinned_as_whole_sets() {
		let sets = |low, high| -> Vec<Vec<String>> {
			let ticks = LogTicks::new(log(low, high)).unwrap();
			let labels = |t: Vec<Tick>| t.into_iter().map(|t| t.label).collect();
			ticks.sets().map(labels).collect()
		};
		assert_eq!(
			sets(1.0, 1000.0),
			[
				vec!["1", "10", "100", "1000"],
				vec!["1", "100"],
				vec!["1", "1000"]
			]
		);
		let few = sets(1.0, 100.0);
		assert_eq!(few[0].len(), 7);
		assert_eq!(few[1..], [vec!["1", "10", "100"], vec!["1", "100"]]);
		// one power only: the multiples are thinned
		assert_eq!(sets(0.5, 6.0).last().unwrap(), &["0.5", "5"]);
		assert_eq!(sets(2.0, 5.0), [["2", "5"]]);
	}

	#[test]
	fn log_positions() {
		let d = log(1.0, 1000.0);
		for (v, at) in [
			(1.0, 0.0),
			(10.0, 1.0 / 3.0),
			(100.0, 2.0 / 3.0),
			(1000.0, 1.0),
		] {
			assert!((d.at(v) - at).abs() < 1e-15, "{v}");
		}
		assert!((log(0.5, 50.0).at(5.0) - 0.5).abs() < 1e-15);
		// close ends near 1 and near 1e300, and the widest range
		for low in [1.0, 1e300] {
			let high = low * (1.0 + 1e-11);
			// at the middle, a difference of two logarithms is right by chance
			for part in [0.1, 0.5, 0.9] {
				let v = low + (high - low) * part;
				assert!((log(low, high).at(v) - part).abs() < 1e-4, "{low} {part}");
			}
		}
		let widest = log(f64::from_bits(1), f64::MAX);
		assert_eq!((widest.at(widest.low), widest.at(widest.high)), (0.0, 1.0));
		assert!((widest.at(1.0) - 0.5119).abs() < 1e-3);
	}

	#[test]
	fn log_domains() {
		let points = |v: &[f64], pad| Domain::log_points(v.iter().copied(), pad);
		let near = |d: Domain, low: f64, high: f64| {
			assert!((d.low.log10() - low).abs() < 1e-12 && (d.high.log10() - high).abs() < 1e-12);
		};
		near(points(&[1.0, 100.0], 0.05).unwrap(), -0.1, 2.1);
		near(points(&[1.0, 100.0], 0.1).unwrap(), -0.2, 2.2);
		near(points(&[5.0], 0.1).unwrap(), 0.5f64.log10(), 50f64.log10());
		near(points(&[], 0.1).unwrap(), 0.0, 1.0);
		assert!(points(&[f64::MAX], 0.1).is_err());
		assert!(points(&[1.0, f64::MAX], 0.1).is_err());
		assert!(points(&[f64::from_bits(1)], 0.1).is_err());
		assert!(Domain::log_bounds(0.0, 1.0).is_err());
		assert!(Domain::log_bounds(-1.0, 1.0).is_err());
		assert!(Domain::log_bounds(2.0, 1.0).is_err());
	}

	#[test]
	fn ten_thousand_log_ranges_have_good_ticks() {
		let mut state = 2u64;
		let mut random = || {
			state = state
				.wrapping_mul(6_364_136_223_846_793_005)
				.wrapping_add(1);
			(state >> 11) as f64 / (1u64 << 53) as f64
		};
		let check = |domain: Domain| {
			let sets: Vec<Vec<Tick>> = match LogTicks::new(domain) {
				Some(t) => t.sets().collect(),
				None => vec![Step::nearest(domain.span()).ticks(domain).unwrap()],
			};
			for ticks in sets {
				assert!((2..=crate::MAX_TICKS).contains(&ticks.len()), "{domain:?}");
				for t in &ticks {
					assert!((domain.low..=domain.high).contains(&t.value), "{domain:?}");
					let read: f64 = t.label.replace(',', "").parse().unwrap();
					assert_eq!(read, t.value, "{}", t.label);
				}
				for pair in ticks.windows(2) {
					assert!(pair[0].value < pair[1].value, "{domain:?}");
					assert!(
						domain.at(pair[0].value) < domain.at(pair[1].value),
						"{domain:?}"
					);
					assert_ne!(pair[0].label, pair[1].label);
				}
			}
		};
		for i in 0..10_000 {
			// ratios from 1.001 to 1e600, evenly on two logarithmic scales
			let decades = 10f64.powf(random() * 6.14 - 3.362);
			let low = 10f64.powf(random() * (615.0 - decades) - 307.0);
			let high = if i % 100 == 0 {
				f64::MAX
			} else {
				(low.log10() + decades).min(308.0)
			};
			let high = if i % 100 == 0 { high } else { 10f64.powf(high) };
			if high > low * 1.000_5 {
				check(log(low, high));
			}
		}
		check(log(f64::from_bits(1), f64::MAX));
		check(log(f64::from_bits(1), 1e-320));
	}

	#[test]
	fn values_have_significant_digits() {
		for (v, digits, text) in [
			(0.0, 3, "0"),
			(-0.0, 3, "0"),
			(0.5406, 3, "0.541"),
			(0.5, 3, "0.5"),
			(9.996, 3, "10"),
			(-1234.5, 3, "-1230"),
			(98765.0, 3, "98,800"),
			(12345678.0, 3, "1.23e7"),
			(0.000123456, 3, "1.23e-4"),
			(1.0 / 3.0, 17, "0.3333333333333333"),
		] {
			assert_eq!(significant(v, digits), text, "{v} {digits}");
		}
		// rounding up past the largest number keeps the number
		assert_eq!(significant(f64::MAX, 1), "1.7976931348623157e308");
	}
}
