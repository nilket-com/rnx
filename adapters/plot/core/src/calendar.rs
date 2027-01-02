//! Moments on an axis: calendar steps and labels in a time zone.
//!
//! A moment is a number of milliseconds since 1970 in UTC. A step is counted
//! on the clock of the zone, so a day starts at midnight there.
use crate::MAX_TICKS;
use jiff::{
	Timestamp,
	civil::DateTime,
	tz::{Offset, TimeZone},
};

/// The moments from which every zone has a date in the years -9999 to 9999.
pub(crate) const FIRST: f64 = -377_705_023_201_000.0;
pub(crate) const LAST: f64 = 253_402_207_200_999.0;
pub(crate) const DAY: f64 = 86_400_000.0;
pub(crate) const NO_PERIOD: &str = "has a period that is not whole in the years -9999 to 9999";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Unit {
	Millisecond,
	Second,
	Minute,
	Hour,
	Day,
	Week,
	Month,
	Year,
}
impl Unit {
	/// Its usual length in milliseconds.
	fn length(self) -> f64 {
		match self {
			Unit::Millisecond => 1.0,
			Unit::Second => 1e3,
			Unit::Minute => 6e4,
			Unit::Hour => 3.6e6,
			Unit::Day => DAY,
			Unit::Week => 7.0 * DAY,
			Unit::Month => 30.436_875 * DAY,
			Unit::Year => 365.242_5 * DAY,
		}
	}
}

impl Unit {
	/// What a tick of this unit says, and what that is a part of.
	fn patterns(self) -> (&'static str, &'static str) {
		match self {
			Unit::Year => ("%Y", ""),
			Unit::Month => ("%b", "%Y"),
			Unit::Day | Unit::Week => ("%b %-d", "%Y"),
			Unit::Hour | Unit::Minute => ("%H:%M", "%b %-d, %Y"),
			Unit::Second => ("%H:%M:%S", "%b %-d, %Y"),
			Unit::Millisecond => ("%S%.3f", "%b %-d, %Y %H:%M"),
		}
	}
	/// Whether the label of a tick of this unit names a bar of the other one,
	/// as `Apr` names a month, and as `2027` does not.
	pub fn names(self, bar: Self) -> bool {
		self.patterns() == bar.patterns()
	}
}

/// A number of units from one tick to the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Every {
	pub unit: Unit,
	pub n: i64,
}

/// The automatic steps below a year. Years go on with 1, 2 and 5 times a power
/// of ten.
const STEPS: [(Unit, &[i64]); 7] = [
	(Unit::Millisecond, &[1, 2, 5, 10, 20, 50, 100, 200, 500]),
	(Unit::Second, &[1, 2, 5, 10, 15, 30]),
	(Unit::Minute, &[1, 2, 5, 10, 15, 30]),
	(Unit::Hour, &[1, 2, 3, 6, 12]),
	(Unit::Day, &[1, 2]),
	(Unit::Week, &[1, 2]),
	(Unit::Month, &[1, 3, 6]),
];

impl Every {
	/// An amount and a unit from one tick to the next, such as `3 months`.
	pub fn parse(text: &str) -> Result<Self, String> {
		Self::read(text, false)
	}
	/// The same for the width of bars and bins, which can be weeks too.
	pub fn period(text: &str) -> Result<Self, String> {
		Self::read(text, true)
	}
	fn read(text: &str, weeks: bool) -> Result<Self, String> {
		let wrong = || {
			let days = if weeks { "days, weeks" } else { "days" };
			format!(
				"{text:?} is no interval: a whole number from 1 and ms, seconds, minutes, hours, \
				 {days}, months or years, such as \"3 months\""
			)
		};
		let mut words = text.split_whitespace();
		let (Some(n), Some(unit), None) = (words.next(), words.next(), words.next()) else {
			return Err(wrong());
		};
		let n = n.parse::<i64>().ok().filter(|n| *n > 0).ok_or_else(wrong)?;
		let unit = match unit.to_ascii_lowercase().as_str() {
			"millisecond" | "milliseconds" | "ms" => Unit::Millisecond,
			"second" | "seconds" | "s" => Unit::Second,
			"minute" | "minutes" | "min" | "mins" => Unit::Minute,
			"hour" | "hours" | "h" => Unit::Hour,
			"day" | "days" | "d" => Unit::Day,
			"week" | "weeks" if weeks => Unit::Week,
			"month" | "months" => Unit::Month,
			"year" | "years" => Unit::Year,
			_ => return Err(wrong()),
		};
		let every = Self { unit, n };
		// so that no number of a tick overflows
		if every.length() > LAST - FIRST {
			return Err(format!("{text:?} is longer than the calendar"));
		}
		Ok(every)
	}
	pub fn length(self) -> f64 {
		self.unit.length() * self.n as f64
	}
	/// All automatic steps, from the smallest to a quarter of all years.
	fn automatic() -> impl Iterator<Item = Self> {
		let below = STEPS
			.iter()
			.flat_map(|&(unit, list)| list.iter().map(move |&n| Self { unit, n }));
		let years = (0..4).flat_map(|power| [1, 2, 5].map(|n| n * 10i64.pow(power)));
		below.chain(years.map(|n| Self {
			unit: Unit::Year,
			n,
		}))
	}
	/// The largest automatic step that goes at least four times into a range.
	pub fn within(span: f64) -> Self {
		let fits = |s: &Self| s.length() * 4.0 <= span;
		let mut steps = Self::automatic();
		let first = steps.next().expect("a step");
		steps.take_while(fits).last().unwrap_or(first)
	}
	/// The automatic step whose length is nearest to this one.
	pub fn nearest(length: f64) -> Self {
		let far = |s: &Self| (s.length() / length).ln().abs();
		let nearest = Self::automatic().min_by(|a, b| far(a).total_cmp(&far(b)));
		nearest.expect("a step")
	}
	/// The next larger automatic step, if there is one.
	pub fn coarser(self) -> Option<Self> {
		Self::automatic().find(|s| s.length() > self.length())
	}
}

fn timestamp(ms: i64) -> Option<Timestamp> {
	let nanos = (ms.rem_euclid(1000) * 1_000_000) as i32;
	Timestamp::new(ms.div_euclid(1000), nanos).ok()
}
fn milliseconds(t: Timestamp) -> i64 {
	t.as_second() * 1000 + i64::from(t.subsec_nanosecond()).div_euclid(1_000_000)
}

/// The dates and clock times of a zone.
#[derive(Clone, Debug)]
pub(crate) struct Calendar {
	zone: TimeZone,
}
impl Calendar {
	pub fn new(zone: TimeZone) -> Self {
		Self { zone }
	}
	/// The date and the clock time at a moment.
	fn clock(&self, ms: i64) -> Option<DateTime> {
		Some(self.zone.to_datetime(timestamp(ms)?))
	}
	/// The moments of a step from `low` to `high`, which increase. `None` if
	/// there are more than `most`.
	pub fn ticks(&self, every: Every, low: f64, high: f64, most: usize) -> Option<Vec<i64>> {
		let (low, high) = (low.max(FIRST), high.min(LAST));
		// far more than can be used. The count below decides, since months
		// differ in length and some clock times never come
		if (high - low) / every.length() > (2 * most + 2) as f64 {
			return None;
		}
		let (low, high) = (low.ceil() as i64, high.floor() as i64);
		let mut out = Vec::new();
		if low > high {
			return Some(out);
		}
		if every.unit < Unit::Day {
			self.hours(every, low, high, &mut out);
		} else {
			self.days(every, low, high, &mut out);
		}
		(out.len() <= most).then_some(out)
	}
	/// The step that a moment lies in: its first moment, and that of the next
	/// one. `None` if one of them is not in the calendar.
	pub fn period(&self, every: Every, ms: i64) -> Option<(i64, i64)> {
		// steps differ in length, and where the clock changes some are missing
		let mut reach = every.length();
		loop {
			let (low, high) = (ms as f64 - reach, ms as f64 + reach);
			let ticks = self.ticks(every, low, high, MAX_TICKS)?;
			let next = ticks.partition_point(|tick| *tick <= ms);
			let start = next.checked_sub(1).map(|last| ticks[last]);
			match (start, ticks.get(next)) {
				(Some(start), Some(end)) => return Some((start, *end)),
				(None, _) if low <= FIRST => return None,
				(_, None) if high >= LAST => return None,
				_ => reach *= 2.0,
			}
		}
	}
	/// Where the steps begin and end that hold the moments from `low` to
	/// `high`. `Ok(None)` if there are more than `most` steps.
	pub fn edges(
		&self,
		every: Every,
		low: f64,
		high: f64,
		most: usize,
	) -> Result<Option<Vec<i64>>, &'static str> {
		let period = |v: f64| self.period(every, v.floor() as i64).ok_or(NO_PERIOD);
		let (first, last) = (period(low)?.0, period(high)?.1);
		Ok(self.ticks(every, first as f64, last as f64, most + 1))
	}
	/// Steps of the clock. Where it is set back, a time comes twice, and where
	/// it is set forward, some never come.
	fn hours(&self, every: Every, low: i64, high: i64, out: &mut Vec<i64>) {
		let step = every.length() as i64;
		let start = timestamp(low).expect("a moment in range");
		let mut from = low;
		let mut ahead = self.zone.to_offset(start);
		let mut changes = self.zone.following(start);
		loop {
			// one stretch of time without a change of the clock
			let change = changes.next();
			let until = change
				.as_ref()
				.map_or(i64::MAX, |c| milliseconds(c.timestamp()));
			let shift = i64::from(ahead.seconds()) * 1000;
			let mut tick = (from + shift).div_euclid(step) * step - shift;
			if tick < from {
				tick += step;
			}
			while tick < until && tick <= high {
				out.push(tick);
				tick += step;
			}
			match change {
				Some(change) if until <= high => {
					from = until;
					ahead = change.offset();
				}
				_ => break,
			}
		}
	}
	/// Steps of dates, at the first moment of each date. Days are counted from
	/// 1970, weeks from a Monday, and months and years from year 0.
	fn days(&self, every: Every, low: i64, high: i64, out: &mut Vec<i64>) {
		let Some(first) = self.clock(low).map(DateTime::date) else {
			return;
		};
		let epoch = jiff::civil::date(1970, 1, 1);
		let number = |days: i64| -> Option<jiff::civil::Date> {
			epoch
				.checked_add(jiff::Span::new().try_days(days).ok()?)
				.ok()
		};
		let days = |from: jiff::civil::Date| {
			let gone = Offset::UTC.to_timestamp(from.at(0, 0, 0, 0));
			gone.map_or(0, |t| t.as_second().div_euclid(86_400))
		};
		let months = |n: i64| {
			let year = i16::try_from(n.div_euclid(12)).ok()?;
			jiff::civil::Date::new(year, n.rem_euclid(12) as i8 + 1, 1).ok()
		};
		// how many units one step has, what the first is, and where a number lies
		let (size, at): (i64, i64) = match every.unit {
			Unit::Week => (7 * every.n, days(first) + 3),
			Unit::Month => (every.n, months_of(first)),
			Unit::Year => (12 * every.n, months_of(first)),
			_ => (every.n, days(first)),
		};
		let mut n = at.div_euclid(size);
		loop {
			let date = match every.unit {
				Unit::Week => number(n * size - 3),
				Unit::Month | Unit::Year => months(n * size),
				_ => number(n * size),
			};
			// a zone can skip midnight, and the day then starts later
			let start = date.and_then(|date| {
				let midnight = self.zone.to_ambiguous_timestamp(date.at(0, 0, 0, 0));
				midnight.compatible().ok().map(milliseconds)
			});
			match start {
				Some(start) if start > high => break,
				// a zone can also skip a whole day, which then starts with the next
				Some(start) if start >= low && out.last() != Some(&start) => out.push(start),
				Some(_) => {}
				// before the first year there is, or after the last
				None if date.is_none() && n * size > at => break,
				None => {}
			}
			n += 1;
		}
	}
	/// What a tick of a step says, and what that is a part of. Milliseconds
	/// leave the minute to the second, since there is no room for both.
	pub fn label(&self, unit: Unit, ms: i64) -> (String, String) {
		let (own, rest) = unit.patterns();
		let moment = timestamp(ms).map(|t| t.to_zoned(self.zone.clone()));
		let write = |pattern| {
			let text = moment.as_ref().map(|m| m.strftime(pattern).to_string());
			text.unwrap_or_default()
		};
		(write(own), write(rest))
	}
}

/// Whole months since the start of year 0.
fn months_of(date: jiff::civil::Date) -> i64 {
	i64::from(date.year()) * 12 + i64::from(date.month()) - 1
}

#[cfg(test)]
mod tests {
	use super::*;

	fn moment(text: &str) -> f64 {
		milliseconds(text.parse().unwrap()) as f64
	}
	fn times(zone: &str, every: &str, low: &str, high: &str) -> Vec<String> {
		let zone = TimeZone::get(zone).unwrap();
		let calendar = Calendar::new(zone.clone());
		let every = Every::parse(every).unwrap();
		let ticks = calendar.ticks(every, moment(low), moment(high), 1000);
		let write = |ms| {
			let moment = timestamp(ms).unwrap().to_zoned(zone.clone());
			moment.strftime("%Y-%m-%d %H:%M %:z").to_string()
		};
		ticks.unwrap().into_iter().map(write).collect()
	}

	#[test]
	fn months_and_weeks_lie_on_the_calendar() {
		assert_eq!(
			times(
				"UTC",
				"3 months",
				"2026-11-05T00:00:00Z",
				"2027-07-01T00:00:00Z"
			),
			[
				"2027-01-01 00:00 +00:00",
				"2027-04-01 00:00 +00:00",
				"2027-07-01 00:00 +00:00"
			]
		);
		assert_eq!(
			times(
				"UTC",
				"10 years",
				"1899-12-31T00:00:00Z",
				"1920-01-01T00:00:00Z"
			),
			[
				"1900-01-01 00:00 +00:00",
				"1910-01-01 00:00 +00:00",
				"1920-01-01 00:00 +00:00"
			]
		);
	}

	#[test]
	fn the_number_of_ticks_has_an_exact_limit() {
		let calendar = Calendar::new(TimeZone::UTC);
		let count = |every, low, high| {
			let every = Every::parse(every).unwrap();
			let ticks = calendar.ticks(every, moment(low), moment(high), 1000);
			ticks.map(|ticks| ticks.len())
		};
		// one minute after a midnight, and one before or at another
		let low = "2024-01-01T00:01:00Z";
		assert_eq!(count("1 day", low, "2026-09-27T23:59:00Z"), Some(1000));
		assert_eq!(count("1 day", low, "2026-09-28T00:00:00Z"), None);
		assert_eq!(count("1 day", low, "2126-09-28T00:00:00Z"), None);
		let low = "1900-01-01T00:01:00Z";
		assert_eq!(count("1 month", low, "1983-05-31T23:59:00Z"), Some(1000));
		assert_eq!(count("1 month", low, "1983-06-01T00:00:00Z"), None);
	}

	/// In Sao Paulo the clock went from midnight to one on these two days, so
	/// two ticks of this range never come.
	#[test]
	fn ticks_that_never_come_do_not_count() {
		let calendar = Calendar::new(TimeZone::get("America/Sao_Paulo").unwrap());
		let every = Every::parse("12 hours").unwrap();
		let low = moment("2017-10-14T12:00:00-03:00") + 1.0;
		let high = moment("2018-11-04T12:00:00-02:00") - 1.0;
		let ticks = |most| calendar.ticks(every, low, high, most);
		let count = ticks(30_000).unwrap().len();
		assert_eq!(ticks(count).map(|ticks| ticks.len()), Some(count));
		assert_eq!(ticks(count - 1), None);
	}

	#[test]
	fn weeks_start_on_monday() {
		let low = moment("2027-01-01T00:00:00Z");
		let week = Every {
			unit: Unit::Week,
			n: 1,
		};
		let ticks = Calendar::new(TimeZone::UTC).ticks(week, low, low + 14.0 * DAY, 9);
		let days = ticks.unwrap().into_iter().map(|t| (t as f64 - low) / DAY);
		assert_eq!(days.collect::<Vec<_>>(), [3.0, 10.0]);
	}

	#[test]
	fn steps_follow_the_clock_of_the_zone() {
		// 02:00 becomes 03:00
		assert_eq!(
			times(
				"Europe/Paris",
				"1 hour",
				"2027-03-28T00:00:00Z",
				"2027-03-28T02:00:00Z"
			),
			[
				"2027-03-28 01:00 +01:00",
				"2027-03-28 03:00 +02:00",
				"2027-03-28 04:00 +02:00"
			]
		);
		// 03:00 becomes 02:00
		assert_eq!(
			times(
				"Europe/Paris",
				"1 hour",
				"2027-10-31T00:00:00Z",
				"2027-10-31T02:00:00Z"
			),
			[
				"2027-10-31 02:00 +02:00",
				"2027-10-31 02:00 +01:00",
				"2027-10-31 03:00 +01:00"
			]
		);
		assert_eq!(
			times(
				"Europe/Paris",
				"1 day",
				"2027-03-27T12:00:00Z",
				"2027-03-29T12:00:00Z"
			),
			["2027-03-28 00:00 +01:00", "2027-03-29 00:00 +02:00"]
		);
		// the clock of this island moves by half an hour
		assert_eq!(
			times(
				"Australia/Lord_Howe",
				"1 hour",
				"2027-04-03T14:00:00Z",
				"2027-04-03T16:30:00Z"
			),
			[
				"2027-04-04 01:00 +11:00",
				"2027-04-04 02:00 +10:30",
				"2027-04-04 03:00 +10:30"
			]
		);
	}

	#[test]
	fn a_day_without_midnight_and_a_day_that_never_was() {
		assert_eq!(
			times(
				"America/Sao_Paulo",
				"1 day",
				"2017-10-14T12:00:00Z",
				"2017-10-16T12:00:00Z"
			),
			["2017-10-15 01:00 -02:00", "2017-10-16 00:00 -02:00"]
		);
		assert_eq!(
			times(
				"Pacific/Apia",
				"1 day",
				"2011-12-29T00:00:00Z",
				"2012-01-01T00:00:00Z"
			),
			[
				"2011-12-29 00:00 -10:00",
				"2011-12-31 00:00 +14:00",
				"2012-01-01 00:00 +14:00"
			]
		);
	}

	#[test]
	fn the_ends_of_the_calendar() {
		let fixed = |hours| TimeZone::fixed(jiff::tz::offset(hours));
		let apia = TimeZone::get("Pacific/Apia").unwrap();
		for zone in [TimeZone::UTC, apia, fixed(-23), fixed(23)] {
			let calendar = Calendar::new(zone.clone());
			for step in Every::automatic() {
				let wide = (step.length() * 20.0).min(LAST - FIRST);
				for (low, high) in [(FIRST, FIRST + wide), (LAST - wide, LAST)] {
					let ticks = calendar.ticks(step, low, high, 30_000).unwrap();
					assert!(ticks.is_sorted_by(|a, b| a < b), "{zone:?} {step:?}");
					for t in ticks {
						assert!((low..=high).contains(&(t as f64)), "{zone:?} {step:?}");
						assert!(!calendar.label(step.unit, t).0.is_empty());
					}
				}
			}
		}
	}

	/// The period of a moment, and how many hours it has.
	fn period(zone: &str, every: &str, at: &str) -> Option<(String, f64)> {
		let calendar = Calendar::new(TimeZone::get(zone).unwrap());
		let (start, end) = calendar.period(Every::period(every).unwrap(), moment(at) as i64)?;
		assert!(start <= moment(at) as i64 && (moment(at) as i64) < end);
		let written = timestamp(start).unwrap().to_string();
		Some((written, (end - start) as f64 / 3.6e6))
	}

	#[test]
	fn a_moment_lies_in_one_period() {
		for (zone, every, at, start, hours) in [
			(
				"UTC",
				"1 month",
				"2027-02-28T23:59:59.999Z",
				"2027-02-01T00:00:00Z",
				672.0,
			),
			(
				"UTC",
				"1 month",
				"2027-03-01T00:00:00Z",
				"2027-03-01T00:00:00Z",
				744.0,
			),
			(
				"UTC",
				"1 year",
				"2028-07-01T00:00:00Z",
				"2028-01-01T00:00:00Z",
				8784.0,
			),
			(
				"UTC",
				"1 week",
				"2027-01-03T12:00:00Z",
				"2026-12-28T00:00:00Z",
				168.0,
			),
			// days and hours where the clock changes
			(
				"Europe/Paris",
				"1 day",
				"2027-03-28T10:00:00Z",
				"2027-03-27T23:00:00Z",
				23.0,
			),
			(
				"Europe/Paris",
				"1 day",
				"2027-10-31T10:00:00Z",
				"2027-10-30T22:00:00Z",
				25.0,
			),
			(
				"Europe/Paris",
				"1 hour",
				"2027-10-31T01:30:00Z",
				"2027-10-31T01:00:00Z",
				1.0,
			),
			(
				"Europe/Paris",
				"3 hours",
				"2027-10-31T01:30:00Z",
				"2027-10-30T22:00:00Z",
				4.0,
			),
			// no 30 December 2011, and no midnight on 4 November 2018
			(
				"Pacific/Apia",
				"1 day",
				"2011-12-30T09:59:00Z",
				"2011-12-29T10:00:00Z",
				24.0,
			),
			(
				"America/Sao_Paulo",
				"1 day",
				"2018-11-04T12:00:00Z",
				"2018-11-04T03:00:00Z",
				23.0,
			),
		] {
			let found = period(zone, every, at);
			assert_eq!(found, Some((start.into(), hours)), "{zone} {every} {at}");
		}
		// both ends of the calendar cut a year
		for at in ["-009999-01-02T02:00:00Z", "9999-06-01T00:00:00Z"] {
			assert_eq!(period("UTC", "5000 years", at), None, "{at}");
		}
		assert!(Every::period("2 weeks").is_ok() && Every::parse("2 weeks").is_err());
		assert!(Every::period("1 fortnight").unwrap_err().contains("weeks"));
	}

	/// Periods follow each other without a gap, and each ends where a tick is.
	#[test]
	fn periods_fill_the_time() {
		for zone in ["UTC", "Europe/Paris", "Australia/Lord_Howe", "Pacific/Apia"] {
			let calendar = Calendar::new(TimeZone::get(zone).unwrap());
			for every in [
				"7 hours", "12 hours", "1 day", "2 weeks", "5 months", "3 years",
			] {
				let every = Every::period(every).unwrap();
				let mut at = moment("2011-06-15T07:00:00Z") as i64;
				for _ in 0..60 {
					let (start, end) = calendar.period(every, at).unwrap();
					assert!(start <= at && at < end);
					assert_eq!(calendar.period(every, end - 1), Some((start, end)));
					assert_eq!(calendar.period(every, end).unwrap().0, end);
					at = end;
				}
			}
		}
	}

	#[test]
	fn steps_grow() {
		let steps: Vec<_> = Every::automatic().collect();
		for pair in steps.windows(2) {
			assert!(pair[0].length() < pair[1].length());
			assert_eq!(pair[0].coarser(), Some(pair[1]));
		}
		for (span, unit, n) in [
			(0.0, Unit::Millisecond, 1),
			(40.0, Unit::Millisecond, 10),
			(DAY, Unit::Hour, 6),
			(7.0 * DAY, Unit::Day, 1),
			(10.0 * DAY, Unit::Day, 2),
			(90.0 * DAY, Unit::Week, 2),
			(365.0 * DAY, Unit::Month, 1),
			(548.0 * DAY, Unit::Month, 3),
			(145.0 * 365.25 * DAY, Unit::Year, 20),
			(LAST - FIRST, Unit::Year, 2000),
		] {
			assert_eq!(Every::within(span), Every { unit, n });
		}
	}

	#[test]
	fn intervals_are_read() {
		for (text, unit, n) in [
			("3 months", Unit::Month, 3),
			(" 1  Day ", Unit::Day, 1),
			("250 ms", Unit::Millisecond, 250),
		] {
			assert_eq!(Every::parse(text), Ok(Every { unit, n }));
		}
		for text in [
			"",
			"month",
			"0 days",
			"-1 day",
			"1.5 days",
			"1 day 2 hours",
			"1 week",
			"20001 years",
			"9223372036854775807 ms",
		] {
			assert!(Every::parse(text).is_err(), "{text}");
		}
	}
}
