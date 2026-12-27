//! ADR 0508, Decision 21.
use super::*;

const NAMES: [&str; 3] = ["p", "q", "r"];
fn order(names: &[&str]) -> Part {
	Part::SeriesOrder(names.iter().map(|n| n.to_string()).collect())
}
fn bars(series: &[&str]) -> Chart {
	let n = series.len();
	let mut c = chart(
		BARS,
		Some("s"),
		vec![
			strs("x", &vec!["a"; n]),
			nums("y", &vec![1.0; n]),
			strs("s", series),
		],
	);
	c.figure.push(order(&NAMES));
	c
}
fn only(hide: bool) -> Part {
	Part::Legend(Legend { hide, only: true })
}

#[test]
fn a_missing_series_keeps_its_color_and_its_slot() {
	// three slots of 146.67, whatever the rows hold and in any order
	for series in [&["r", "p"][..], &["p", "q", "r"], &["r"]] {
		for r in rects(&marks(&bars(series), SQUARE).unwrap()) {
			let i = ON_LIGHT.iter().position(|c| Some(*c) == r.fill).unwrap();
			assert!(series.contains(&NAMES[i]));
			near(r.x, 440.0 / 3.0 * i as f64);
			near(r.width, 440.0 / 3.0);
		}
	}
	let shapes = whole(&bars(&["r"])).unwrap();
	for name in NAMES {
		assert!(texts(&shapes).contains(&name));
	}
}

#[test]
fn a_series_of_lines_only_takes_no_slot() {
	let mut c = bars(&["p", "r"]);
	c.data.push(strs("t", &["q", "q"]));
	also(&mut c, LINE, "x", "y", Some("t"));
	let got = rects(&marks(&c, SQUARE).unwrap());
	near(got[0].width, 220.0);
	near(got[1].x, 220.0);
}

#[test]
fn an_order_names_every_series_once() {
	assert_eq!(path(&bars(&["p", "z"])), "items[0].data.s[1]");
	let with = |part: Part| {
		let mut c = bars(&["p"]);
		c.figure[1] = part;
		path(&c)
	};
	assert_eq!(with(order(&["p", "q", "p"])), "items[0].figure[1].names[2]");
	let many = ["1", "2", "3", "4", "5", "6", "7", "8", "9"];
	assert_eq!(with(order(&many)), "items[0].figure[1].names");
	let mut c = bars(&["p"]);
	c.figure.push(order(&NAMES));
	assert_eq!(path(&c), "items[0].figure[2]");
}

#[test]
fn a_legend_can_be_all_there_is() {
	let mut c = bars(&["r"]);
	c.figure.push(only(false));
	c.height = 16.0;
	let shapes = whole(&c).unwrap();
	assert_eq!(texts(&shapes), NAMES);
	assert_eq!(shapes.len(), 6);
	let fills: Vec<_> = rects(&shapes).iter().map(|r| r.fill.unwrap()).collect();
	assert_eq!(fills, ON_LIGHT[..3]);
	c.height = 10.0;
	assert_eq!(path(&c), "items[0].height");
	c.figure[2] = only(true);
	assert_eq!(path(&c), "items[0].figure[2].only");
}
