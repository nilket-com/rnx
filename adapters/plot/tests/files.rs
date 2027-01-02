//! Test the shipped CLI and an assembly with one VM-only native function.
//! The helper module and inputs are otherwise identical in both file runs.
use std::{
	env, fs,
	path::Path,
	process::Command,
	sync::atomic::{AtomicBool, Ordering::Relaxed},
};

/// A file beside the script names the modules of the adapter, and the script
/// does not. The files `chart.rn` and `page.rn` are not there.
fn beside(binary: &Path, dir: &Path, engine: &str) -> (Vec<u8>, Vec<u8>) {
	let dir = dir.join("beside");
	fs::create_dir_all(&dir).unwrap();
	fs::write(
		dir.join("drawing.rn"),
		"pub fn draw(data) {
			let figure = plot::chart::figure([plot::chart::line(\"x\", \"y\")]);
			let chart = plot::chart::place(0, 0, 320, 180, data, figure);
			plot::page::page(320, 180, \"#ffffff\", [chart])
		}",
	)
	.unwrap();
	let source = "mod drawing;
		pub fn main(_args) {
			// LEGACY
			let page = drawing::draw(#{ x: [1, 2, 3], y: [3, 1, 2] });
			fs::write(\"beside.svg\", plot::svg(page)?)?;
			fs::write(\"beside.png\", plot::png(page, \"1x\")?)?;
			Ok(())
		}";
	script(binary, &dir, engine, source);
	let svg = take(&dir, "beside.svg");
	assert_eq!(clipped_marks(std::str::from_utf8(&svg).unwrap()).len(), 1);
	(svg, take(&dir, "beside.png"))
}

/// Whether a script uses the modules that the adapter brings, and not the
/// files beside it.
static BROUGHT: AtomicBool = AtomicBool::new(false);

fn script(binary: &Path, dir: &Path, engine: &str, source: &str) -> String {
	script_with_args(binary, dir, engine, source, &[])
}

fn script_with_args(
	binary: &Path,
	dir: &Path,
	engine: &str,
	source: &str,
	args: &[&str],
) -> String {
	let source = if engine == "legacy" {
		source.replace("// LEGACY", "fixture::legacy();")
	} else {
		source.to_owned()
	};
	let source = if BROUGHT.load(Relaxed) {
		source
			.replace("mod chart;", "use plot::chart;")
			.replace("mod page;", "use plot::page;")
	} else {
		source
	};
	fs::write(dir.join("draw.rn"), source).unwrap();
	let output = Command::new(binary)
		.current_dir(dir)
		.env("RNX_CONFIG", "")
		.env_remove("RNX_MEMORY_CEILING")
		.args(["run", "--debug-engine", "draw.rn"])
		.args(args)
		.output()
		.unwrap();
	let err = String::from_utf8_lossy(&output.stderr);
	assert!(
		output.status.success() && err.contains(&format!("engine={engine}")),
		"{output:?}"
	);
	String::from_utf8(output.stdout).unwrap()
}

fn run(binary: &Path, dir: &Path, engine: &str) -> (String, Vec<u8>, Vec<u8>) {
	let out = script(binary, dir, engine, include_str!("fixtures/draw.rn"));
	let expected = rnx_plot_core::text_width("Test & <>", rnx_plot_core::Face::Sans, 14.0).unwrap();
	assert_eq!(
		out.lines().next().unwrap().parse::<f64>().unwrap(),
		expected
	);
	assert_eq!(out.matches("Err(\"scale:").count(), 2, "{out}");
	assert!(out.contains("items[0].text:"), "{out}");
	let svg = fs::read(dir.join("page.svg")).unwrap();
	let xml = std::str::from_utf8(&svg).unwrap();
	assert!(xml.contains("Test &amp; &lt;&gt;"));
	assert!(xml.contains("stroke-width=\"1\""));
	assert!(xml.contains("rx=\"4\""));
	let png = fs::read(dir.join("page.png")).unwrap();
	assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
	assert_eq!(&png[16..20], &240u32.to_be_bytes());
	assert_eq!(&png[20..24], &120u32.to_be_bytes());
	for file in ["page.png", "page.svg"] {
		fs::remove_file(dir.join(file)).unwrap();
	}
	(out, svg, png)
}

fn take(dir: &Path, name: &str) -> Vec<u8> {
	let path = dir.join(name);
	let bytes = fs::read(&path).unwrap();
	fs::remove_file(path).unwrap();
	bytes
}

fn clipped_marks(xml: &str) -> Vec<&str> {
	xml.split("<g clip-path=")
		.skip(1)
		.map(|s| s.split_once("</g>").unwrap().0)
		.collect()
}

fn charts(binary: &Path, dir: &Path, engine: &str) -> (Vec<u8>, Vec<u8>) {
	let out = script(binary, dir, engine, include_str!("fixtures/charts.rn"));
	assert_eq!(out.lines().collect::<Vec<_>>(), ["2 3", "true"], "{out}");
	let svg = take(dir, "charts.svg");
	let png = take(dir, "charts.png");
	let xml = std::str::from_utf8(&svg).unwrap();
	assert!(xml.contains("Bars"));
	let marks = clipped_marks(xml);
	assert_eq!(marks.len(), 3);
	assert_eq!(marks[0].matches("<path ").count(), 1);
	assert!(marks[0].contains("stroke-width=\"2\""));
	assert_eq!(marks[1].matches("<rect ").count(), 4);
	assert_eq!(marks[2].matches("<circle ").count(), 4);
	let gaps = String::from_utf8(take(dir, "gaps.svg")).unwrap();
	let path = gaps.lines().find(|s| s.starts_with("<path d=")).unwrap();
	assert_eq!(path.matches('M').count(), 2, "{path}");
	assert_eq!(path.matches('L').count(), 2, "{path}");
	assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
	(svg, png)
}

fn log_axes(binary: &Path, dir: &Path, engine: &str) -> (Vec<u8>, Vec<u8>) {
	let out = script(binary, dir, engine, include_str!("fixtures/log.rn"));
	// The comparisons cover chaining, reuse and explicit linear scales. Each unexpected
	// diagnostic or accepted invalid page adds a line to stdout.
	assert_eq!(
		out.lines().collect::<Vec<_>>(),
		["true"; 5],
		"{engine}: {out}"
	);
	let svg = take(dir, "log.svg");
	let png = take(dir, "log.png");
	let marks = clipped_marks(std::str::from_utf8(&svg).unwrap());
	assert_eq!(marks.len(), 4);
	assert_eq!(marks[0].matches("<path ").count(), 1);
	assert_eq!(marks[1].matches("<circle ").count(), 2);
	for bars in &marks[2..] {
		// The value at the baseline has zero length.
		assert_eq!(bars.matches("<rect ").count(), 3);
	}
	assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
	(svg, png)
}

fn packed(binary: &Path, dir: &Path, engine: &str) -> (Vec<u8>, Vec<u8>) {
	let out = script(binary, dir, engine, include_str!("fixtures/packed.rn"));
	assert_eq!(
		out.lines().collect::<Vec<_>>(),
		["true"; 5],
		"{engine}: {out}"
	);
	let svg = take(dir, "packed.svg");
	let marks = clipped_marks(std::str::from_utf8(&svg).unwrap());
	assert_eq!(marks[0].matches('M').count(), 3);
	(svg, take(dir, "packed.png"))
}

fn style(binary: &Path, dir: &Path, engine: &str) -> (Vec<u8>, Vec<u8>) {
	let out = script(binary, dir, engine, include_str!("fixtures/style.rn"));
	assert_eq!(
		out.lines().collect::<Vec<_>>(),
		["true"; 2],
		"{engine}: {out}"
	);
	let svg = take(dir, "style.svg");
	let xml = std::str::from_utf8(&svg).unwrap();
	let marks = clipped_marks(xml);
	assert_eq!(marks.len(), 4);
	assert_eq!(marks[0].matches(r##"r="6" fill="#cc00aa""##).count(), 3);
	assert_eq!(marks[0].matches(r##"r="6" fill="#00aabb""##).count(), 1);
	assert_eq!(marks[3].matches("<circle ").count(), 2);
	let labels: Vec<_> = xml
		.split("aria-label=\"")
		.skip(1)
		.map(|s| s.split_once('"').unwrap().0)
		.collect();
	assert_eq!(&labels[..5], ["Rank", "B", "A", "C", "x"]);
	assert!(!labels.contains(&"red") && !labels.contains(&"blue"));
	for value in ["12.3", "12"] {
		assert!(labels.windows(3).any(|w| w == [value, "-0.5", "0"]));
	}
	(svg, take(dir, "style.png"))
}

fn distributions(binary: &Path, dir: &Path, engine: &str) -> (Vec<u8>, Vec<u8>) {
	let out = script(
		binary,
		dir,
		engine,
		include_str!("fixtures/distributions.rn"),
	);
	assert_eq!(
		out.lines().collect::<Vec<_>>(),
		["true"; 3],
		"{engine}: {out}"
	);
	let svg = take(dir, "distributions.svg");
	let xml = std::str::from_utf8(&svg).unwrap();
	assert!(xml.contains(r#"aria-label="count""#));
	let marks = clipped_marks(xml);
	assert_eq!(marks.len(), 4);
	assert_eq!(marks[0].matches("<rect ").count(), 3);
	for boxes in &marks[2..] {
		assert_eq!(boxes.matches("<circle ").count(), 2);
		assert_eq!(boxes.matches("<rect ").count(), 2);
		assert_eq!(boxes.matches("<line ").count(), 6);
	}
	(svg, take(dir, "distributions.png"))
}

fn violins(binary: &Path, dir: &Path, engine: &str) -> (Vec<u8>, Vec<u8>) {
	let out = script(binary, dir, engine, include_str!("fixtures/violins.rn"));
	assert_eq!(out.lines().collect::<Vec<_>>(), ["true"], "{engine}: {out}");
	let svg = take(dir, "violins.svg");
	let marks = clipped_marks(std::str::from_utf8(&svg).unwrap());
	assert_eq!(marks.len(), 2);
	// an area and an edge for each group with a spread, and every median
	assert_eq!(marks[0].matches("<path ").count(), 4);
	assert_eq!(marks[0].matches("<line ").count(), 3);
	assert_eq!(marks[1].matches("<path ").count(), 6);
	assert_eq!(marks[1].matches("<line ").count(), 4);
	(svg, take(dir, "violins.png"))
}

fn hexbins(binary: &Path, dir: &Path, engine: &str) -> (Vec<u8>, Vec<u8>) {
	let out = script(binary, dir, engine, include_str!("fixtures/hexbins.rn"));
	assert_eq!(out.lines().collect::<Vec<_>>(), ["true"], "{engine}: {out}");
	let svg = take(dir, "hexbins.svg");
	let xml = std::str::from_utf8(&svg).unwrap();
	// the area and the edge of four hexagons, and one key with a frame
	for marks in clipped_marks(xml) {
		assert_eq!(marks.matches("<path ").count(), 8);
	}
	assert_eq!(xml.matches("aria-label=\"count\"").count(), 1);
	assert!(xml.contains("aria-label=\"3\"") && xml.contains("#fde725"));
	assert_eq!(xml.matches("fill=\"#0d366b\"").count(), 1);
	(svg, take(dir, "hexbins.png"))
}

fn heatmaps(binary: &Path, dir: &Path, engine: &str) -> (Vec<u8>, Vec<u8>) {
	let out = script(binary, dir, engine, include_str!("fixtures/heatmaps.rn"));
	assert_eq!(out.lines().collect::<Vec<_>>(), ["true"], "{engine}: {out}");
	let svg = take(dir, "heatmaps.svg");
	let xml = std::str::from_utf8(&svg).unwrap();
	// four of six cells have a value
	for marks in clipped_marks(xml) {
		assert_eq!(marks.matches("<rect ").count(), 4);
	}
	assert_eq!(xml.matches("aria-label=\"margin\"").count(), 1);
	assert!(xml.contains("aria-label=\"-20\"") && xml.contains("aria-label=\"60\""));
	assert!(xml.contains("#fde725") && xml.contains("#053075"));
	(svg, take(dir, "heatmaps.png"))
}

fn bubbles(binary: &Path, dir: &Path, engine: &str) -> (Vec<u8>, Vec<u8>) {
	let out = script(binary, dir, engine, include_str!("fixtures/bubbles.rn"));
	assert_eq!(out.lines().collect::<Vec<_>>(), ["true"], "{engine}: {out}");
	let svg = take(dir, "bubbles.svg");
	let xml = std::str::from_utf8(&svg).unwrap();
	// four of five rows have all their numbers
	let circles = clipped_marks(xml)
		.iter()
		.map(|marks| marks.matches("<circle ").count())
		.collect::<Vec<_>>();
	assert_eq!(circles, [4, 5, 4]);
	assert_eq!(xml.matches("aria-label=\"people\"").count(), 2);
	assert_eq!(xml.matches("aria-label=\"growth\"").count(), 2);
	assert!(xml.contains("fill-opacity=\"0.7\"") && xml.contains("#fde725"));
	(svg, take(dir, "bubbles.png"))
}

fn error_bars(binary: &Path, dir: &Path, engine: &str) -> (Vec<u8>, Vec<u8>) {
	let out = script(binary, dir, engine, include_str!("fixtures/errors.rn"));
	assert_eq!(out.lines().collect::<Vec<_>>(), ["true"], "{engine}: {out}");
	let svg = take(dir, "errors.svg");
	let xml = std::str::from_utf8(&svg).unwrap();
	// one row of six has no error, and a line is a path too
	let paths = clipped_marks(xml)
		.iter()
		.map(|marks| marks.matches("<path ").count())
		.collect::<Vec<_>>();
	assert_eq!(paths, [5, 7, 6]);
	(svg, take(dir, "errors.png"))
}

fn range_bars(binary: &Path, dir: &Path, engine: &str) -> (Vec<u8>, Vec<u8>) {
	let out = script(binary, dir, engine, include_str!("fixtures/ranges.rn"));
	assert_eq!(out.lines().collect::<Vec<_>>(), ["true"], "{engine}: {out}");
	let svg = take(dir, "ranges.svg");
	let xml = std::str::from_utf8(&svg).unwrap();
	// one of the four months has no lowest temperature
	let bars = clipped_marks(xml)
		.iter()
		.map(|marks| marks.matches("<rect ").count())
		.collect::<Vec<_>>();
	assert_eq!(bars, [3, 4, 4]);
	(svg, take(dir, "ranges.png"))
}

fn waterfalls(binary: &Path, dir: &Path, engine: &str) -> (Vec<u8>, Vec<u8>) {
	let out = script(binary, dir, engine, include_str!("fixtures/waterfalls.rn"));
	assert_eq!(out.lines().collect::<Vec<_>>(), ["true"], "{engine}: {out}");
	let svg = take(dir, "waterfalls.svg");
	let xml = std::str::from_utf8(&svg).unwrap();
	// six bars, and one of the four changes of the other chart is missing
	let bars = clipped_marks(xml)
		.iter()
		.map(|marks| marks.matches("<rect ").count())
		.collect::<Vec<_>>();
	assert_eq!(bars, [6, 3]);
	assert_eq!(xml.matches("aria-label=\"increase\"").count(), 2);
	assert_eq!(xml.matches("aria-label=\"total\"").count(), 1);
	for change in ["-41", "+12", "+5", "-9", "+7"] {
		assert!(
			xml.contains(&format!("aria-label=\"{change}\"")),
			"{change}"
		);
	}
	(svg, take(dir, "waterfalls.png"))
}

fn values(binary: &Path, dir: &Path, engine: &str) -> (Vec<u8>, Vec<u8>) {
	let out = script(binary, dir, engine, include_str!("fixtures/values.rn"));
	assert_eq!(out.lines().collect::<Vec<_>>(), ["true"], "{engine}: {out}");
	let svg = take(dir, "values.svg");
	let xml = std::str::from_utf8(&svg).unwrap();
	let count = |text: &str| xml.matches(&format!("aria-label=\"{text}\"")).count();
	// a segment of 13.5 is too thin for its value, and 1 % too narrow
	assert_eq!([count("820"), count("410"), count("13.5")], [1, 1, 0]);
	assert_eq!([count("66"), count("33"), count("1.1")], [1, 1, 0]);
	(svg, take(dir, "values.png"))
}

fn point_names(binary: &Path, dir: &Path, engine: &str) -> (Vec<u8>, Vec<u8>) {
	let out = script(binary, dir, engine, include_str!("fixtures/names.rn"));
	assert_eq!(out.lines().collect::<Vec<_>>(), ["true"], "{engine}: {out}");
	let svg = take(dir, "names.svg");
	let xml = std::str::from_utf8(&svg).unwrap();
	let count = |text: &str| xml.matches(&format!("aria-label=\"{text}\"")).count();
	// one city has no name in the data
	assert_eq!([count("Lima"), count("Oslo"), count("Cairo")], [2, 2, 2]);
	// a line for each of the two series, and one through all points
	let lines = clipped_marks(xml)
		.iter()
		.map(|marks| marks.matches("<line ").count())
		.collect::<Vec<_>>();
	assert_eq!(lines, [1, 2, 0]);
	(svg, take(dir, "names.png"))
}

fn bands(binary: &Path, dir: &Path, engine: &str) -> (Vec<u8>, Vec<u8>) {
	let out = script(binary, dir, engine, include_str!("fixtures/bands.rn"));
	assert_eq!(out.lines().collect::<Vec<_>>(), ["true"], "{engine}: {out}");
	let svg = take(dir, "bands.svg");
	let xml = std::str::from_utf8(&svg).unwrap();
	// one area, one for each of two series, and two around a gap
	let areas = clipped_marks(xml)
		.iter()
		.map(|marks| marks.matches("fill-opacity=\"0.3\"").count())
		.collect::<Vec<_>>();
	assert_eq!(areas, [1, 2, 2]);
	(svg, take(dir, "bands.png"))
}

/// Bars and bins that cover periods of the calendar.
fn periods(binary: &Path, dir: &Path, engine: &str) -> (Vec<u8>, Vec<u8>) {
	let out = script(binary, dir, engine, include_str!("fixtures/periods.rn"));
	assert_eq!(out, "", "{engine}");
	let svg = take(dir, "periods.svg");
	let xml = std::str::from_utf8(&svg).unwrap();
	let count = |text: &str| xml.matches(&format!("aria-label=\"{text}\"")).count();
	// each month of a year has its name, and the values stand at their bars
	for (text, times) in [("Dec", 1), ("2026 Jan", 1), ("77", 3), ("Oct 31, 2027", 1)] {
		assert_eq!(count(text), times, "{text}");
	}
	(svg, take(dir, "periods.png"))
}

/// Axes of moments, from 145 years to 40 milliseconds.
fn times(binary: &Path, dir: &Path, engine: &str) -> (Vec<u8>, Vec<u8>) {
	let out = script(binary, dir, engine, include_str!("fixtures/times.rn"));
	assert_eq!(out, "", "{engine}");
	let svg = take(dir, "times.svg");
	let xml = std::str::from_utf8(&svg).unwrap();
	let count = |text: &str| xml.matches(&format!("aria-label=\"{text}\"")).count();
	// the year once in each chart, and again where it changes
	for (text, times) in [
		("1880", 1),
		("Jan 1, 2027 12:30", 1),
		("05.240", 1),
		("Oct 31, 2027", 1),
		("Mar 28, 2027", 1),
		("2026 Sep", 1),
		("2027 Jan", 1),
	] {
		assert_eq!(count(text), times, "{text}");
	}
	(svg, take(dir, "times.png"))
}

/// Three plot types that are files in Rune, and shapes with a mark.
fn shapes(binary: &Path, dir: &Path, engine: &str) -> (Vec<u8>, Vec<u8>) {
	for (name, source) in [
		("contour.rn", include_str!("fixtures/shapes/contour.rn")),
		("quiver.rn", include_str!("fixtures/shapes/quiver.rn")),
		("events.rn", include_str!("fixtures/shapes/events.rn")),
	] {
		fs::write(dir.join(name), source).unwrap();
	}
	let out = script(binary, dir, engine, include_str!("fixtures/shapes.rn"));
	assert_eq!(
		out.lines().collect::<Vec<_>>(),
		["true", "3", "3"],
		"{engine}: {out}"
	);
	let svg = take(dir, "shapes.svg");
	let xml = std::str::from_utf8(&svg).unwrap();
	let marks = clipped_marks(xml);
	let count = |what: &str| {
		marks
			.iter()
			.map(|m| m.matches(what).count())
			.collect::<Vec<_>>()
	};
	// seven levels, a line and a head for each of 247 arrows, then 120 events
	assert_eq!(count("stroke-width=\"2\"")[..3], [7, 0, 0]);
	assert_eq!(count("Z\"")[1], 246);
	assert_eq!(
		marks[2]
			.lines()
			.filter(|l| l.contains("stroke-width=\"1.5\""))
			.map(|l| l.matches('M').count())
			.sum::<usize>(),
		120
	);
	assert!(xml.contains("aria-label=\"first peak\""));
	(svg, take(dir, "shapes.png"))
}

fn candles(binary: &Path, dir: &Path, engine: &str) -> (Vec<u8>, Vec<u8>) {
	let out = script(binary, dir, engine, include_str!("fixtures/candles.rn"));
	assert_eq!(out.lines().collect::<Vec<_>>(), ["true"], "{engine}: {out}");
	let svg = take(dir, "candles.svg");
	let xml = std::str::from_utf8(&svg).unwrap();
	// the days that rise are hollow
	let hollow = clipped_marks(xml)
		.iter()
		.map(|marks| marks.matches("fill=\"none\" stroke").count())
		.collect::<Vec<_>>();
	assert_eq!(hollow[0], 4, "{hollow:?}");
	(svg, take(dir, "candles.png"))
}

fn areas(binary: &Path, dir: &Path, engine: &str) -> (Vec<u8>, Vec<u8>) {
	let out = script(binary, dir, engine, include_str!("fixtures/areas.rn"));
	assert_eq!(out.lines().collect::<Vec<_>>(), ["true"], "{engine}: {out}");
	let svg = take(dir, "areas.svg");
	let xml = std::str::from_utf8(&svg).unwrap();
	// three series, their shares, and one series in two pieces
	let areas = clipped_marks(xml)
		.iter()
		.map(|marks| marks.matches("Z\"").count())
		.collect::<Vec<_>>();
	assert_eq!(areas, [3, 3, 2]);
	(svg, take(dir, "areas.png"))
}

fn pies(binary: &Path, dir: &Path, engine: &str) -> (Vec<u8>, Vec<u8>) {
	let out = script(binary, dir, engine, include_str!("fixtures/pies.rn"));
	assert_eq!(out.lines().collect::<Vec<_>>(), ["true"], "{engine}: {out}");
	let svg = take(dir, "pies.svg");
	let xml = std::str::from_utf8(&svg).unwrap();
	// five, five and one, and two and three in the facets
	assert_eq!(xml.matches("Z\" fill").count(), 16);
	assert!(xml.contains("aria-label=\"41.2%\""));
	(svg, take(dir, "pies.png"))
}

fn funnels(binary: &Path, dir: &Path, engine: &str) -> (Vec<u8>, Vec<u8>) {
	let out = script(binary, dir, engine, include_str!("fixtures/funnels.rn"));
	assert_eq!(out.lines().collect::<Vec<_>>(), ["true"], "{engine}: {out}");
	let svg = take(dir, "funnels.svg");
	let xml = std::str::from_utf8(&svg).unwrap();
	assert_eq!(xml.matches("Z\" fill").count(), 14);
	assert!(xml.contains("aria-label=\"0.75%\""));
	(svg, take(dir, "funnels.png"))
}

fn dials(binary: &Path, dir: &Path, engine: &str) -> (Vec<u8>, Vec<u8>) {
	let out = script(binary, dir, engine, include_str!("fixtures/dials.rn"));
	assert_eq!(out.lines().collect::<Vec<_>>(), ["true"], "{engine}: {out}");
	let svg = take(dir, "dials.svg");
	let xml = std::str::from_utf8(&svg).unwrap();
	// a track for each of 8 rings, and a part of 7
	assert_eq!(xml.matches("Z\" fill").count(), 15);
	assert!(xml.contains("aria-label=\"72%\""));
	(svg, take(dir, "dials.png"))
}

fn wide(binary: &Path, dir: &Path, engine: &str) -> (Vec<u8>, Vec<u8>) {
	let out = script(binary, dir, engine, include_str!("fixtures/wide.rn"));
	assert_eq!(out.lines().collect::<Vec<_>>(), ["true"], "{engine}: {out}");
	let svg = take(dir, "wide.svg");
	let xml = std::str::from_utf8(&svg).unwrap();
	// three rows, three rows, and one in each of two facets
	assert_eq!(xml.matches("fill-opacity=\"0.3\"").count(), 8);
	assert!(xml.contains("aria-label=\"160 to 250\""));
	(svg, take(dir, "wide.png"))
}

fn layers(binary: &Path, dir: &Path, engine: &str) -> (Vec<u8>, Vec<u8>) {
	let out = script(binary, dir, engine, include_str!("fixtures/layers.rn"));
	assert_eq!(out.lines().collect::<Vec<_>>(), ["true"], "{engine}: {out}");
	let svg = take(dir, "layers.svg");
	let xml = std::str::from_utf8(&svg).unwrap();
	let marks = clipped_marks(xml);
	assert_eq!(marks.len(), 4);
	for label in ["low", "high", "sample", "limit"] {
		assert!(xml.contains(&format!("aria-label=\"{label}\"")));
	}
	// A line under a scatter, followed by two dashed rules.
	assert!(marks[0].find("<path ").unwrap() < marks[0].find("<circle ").unwrap());
	assert_eq!(marks[0].matches("<path ").count(), 3);
	assert_eq!(marks[0].matches("#34ab78").count(), 3);
	for path in marks[0].split("<path ").skip(2) {
		assert!(path.matches('M').count() > 1);
	}
	// Shared series keep their colors across marks, in either paint order.
	assert!(marks[1].find("<circle ").unwrap() < marks[1].find("<path ").unwrap());
	assert_eq!(marks[1].matches("#780012").count(), 3);
	assert_eq!(marks[2].matches("<rect ").count(), 6);
	assert_eq!(marks[3].matches("#780012").count(), 4);
	(svg, take(dir, "layers.png"))
}

fn stack(binary: &Path, dir: &Path, engine: &str) -> (Vec<u8>, Vec<u8>) {
	let out = script(binary, dir, engine, include_str!("fixtures/stack.rn"));
	assert_eq!(
		out.lines().collect::<Vec<_>>(),
		["true"; 3],
		"{engine}: {out}"
	);
	let svg = take(dir, "stack.svg");
	let xml = std::str::from_utf8(&svg).unwrap();
	let marks = clipped_marks(xml);
	assert_eq!(marks.len(), 4);
	for label in ["7", "-2", "3", "share (%)", "100"] {
		assert!(xml.contains(&format!("aria-label=\"{label}\"")));
	}
	for group in [marks[0], marks[1], marks[3]] {
		let colors: Vec<_> = group
			.split("<rect ")
			.skip(1)
			.map(|r| {
				r.split_once("fill=\"")
					.unwrap()
					.1
					.split('"')
					.next()
					.unwrap()
			})
			.collect();
		assert_eq!(
			colors,
			["#bd3745", "#27558d", "#258564", "#bd3745", "#258564"]
		);
	}
	assert_eq!(marks[2].matches("<rect ").count(), 2);
	assert_eq!(marks[2].matches("<path ").count(), 1);
	assert_eq!(marks[3].matches("<circle ").count(), 2);
	assert!(marks[3].rfind("<rect ").unwrap() < marks[3].find("<circle ").unwrap());
	(svg, take(dir, "stack.png"))
}

fn markers(binary: &Path, dir: &Path, engine: &str) -> (Vec<u8>, Vec<u8>) {
	let out = script(binary, dir, engine, include_str!("fixtures/markers.rn"));
	assert_eq!(
		out.lines().collect::<Vec<_>>(),
		["true"; 2],
		"{engine}: {out}"
	);
	let svg = take(dir, "markers.svg");
	let xml = std::str::from_utf8(&svg).unwrap();
	let marks = clipped_marks(xml);
	assert_eq!(marks.len(), 2);
	assert!(xml.contains("fill=\"#f2f1ed\""));
	for axis in ["x", "y"] {
		assert_eq!(xml.matches(&format!("aria-label=\"{axis}\"")).count(), 1);
	}
	assert_eq!(marks[0].matches("<circle ").count(), 1);
	assert_eq!(marks[0].matches("<path ").count(), 7);
	// The first series is focused. It keeps its color and paints last.
	assert!(marks[1].rfind("#27558d").unwrap() < marks[1].find("#bd3745").unwrap());
	assert!(marks[1].contains("stroke=\"#bd3745\" stroke-width=\"3.2\""));
	assert_eq!(marks[1].matches("r=\"3.9\"").count(), 2);
	(svg, take(dir, "markers.png"))
}

fn facets(binary: &Path, dir: &Path, engine: &str) -> (Vec<u8>, Vec<u8>) {
	let out = script(binary, dir, engine, include_str!("fixtures/facets.rn"));
	assert_eq!(
		out.lines().collect::<Vec<_>>(),
		["true", "5 4 0", "true"],
		"{engine}: {out}"
	);
	let svg = take(dir, "facets.svg");
	let xml = std::str::from_utf8(&svg).unwrap();
	let panels = clipped_marks(xml);
	assert_eq!(panels.len(), 4);
	for name in ["Cold", "Warm", "North", "East", "South", "West"] {
		assert_eq!(xml.matches(&format!("aria-label=\"{name}\"")).count(), 1);
	}
	// East has only Warm, South only Cold. They retain the same color and slot.
	for (panel, (cold, warm)) in panels.iter().zip([(2, 2), (0, 2), (2, 0), (2, 2)]) {
		assert_eq!(panel.matches("#255096").count(), cold);
		assert_eq!(panel.matches("#c7571c").count(), warm);
	}
	let lefts = |panel: &str| {
		panel
			.split("<rect x=\"")
			.skip(1)
			.map(|r| r.split('"').next().unwrap().parse::<f64>().unwrap())
			.collect::<Vec<_>>()
	};
	assert_eq!(lefts(panels[1]), [lefts(panels[3])[0], lefts(panels[3])[2]]);
	assert_eq!(lefts(panels[2]), [lefts(panels[0])[0], lefts(panels[0])[2]]);

	let sparse = take(dir, "sparse.svg");
	let xml = std::str::from_utf8(&sparse).unwrap();
	assert_eq!(xml.matches("aria-label=\"Absent\"").count(), 1);
	let dots = clipped_marks(xml);
	assert_eq!(dots.len(), 2);
	assert!(dots[0].contains("<path ") && dots[0].contains("#f47230"));
	assert!(dots[1].contains("<circle ") && dots[1].contains("r=\"3.9\""));

	let across = take(dir, "across.svg");
	let xml = std::str::from_utf8(&across).unwrap();
	// The bar series use squares, the scatter uses a circle.
	let legend = xml.split_once("aria-label=\"North\"").unwrap().0;
	assert_eq!(legend.matches("<circle ").count(), 1);
	assert!(legend.contains("aria-label=\"ms\""));
	let panels = clipped_marks(xml);
	assert_eq!(panels.len(), 4);
	for panel in panels {
		assert!(panel.contains("<circle ") && panel.contains("<rect ") && panel.contains("<path "));
	}
	let trends = take(dir, "trends.svg");
	let xml = std::str::from_utf8(&trends).unwrap();
	let legend = xml.split_once("aria-label=\"East\"").unwrap().0;
	assert_eq!(legend.matches("<circle ").count(), 1);
	assert_eq!(legend.matches("<line ").count(), 2);
	(svg, take(dir, "facets.png"))
}

fn poster(binary: &Path, dir: &Path, engine: &str) -> (Vec<u8>, Vec<u8>) {
	let out = script(binary, dir, engine, include_str!("fixtures/poster.rn"));
	assert_eq!(
		out.lines().collect::<Vec<_>>(),
		["true"; 3],
		"{engine}: {out}"
	);
	let svg = take(dir, "poster.svg");
	let xml = std::str::from_utf8(&svg).unwrap();
	assert!(xml.contains("<linearGradient "));
	assert!(xml.contains("Rust &amp; Rune"));
	assert!(xml.contains(r#"stroke-opacity="0.75""#));
	assert!(xml.contains(r#"fill-opacity="0.5""#));
	assert_eq!(xml.matches("<circle ").count(), 2);
	assert_eq!(xml.matches("<polygon ").count(), 3);
	assert_eq!(xml.matches("<polyline ").count(), 1);
	let png = take(dir, "poster.png");
	assert_eq!(&png[16..20], &480u32.to_be_bytes());
	assert_eq!(&png[20..24], &280u32.to_be_bytes());
	(svg, png)
}

// Opt in with cargo test --release --test files -- --million.
fn million(dir: &Path, vm: &Path) {
	const ROWS: usize = 1_000_000;
	for (name, modulus) in [("x.bin", ROWS), ("y.bin", 1000)] {
		let bytes = (0..ROWS).flat_map(|i| ((i % modulus) as f64).to_le_bytes());
		fs::write(dir.join(name), bytes.collect::<Vec<_>>()).unwrap();
	}
	let source = include_str!("fixtures/million.rn");
	for mark in ["line", "scatter"] {
		for format in ["svg", "png"] {
			let render = |binary: &Path, engine| {
				script_with_args(binary, dir, engine, source, &[mark, format]);
				take(dir, &format!("result.{format}"))
			};
			let a = render(Path::new(env!("CARGO_BIN_EXE_rnx-plot")), "execution");
			let b = render(vm, "legacy");
			assert!(a == b, "{mark} {format} differs");
			if format == "svg" {
				let marks = clipped_marks(std::str::from_utf8(&a).unwrap());
				let n = if mark == "line" {
					marks[0].matches(['M', 'L']).count()
				} else {
					marks[0].matches("<circle ").count()
				};
				assert_eq!(n, ROWS);
			} else {
				assert_eq!(&a[..8], b"\x89PNG\r\n\x1a\n");
				assert_eq!(&a[16..20], &960u32.to_be_bytes());
				assert_eq!(&a[20..24], &540u32.to_be_bytes());
			}
		}
	}
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
	if env::args().nth(1).as_deref() == Some("run") {
		return rnx::main_with(rnx::Extensions::none().with("plot", rnx_plot::build).with(
			"fixture",
			|module| {
				module
					.function("legacy", || ())
					.build()
					.map_err(|e| e.to_string())?;
				Ok(vec![])
			},
		));
	}
	let dir = env::temp_dir().join(format!("rnx-plot-files-{}", std::process::id()));
	fs::create_dir(&dir)?;
	fs::write(dir.join("page.rn"), include_str!("../rune/page.rn"))?;
	let execution = run(Path::new(env!("CARGO_BIN_EXE_rnx-plot")), &dir, "execution");
	let vm = env::current_exe()?;
	let reference = run(&vm, &dir, "legacy");
	fs::write(dir.join("chart.rn"), include_str!("../rune/chart.rn"))?;
	let encode = |v: [f64; 11]| v.into_iter().flat_map(f64::to_le_bytes).collect::<Vec<_>>();
	fs::write(dir.join("x.bin"), encode(std::array::from_fn(|i| i as f64)))?;
	fs::write(
		dir.join("y.bin"),
		encode([
			1.25,
			-2.0,
			f64::NAN,
			0.0,
			1.0,
			2.0,
			3.25,
			f64::INFINITY,
			42.0,
			9.0,
			5.0,
		]),
	)?;
	// Rows 2, 7 and 8 are missing. Unused high bits are set.
	fs::write(dir.join("mask.bin"), [0x7b, 0xfe])?;
	fs::write(dir.join("empty.bin"), [])?;
	fs::write(dir.join("one.bin"), [0])?;
	type Render = fn(&Path, &Path, &str) -> (Vec<u8>, Vec<u8>);
	let check = |name: &str, render: Render| {
		let a = render(Path::new(env!("CARGO_BIN_EXE_rnx-plot")), &dir, "execution");
		let b = render(&vm, &dir, "legacy");
		assert!(a.0 == b.0, "{name} SVG differs");
		assert!(a.1 == b.1, "{name} PNG differs");
		BROUGHT.store(true, Relaxed);
		for (binary, engine) in [
			(Path::new(env!("CARGO_BIN_EXE_rnx-plot")), "execution"),
			(&vm, "legacy"),
		] {
			let brought = render(binary, &dir, engine);
			assert!(a == brought, "{name} differs with plot::chart, {engine}");
		}
		BROUGHT.store(false, Relaxed);
	};
	check("charts", charts);
	check("log", log_axes);
	check("packed", packed);
	check("style", style);
	check("distributions", distributions);
	check("violins", violins);
	check("hexbins", hexbins);
	check("heatmaps", heatmaps);
	check("bubbles", bubbles);
	check("errors", error_bars);
	check("ranges", range_bars);
	check("waterfalls", waterfalls);
	check("values", values);
	check("names", point_names);
	check("bands", bands);
	check("candles", candles);
	check("shapes", shapes);
	check("times", times);
	check("periods", periods);
	check("areas", areas);
	check("pies", pies);
	check("funnels", funnels);
	check("wide", wide);
	check("dials", dials);
	check("layers", layers);
	fs::write(
		dir.join("stack.bin"),
		[1.0f64, 0., 3., 0., 0., 0.]
			.into_iter()
			.flat_map(f64::to_le_bytes)
			.collect::<Vec<_>>(),
	)?;
	check("stack", stack);
	check("markers", markers);
	check("facets", facets);
	fs::copy(
		Path::new(env!("CARGO_MANIFEST_DIR")).join("core/fonts/DejaVuSans.ttf"),
		dir.join("sans.ttf"),
	)?;
	check("poster", poster);
	check("beside", beside);
	if env::args().any(|arg| arg == "--million") {
		million(&dir, &vm);
	}
	fs::remove_dir_all(dir)?;
	assert_eq!(execution.0, reference.0);
	assert!(execution.1 == reference.1, "SVG differs");
	assert!(execution.2 == reference.2, "PNG differs");
	Ok(())
}
