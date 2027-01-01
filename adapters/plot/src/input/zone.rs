//! The zones of axes, by the names that `time::format` in rnx takes.
use super::Result;
use jiff::tz::{Offset, TimeZone};

pub(super) fn zone(name: &str) -> Result<TimeZone> {
	let found = match name {
		"UTC" => return Ok(TimeZone::UTC),
		"local" => TimeZone::try_system(),
		_ if name.starts_with(['+', '-']) => return offset(name).map(TimeZone::fixed),
		_ => TimeZone::get(name),
	};
	found.map_err(|e| format!("cannot resolve zone {name:?}: {e}"))
}

/// `±HH:MM`.
fn offset(name: &str) -> Result<Offset> {
	let wrong =
		|| format!("offset {name:?} must be \u{b1}HH:MM with hours 00..23 and minutes 00..59");
	let b = name.as_bytes();
	if b.len() != 6 || b[3] != b':' || ![1, 2, 4, 5].iter().all(|&i| b[i].is_ascii_digit()) {
		return Err(wrong());
	}
	let two = |i: usize| i32::from(b[i] - b'0') * 10 + i32::from(b[i + 1] - b'0');
	let (hours, minutes) = (two(1), two(4));
	if hours > 23 || minutes > 59 {
		return Err(wrong());
	}
	let seconds = (hours * 60 + minutes) * 60;
	Offset::from_seconds(if b[0] == b'-' { -seconds } else { seconds }).map_err(|_| wrong())
}
