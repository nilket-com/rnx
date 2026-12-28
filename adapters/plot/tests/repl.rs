//! The same field rules apply to legacy values and execution snapshots.
use std::io::Write;
use std::process::{Command, Stdio};

fn repl(engine: &str, source: &str) -> String {
	let mut child = Command::new(env!("CARGO_BIN_EXE_rnx-plot"))
		.args(["--color=never", "repl", &format!("--engine={engine}")])
		.env("RNX_CONFIG", "")
		.env_remove("RNX_MEMORY_CEILING")
		.env_remove("RNX_SESSION_STORE_BYTES")
		.stdin(Stdio::piped())
		.stdout(Stdio::piped())
		.stderr(Stdio::piped())
		.spawn()
		.unwrap();
	child
		.stdin
		.take()
		.unwrap()
		.write_all(source.as_bytes())
		.unwrap();
	let result = child.wait_with_output().unwrap();
	assert!(result.status.success(), "{result:?}");
	format!(
		"{}{}",
		String::from_utf8(result.stdout).unwrap(),
		String::from_utf8(result.stderr).unwrap()
	)
}

#[test]
fn session_routes() {
	let source = r##"let p = #{width:10,height:10,background:"#ffffff",items:[]};
plot::text_width("x","sans",10.0).is_ok()
plot::text_width("x","unknown",10.0)
plot::svg(p).is_ok()
plot::png(p,"2x").is_ok()
plot::svg(p).is_ok()
"##;
	for (engine, successes) in [("legacy", 4), ("execution", 3)] {
		let out = repl(engine, source);
		assert_eq!(
			out.lines().filter(|line| *line == "true").count(),
			successes,
			"{out}"
		);
		assert!(out.contains("Err(\"font:"), "{out}");
		assert_eq!(
			out.contains("refused: plot::png"),
			engine == "execution",
			"{out}"
		);
	}
}

#[test]
fn invalid_pages_name_the_field() {
	let cases = [
		("true", "page"),
		(
			r##"#{width:1,height:2,background:"#000000",items:[],extra:0}"##,
			"extra",
		),
		(
			r##"#{width:1u64,height:2,background:"#000000",items:[]}"##,
			"width",
		),
		(
			r##"#{width:1,height:2,background:"red",items:[]}"##,
			"background",
		),
		(
			r##"#{width:1,height:2,background:"#000000",items:()}"##,
			"items",
		),
		(r##"bad(#{kind:"ellipse"})"##, "items[1].kind"),
		(
			r##"bad(#{kind:"line",x1:1,y1:2,x2:3,y2:4})"##,
			"items[1].stroke",
		),
		(
			r##"bad(#{kind:"line",x1:1,y1:2,x2:3,y2:4,radius:0})"##,
			"items[1].radius",
		),
		(
			r##"bad(#{kind:"rect",stroke_width:1})"##,
			"items[1].stroke_width",
		),
		(
			r##"bad(#{kind:"rect",x:0,y:0,width:0.0/0.0,height:1})"##,
			"items[1].width",
		),
		(
			r##"bad(#{kind:"rect",x:0,y:0,width:1,height:2,fill:"bad"})"##,
			"items[1].fill",
		),
		(
			r##"bad(#{kind:"text",text:"x",x:1,y:2,font:"other"})"##,
			"items[1].font",
		),
		(
			r##"bad(#{kind:"text",text:"x",x:1,y:2,font:"mono",size:1,fill:"#000000",anchor:"left"})"##,
			"items[1].anchor",
		),
	];
	let mut source = String::from(
		"fn bad(item) { #{width:10,height:10,background:\"#ffffff\",items:[#{kind:\"rect\",x:0,y:0,width:1,height:1},item]} }\n",
	);
	for (expr, _) in cases {
		source.push_str(&format!("plot::svg({expr})\n"));
	}
	for engine in ["execution", "legacy"] {
		let out = repl(engine, &source);
		let actual: Vec<_> = out
			.lines()
			.filter_map(|line| {
				line.strip_prefix("Err(\"")?
					.split_once(':')
					.map(|pair| pair.0)
			})
			.collect();
		assert_eq!(actual, cases.map(|(_, path)| path), "{out}");
	}
}

#[test]
fn repeated_items_count_each_text_and_invalid_containers_stop() {
	let source = r##"fn render(items) { plot::svg(#{width:1,height:1,background:"#000000",items:items}) }
let v=[]; v.push(v); render(v)
let a=[]; let p=#{width:1,height:2,background:"#000000",items:a}; a.push(p); plot::svg(p)
let deep=[]; for i in 0..80 { deep=[deep]; }; render(deep)
let many=[]; many.resize(100001,0); render(many)
let s="a";for i in 0..19 {s=s+s;}; s=s+"a"; let t=#{kind:"text",x:0,y:1,text:s,size:1,font:"mono",fill:"#ffffff"}; render([t,t])
"##;
	for engine in ["execution", "legacy"] {
		let out = repl(engine, source);
		assert_eq!(out.matches("Err(\"items[0]: cycle").count(), 2, "{out}");
		assert!(out.contains("items[0]: expected object"), "{out}");
		assert!(out.contains("items: 100001 items, at most 100000"), "{out}");
		assert!(
			out.contains("items[1].text: the page has more than 1048576 bytes"),
			"{out}"
		);
	}
}

#[test]
fn invalid_chart_inputs_name_the_field_on_both_engines() {
	let mut source = String::from(
		r##"fn chart(data, figure) { #{kind:"chart",x:0,y:0,width:600,height:400,data,figure} }
fn render(items) { plot::svg(#{width:600,height:400,background:"#ffffff",items}) }
let line=#{kind:"line",x:"a",y:"b"}; let d=#{a:[1,2],b:[3,4]};
let bar=#{kind:"bar",x:"a",y:"b"}; let dots=#{kind:"scatter",x:"a",y:"b",series:"s"};
"##,
	);
	let too_many = format!(
		"chart(d, [{}])",
		vec!["line"; rnx_plot_core::MAX_PARTS + 1].join(",")
	);
	let cases = [
		("chart(d, [])", "figure"),
		("chart(d, [line,bar])", "figure[1].x"),
		(
			r#"chart(d, [#{kind:"title",text:"T"},#{kind:"line",x:"a",y:"absent"}])"#,
			"figure[1].y",
		),
		("chart(#{a:[1], b:[2,3]},[line])", "data.b"),
		("chart(#{a:[1,0.0/0.0],b:[1,()]}, [line])", "data.a[1]"),
		("chart(#{a:[1],b:[1.0/0.0]}, [line])", "data.b[0]"),
		("chart(#{a:[None],b:[1]}, [bar])", "data.a[0]"),
		(r#"chart(#{a:["A","A"],b:[None,1]}, [bar])"#, "data.a[1]"),
		(r#"chart(#{a:[1],b:[None],s:[()]}, [dots])"#, "data.s[0]"),
		(
			r#"chart(d, [#{kind:"x_axis",bounds:[1,1]},line])"#,
			"figure[0].bounds",
		),
		(
			r#"chart(d, [line,#{kind:"y_axis",tick_step:0}])"#,
			"figure[1].tick_step",
		),
		(
			r#"chart(d, [#{kind:"scatter",x:"a",y:"b",point_size:0}])"#,
			"figure[0].point_size",
		),
		("chart([], [])", "data"),
		("chart(#{a:1}, [])", "data.a"),
		("chart(#{z:[true],a:[1,(),None,\"s\"]}, [])", "data.a[3]"),
		("chart(#{a:[None,\"s\",0.5]}, [])", "data.a[2]"),
		("chart(#{a:[(1,2)]}, [])", "data.a[0]"),
		("chart(#{a:[1u64]}, [])", "data.a[0]"),
		("chart(#{a:[Some(2)]}, [])", "data.a[0]"),
		("chart(d, ())", "figure"),
		(too_many.as_str(), "figure"),
		("chart(d, [line, ()])", "figure[1]"),
		("chart(d, [#{kind:\"circle\"}])", "figure[0].kind"),
		("chart(d, [#{kind:\"title\",text:false}])", "figure[0].text"),
		("chart(d, [#{kind:\"bar\",x:\"a\"}])", "figure[0].y"),
		(
			"chart(d, [#{kind:\"line\",point_size:false}])",
			"figure[0].point_size",
		),
		(
			"chart(d, [#{kind:\"scatter\",x:\"a\",y:\"b\",series:1}])",
			"figure[0].series",
		),
		(
			"chart(d, [line, #{kind:\"y_axis\",bounds:[0]}])",
			"figure[1].bounds",
		),
		(
			"chart(d, [line, #{kind:\"x_axis\",bounds:[0,true]}])",
			"figure[1].bounds[1]",
		),
		(
			"chart(d, [line, #{kind:\"x_axis\",tick_step:()}])",
			"figure[1].tick_step",
		),
	];
	for (expr, _) in cases {
		source.push_str(&format!("render([{expr}])\n"));
	}
	source.push_str("let v=[]; v.push(v); render([chart(#{a:v},[line])])\n");
	for engine in ["execution", "legacy"] {
		let out = repl(engine, &source);
		let paths: Vec<_> = out
			.lines()
			.filter_map(|line| {
				line.strip_prefix("Err(\"items[0].")?
					.split_once(':')
					.map(|p| p.0)
			})
			.collect();
		let mut expected = cases.map(|(_, path)| path).to_vec();
		expected.push("data.a[0]");
		assert_eq!(paths, expected, "{engine}: {out}");
		assert!(out.contains("items[0].data.a[0]: cycle"), "{out}");
		assert!(out.contains("data.a[1]: is the same bar as row 0"), "{out}");
	}
}

#[test]
fn picture_is_a_reusable_native_result_on_both_engines() {
	let source = r##"let page = #{width:320.1,height:180,background:"#223344",items:[]};
let pic = plot::show(page)?;
pic
plot::show(page)?
format!("{}", pic)
"##;
	for engine in ["legacy", "execution"] {
		let out = repl(engine, source);
		assert_eq!(out.matches("<plot 321x180>").count(), 3, "{engine}: {out}");
	}
}

#[test]
fn a_wrong_page_in_a_cell_gives_what_the_readme_says() {
	let readme = include_str!("../README.md");
	let field = "error: width: must be from 1 to 20000";
	let unread = "Expected type `std::tuple::Tuple` but found `std::result::Result`";
	let value = "Err(\"width: must be from 1 to 20000\")";
	for text in [field, unread, value] {
		assert!(readme.lines().any(|line| line == text), "{text}");
	}
	let refused = "refused: ";
	// each form in a session of its own, so that they cannot swap their texts
	for (engine, form, expected) in [
		("legacy", "plot::show(page)?", unread),
		("legacy", "plot::show(page)", value),
		("execution", "plot::show(page)?", field),
		("execution", "plot::show(page)", refused),
	] {
		let page = r##"let page = #{width:0.5,height:180,background:"#223344",items:[]};"##;
		let out = repl(engine, &format!("{page}\n{form}\n40+2\n"));
		for text in [field, unread, value, refused] {
			assert_eq!(
				out.contains(text),
				text == expected,
				"{engine} {form}: {out}"
			);
		}
		assert!(
			out.lines().any(|line| line == "42"),
			"{engine} {form}: {out}"
		);
	}
}

#[test]
fn a_helper_gives_the_page_and_a_page_too_large_names_no_scale() {
	let source = r##"fn draw(w) { #{width:w,height:w,background:"#223344",items:[]} }
plot::show(draw(320))?
match plot::svg(draw(20000)) { Ok(_) => "as svg", Err(e) => e }
"##;
	for engine in ["legacy", "execution"] {
		let out = repl(engine, source);
		assert!(out.contains("<plot 320x320>"), "{engine}: {out}");
		assert!(out.contains("as svg"), "{engine}: {out}");
	}
	let large = "page: at 2x it has 40000 x 40000 pixels, at most 33554432 in all";
	let page = r##"#{width:20000,height:20000,background:"#223344",items:[]}"##;
	let out = repl("legacy", &format!("plot::show({page})\n"));
	assert!(out.contains(&format!("Err(\"{large}\")")), "{out}");
	let out = repl("execution", &format!("plot::show({page})?\n"));
	assert!(out.contains(&format!("error: {large}")), "{out}");
}
