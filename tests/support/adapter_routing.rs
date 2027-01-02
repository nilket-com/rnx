//! Actual adapter executables share the one-shot routing contract. Raw streams
//! and exit statuses are retained; debug selection uses a separate invocation.
#[path = "final_output.rs"]
mod final_output;
#[path = "legacy_file_oracle.rs"]
mod legacy_file_oracle;

use std::{
	fs,
	path::Path,
	process::{Command, Output, Stdio},
	time::{SystemTime, UNIX_EPOCH},
};

fn invoke(binary: &Path, input: &Path, native: bool, debug: bool) -> Output {
	let mut command = Command::new("/usr/bin/timeout");
	command
		.args(["--kill-after=2s", "60s"])
		.arg(binary)
		.args(["--color=never", "run"])
		.arg(if native {
			"--native=on"
		} else {
			"--native=off"
		});
	if debug {
		command.arg("--debug-engine");
	}
	command
		.arg(input)
		.stdin(Stdio::null())
		.env("RNX_CONFIG", "")
		.env_remove("RNX_MEMORY_CEILING");
	command.output().unwrap()
}

pub fn verify(binary: &str, manifest: &str, refusal: &str, direct: Option<(&str, &str)>) {
	let nonce = SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.unwrap()
		.as_nanos();
	let role = Path::new(manifest).file_name().unwrap().to_str().unwrap();
	let label = format!("adapter-{role}");
	let oracle = legacy_file_oracle::fixture(role, manifest, binary);
	let root = final_output::assigned("RNX_FINAL_ROUTING_ROOT", &label).unwrap_or_else(|| {
		Path::new(manifest).join(format!("target/routing-cli/{}-{nonce}", std::process::id()))
	});
	fs::create_dir_all(&root).unwrap();
	// The receipt starts terminal FAIL so an assertion cannot leave a false PASS.
	fs::write(root.join("RESULT.json"), b"{\"status\":\"FAIL\"}\n").unwrap();
	let mut cases = vec![
		(
			"admitted",
			"pub fn main(args){let a=[];a.push(a);a}",
			"execution",
			true,
		),
		("refused", refusal, "legacy", true),
		(
			"terminal",
			"pub fn main(args){println!(\"effect-once\");panic!(\"terminal\")}",
			"execution",
			false,
		),
	];
	let missing;
	let helper;
	if let Some((source, receiver)) = direct {
		cases.push(("direct", source, "execution", true));
		// The first missing method must fail even when no items are requested.
		// Its argument runs once. Later arguments must never run.
		missing = format!(
			r#"pub fn main(args) {{
				let x = {receiver};
				x.skip({{println!("argument");1}}).take(0).count();
				Ok(())
			}}"#
		);
		helper = format!(
			r#"fn consume(x) {{
				x.skip({{println!("argument");1}}).take({{println!("late");0}}).count()
			}}
			pub fn main(args) {{
				let x = {receiver};
				consume(x);
				Ok(())
			}}"#
		);
		cases.push(("missing-chain", &missing, "execution", false));
		cases.push(("missing-helper", &helper, "execution", false));
	}
	if role == "candle" && direct.is_some() {
		cases.extend([
			(
				"held-shape",
				r#"pub fn main(args) {
					println!("effect-once");
					let make = candle::Tensor::ones;
					let rows = make([2,2],"f32")?.to_vec2()?;
					println!("{}", rows.len());
					Ok(())
				}"#,
				"execution",
				true,
			),
			(
				"tensor-values",
				r#"pub fn main(args) {
					let t = candle::Tensor::ones([2,2],"f32")?;
					let rows = t.to_vec2()?;
					let bytes = t.write_bytes()?;
					println!("{:?} {} {}", rows, bytes.len(), bytes[0]);
					Ok(())
				}"#,
				"execution",
				true,
			),
			(
				"tensor-dense",
				r#"pub fn main(args) {
					let t = candle::Tensor::ones([2,3],"f32")?;
					let a = t.to_dense(["a","b","c"])?;
					let b = candle::similarity(a, a, ["l","r"])?;
					println!("{:?} {:?}", a.shape(), b.shape());
					Ok(())
				}"#,
				"execution",
				true,
			),
		]);
	}
	if role == "polars" && direct.is_some() {
		cases.extend([
            (
                "field-operators",
                r#"pub fn main(args) {
                    let _e = polars::col("a");
                    let o = #{n: 13, flags: polars::OptFlags::all()};
                    let t = (13, 1);
                    let v = [13];
                    o.flags -= polars::OptFlags::all();
                    println!("{}", o.flags.is_empty());
                    o.n -= 2; t.0 -= 2; v[0] -= 2;
                    println!("{} {} {}", o.n, t.0, v[0]);
                    o.n &= 6; t.0 &= 6; v[0] &= 6;
                    println!("{} {} {}", o.n, t.0, v[0]);
                    o.n |= 9; t.0 |= 9; v[0] |= 9;
                    println!("{} {} {}", o.n, t.0, v[0]);
                    o.n ^= 6; t.0 ^= 6; v[0] ^= 6;
                    println!("{} {} {}", o.n, t.0, v[0]);
                }"#,
                "execution",
                true,
            ),
            (
                "field-container-rhs",
                r#"pub fn main(args) {
                    println!("effect-once");
                    let p = #{n: 5, flags: polars::OptFlags::all()};
                    p.n -= p;
                }"#,
                "execution",
                false,
            ),
            (
                "external-dense",
                r#"pub fn main(args) {
                    let f = polars::CsvReader::new(b"x\n1\n2\n")?.finish()?;
                    let d = f.to_dense(["x"], "f32")?;
                    println!("{:?} {:?} {} {}", d.shape(), d.names(), d.dtype(), d);
                    Ok(())
                }"#,
                "execution",
                true,
            ),
            (
                "plain-functions",
                r#"fn budget() { polars::get_request_budget() }
                pub fn main(args) {
                    println!("{} {} {}", polars::version(), budget(), polars::get_concurrency_limit());
                }"#,
                "execution",
                true,
            ),
            (
                "writer-bytes",
                r#"pub fn main(args) {
                    let df = polars::CsvReader::new(b"x\n1\n2\n")?.finish()?;
                    let alias = df;
                    let empty = polars::Sink::new().bytes()?;
                    let csv = polars::Sink::new();
                    polars::CsvWriter::new(csv).finish(df)?;
                    let ipc = polars::Sink::new();
                    polars::IpcWriter::new(ipc).finish(df)?;
                    let parquet = polars::Sink::new();
                    polars::ParquetWriter::new(parquet).finish(df)?;
                    let back = polars::CsvReader::new(csv.bytes()?)?.finish()?;
                    println!("{} {} {} {} {}", empty.len(), alias.height()?, back.height()?,
                        ipc.bytes()?.len() > 0, parquet.bytes()?.len() > 0);
                    Ok(())
                }"#,
                "execution",
                true,
            ),
            (
                "frame-dense",
                r#"pub fn main(args) {
                    let df = polars::CsvReader::new(b"x\n1\n2\n")?.finish()?;
                    let dense = df.to_dense(["x"], "f64")?;
                    let frame = polars::DataFrame::from_dense(dense)?;
                    println!("{:?} {:?}", dense.shape(), frame.shape()?);
                    Ok(())
                }"#,
                "execution",
                true,
            ),
            (
                "nested-order",
                r#"pub fn main(args) {
                    let e = polars::col("x");
                    let mode = polars::WindowMapping::GroupsToRows();
                    let a = e.over_with_options(Some([e]), None, mode);
                    let b = e.over_with_options(Some([e]), Some(([e],polars::SortOptions::default_())), mode);
                    let c = e.over_with_options(Some([e]), Some(([e],false)), mode);
                    println!("{} {} {}", a.is_ok(), b.is_ok(), c.is_err());
                }"#,
                "execution",
                true,
            ),
            (
                "static-helper",
                r#"fn check() { polars::Series::is_series() }
                pub fn main(args) {
                    let other = || polars::BooleanChunked::is_series();
                    if !check() || other() { panic!("predicate"); }
                }"#,
                "execution",
                true,
            ),
            (
                "raised-conversions",
                r#"pub fn main(args) {
                    let e = polars::col("x");
                    let d = polars::DataType::Int64();
                    let a = e.cast(d).alias("a");
                    let b = e.strict_cast(d).alias("b");
                    let c = e.cast_with_options(d, polars::CastOptions::Strict()).alias("c");
                    let t = e.cat().to(d, true).alias("t");
                    let f = polars::cast(e, d).alias("f");
                    let lf = polars::DataFrame::empty().lazy().cast_all(d, false);
                    let csv = polars::LazyCsvReader::new("x.csv").with_has_header(true);
                    let json = polars::LazyJsonLineReader::new("x.json");
                    let scan = polars::LazyFrame::scan_parquet("x.parquet", polars::ScanArgsParquet::default_());
                    println!("{}", scan.is_ok());
                }"#,
                "execution",
                true,
            ),
            (
                "raised-cast",
                r#"struct P {x}
                pub fn main(args) {
                    println!("effect-once");
                    let out = polars::col("x").cast(P {x:1});
                    println!("unexpected");
                }"#,
                "execution",
                false,
            ),
            (
                "raised-path",
                r#"pub fn main(args) {
                    println!("effect-once");
                    let csv = polars::LazyCsvReader::new(false);
                    println!("unexpected");
                }"#,
                "execution",
                false,
            ),
            (
                "alternate-options-factory",
                r#"fn update(o) { o.with_order_descending(true).with_nulls_last(true) }
                pub fn main(args) {
                    let a = polars::SortMultipleOptions::default_();
                    let b = update(a).with_maintain_order(true).with_multithreaded(false);
                    println!("{} {} {} {}", a.maintain_order(), a.multithreaded(), b.maintain_order(), b.multithreaded());
                }"#,
                "execution",
                true,
            ),
            (
                "empty-width",
                r#"pub fn main(args){println!("effect-once");polars::DataFrame::empty().width()}"#,
                "execution",
                true,
            ),
            (
                "moved-key",
                r#"pub fn main(a){let x=polars::DataType::Int64();let m=std::collections::HashMap::new();m.insert(x,1);std::mem::drop(x);m.get(x)} "#,
                "execution",
                false,
            ),
            (
                "dynamic-rejection",
                r#"struct P { a }
                enum E { A, B(value) }
                fn gen() { yield 1; }
                fn handle(x) {
                    match polars::lit(x) {
                        Ok(_) => panic!("unexpected literal"),
                        Err(e) => println!("handled: {}", e),
                    }
                }
                pub fn main(args) {
                    handle(P { a: 1 });
                    let cycle = #{};
                    cycle.me = cycle;
                    handle(cycle);
                    handle([cycle]);
                    handle(E::A);
                    handle(E::B(1));
                    handle(|| 1);
                    handle(1..4);
                    handle(gen());
                    handle(std::collections::HashMap::new());
                    handle([P { a: 1 }]);
                    handle(Some(E::A));
                    handle((P { a: 1 },));
                    let expr = polars::col("a");
                    match polars::read_csv("unused.csv", expr) {
                        Ok(_) => panic!("unexpected schema"),
                        Err(e) => {
                            if e != "polars read_csv: schema must be a vector" { panic!("schema error"); }
                            println!("handled: {}", e);
                        }
                    }
                    expr.alias("still live");
                    match polars::DataFrame::empty().select_([P { a: 1 }]) {
                        Ok(_) => panic!("unexpected selection"),
                        Err(e) => println!("handled: {}", e),
                    }
                }"#,
                "execution",
                true,
            ),
            (
                "builder-wrong-type",
                r#"pub fn main(args) {polars::SortMultipleOptions::new().with_nulls_last(None);}"#,
                "execution",
                false,
            ),
            (
                "typed-wrong-type",
                r#"struct P {a} pub fn main(args) {polars::DataFrame::empty().head(P {a: 1});}"#,
                "execution",
                false,
            ),
            (
                "native-keys",
                r#"fn key(){polars::DataType::Int64()}
                pub fn main(args){
                    let h=std::ops::hash;
                    if h(key())!=std::ops::hash(key()){panic!("hash");}
                    let m=std::collections::HashMap::new();
                    m.insert(key(),1);
                    if m.insert(key(),2)!=Some(1) || m.get(key())!=Some(2) || !m.contains_key(key()) {panic!("lookup");}
                    let other=[(key(),2)].iter().collect::<std::collections::HashMap>();
                    if !(m==other) || m.remove(key())!=Some(2) || !m.is_empty(){panic!("map");}
                    let s=[key(),key()].iter().collect::<std::collections::HashSet>();
                    if !s.contains(key()) || !s.remove(key()) || !s.is_empty(){panic!("set");}
                    let f=std::slice::Iter::collect::<std::collections::HashSet>;
                    let held=f([key(),key()].iter());
                    let direct=std::slice::Iter::collect::<std::collections::HashSet>([key()].iter());
                    if held.len()!=1 || !held.contains(key()) || !(held==direct){panic!("collect");}
                    for i in 0..80 {m.insert((key(),i),i);}
                    for i in 0..80 {if m.get((key(),i))!=Some(i){panic!("growth");}}
                    s.insert([key()]);
                    if !s.contains([key()]){panic!("list");}
                    // VM collision probes may compare keys with different types.
                    let options=std::collections::HashMap::new();
                    options.insert(Some(key()),42);
                    println!("{} {}",m.len()+options.len(),options.get(Some(key())).unwrap());
                    Ok(())
                }"#,
                "execution",
                true,
            ),
            (
                "native-order",
                r#"fn compare(x,y){ [x] < [y] }
                pub fn main(args){
                    let a=polars::TimeUnit::Nanoseconds();
                    let b=polars::TimeUnit::Milliseconds();
                    println!("{} {:?}",compare(a,b),std::ops::partial_cmp(a,b));
                    let x=polars::arrow::Dimension::new(2)?;
                    let y=polars::arrow::Dimension::new(5)?;
                    println!("{} {:?} {:?}",x<y,std::ops::partial_cmp(x,y),std::ops::cmp(x,y));
                    let dims=[y,x];
                    dims.sort();
                    println!("{} {}",dims[0]<dims[1],compare(y,x));
                    Ok(())
                }"#,
                "execution",
                true,
            ),
            (
                "inline-index",
                r#"fn read(v,k){v[k]}
                pub fn main(args){
                    let frame=polars::DataFrame::default_();
                    read(frame,false)
                }"#,
                "execution",
                false,
            ),
            (
                "mixed-receivers",
                r#"struct Pair { x }
                impl Pair { fn len(self){ Ok(self.x) } }
                fn size(d){ d.len() }
                pub fn main(args) {
                    let a=polars::Series::from_iter_i64([1,2,3])?;
                    let b=polars::Column::from_series(a.clone());
                    for d in [a,Pair{x:7},b,a] { println!("{:?}",size(d)); }
                    Ok(())
                }"#,
                "execution",
                true,
            ),
            (
                "unrelated-iterator-map",
                r#"fn width(x){x.width()}
                pub fn main(args){
                    let f=polars::DataFrame::default_();
                    let sizes=[f].iter().map(|x|width(x)).collect::<Vec>();
                    println!("{:?}",sizes);
                    Ok(())
                }"#,
                "execution",
                true,
            ),
            (
                "frame-after-wait",
                r#"async fn width(x){time::sleep(1).await?;Ok(x.width())}
                pub async fn main(args){
                    let f=polars::DataFrame::default_();
                    println!("{:?}",width(f).await?);
                    Ok(())
                }"#,
                "execution",
                true,
            ),
			(
				"byte-reader",
				r#"pub fn main(args){
					let bytes=b"x\n1\n2\n";
					let alias=bytes;
					let reader=polars::CsvReader::new(bytes)?;
					let frame=reader.finish()?;
					println!("{} {}",frame.shape()?.0,alias.len());
					Ok(())
				}"#,
				"execution",
				true,
			),
			(
				"moved-alias",
				"pub fn main(args){let ns=polars::Expr::default_().name();let alias=ns;let result=ns.keep();let second=alias.keep();std::mem::drop(second);}",
				"execution",
				false,
			),
            (
                "moved-list",
                r#"fn take(x){x.keep()}
                pub fn main(args){
                    let ns=polars::Expr::default_().name();
                    let list=[ns]; let first=take(ns); let second=take(list[0]);
                    Ok(())
                }"#,
                "execution",
                false,
            ),
            (
                "moved-field",
                r#"struct Holder { value }
                fn take(x){x.keep()}
                pub fn main(args){
                    let ns=polars::Expr::default_().name();
                    let holder=Holder{value:ns}; let first=take(ns); let second=take(holder.value);
                    Ok(())
                }"#,
                "execution",
                false,
            ),
            (
                "moved-capture",
                r#"fn take(x){x.keep()}
                pub fn main(args){
                    let ns=polars::Expr::default_().name();
                    let again=||take(ns); let first=take(ns); let second=again();
                    Ok(())
                }"#,
                "execution",
                false,
            ),
            (
                "nested-writer",
                r#"fn write(pair){let (a,b)=pair; a.vstack_mut(b)}
                pub fn main(args){
                    let frame=polars::DataFrame::default_(); let list=[frame];
                    let result=write((frame,list[0])); Ok(())
                }"#,
                "execution",
                false,
            ),
			(
				"argument-after-take",
				"pub fn main(args){let ns=polars::Expr::default_().name();let result=ns.suffix(77);std::mem::drop(result);}",
				"execution",
				false,
			),
			(
				"writer-and-reader",
				"pub fn main(args){let x=polars::DataFrame::default_();let alias=x;x.vstack_mut(alias)?;Ok(())}",
				"execution",
				false,
			),
		]);
	}
	let mut names = Vec::new();
	for (label, source, route, success) in cases {
		names.push(label);
		let dir = root.join(label);
		fs::create_dir(&dir).unwrap();
		let input = dir.join("main.rn");
		fs::write(&input, source).unwrap();
		for native in [false, true] {
			let mode = if native { "on" } else { "off" };
			let mut runs = Vec::new();
			for (kind, legacy, debug) in [
				("legacy", true, false),
				("auto", false, false),
				("route", false, true),
			] {
				let out = invoke(
					if legacy { oracle } else { Path::new(binary) },
					&input,
					native,
					debug,
				);
				let stem = format!("{mode}-{kind}");
				fs::write(dir.join(format!("{stem}.stdout")), &out.stdout).unwrap();
				fs::write(dir.join(format!("{stem}.stderr")), &out.stderr).unwrap();
				fs::write(
					dir.join(format!("{stem}.status")),
					format!("{:?}\n", out.status.code()),
				)
				.unwrap();
				assert!(
					!matches!(out.status.code(), None | Some(124 | 137)),
					"deadline/signal: {}",
					dir.display()
				);
				runs.push(out);
			}
			let vm_run = &runs[0];
			let engine_run = &runs[1];
			let evidence = &runs[2];
			assert_eq!(
				(vm_run.status.code(), &vm_run.stdout, &vm_run.stderr),
				(
					engine_run.status.code(),
					&engine_run.stdout,
					&engine_run.stderr
				),
				"{} native={mode}",
				dir.display()
			);
			assert_eq!(engine_run.status.success(), success, "{}", dir.display());
			let debug = String::from_utf8_lossy(&evidence.stderr);
			let selections: Vec<_> = debug
				.lines()
				.filter(|line| line.starts_with("rnx: engine="))
				.collect();
			assert_eq!(selections.len(), 1, "{}: {debug}", dir.display());
			assert!(
				selections[0].starts_with(&format!("rnx: engine={route} ")),
				"{}: {debug}",
				dir.display()
			);
			if label == "native-keys" {
				assert_eq!(engine_run.stdout, b"81 42\n");
			}
			if label == "mixed-receivers" {
				assert_eq!(engine_run.stdout, b"Ok(3)\nOk(7)\nOk(3)\nOk(3)\n");
			}
			if matches!(role, "polars" | "candle") && direct.is_some() && label == "refused" {
				assert!(selections[0].contains("refusal="));
				assert_eq!(engine_run.stdout, b"effect-once\n");
			}
			match label {
				"field-operators" => {
					assert_eq!(
						engine_run.stdout,
						b"true\n11 11 11\n2 2 2\n11 11 11\n13 13 13\n"
					)
				}
				"field-container-rhs" => {
					assert_eq!(engine_run.status.code(), Some(1));
					assert_eq!(engine_run.stdout, b"effect-once\n");
				}
				"held-shape" => assert_eq!(engine_run.stdout, b"effect-once\n2\n"),
				"writer-bytes" => assert_eq!(engine_run.stdout, b"0 2 2 true true\n"),
				"frame-dense" => assert_eq!(engine_run.stdout, b"(2, 1) (2, 1)\n"),
				"tensor-dense" => assert_eq!(engine_run.stdout, b"(2, 3) (2, 2)\n"),
				"nested-order" => assert_eq!(engine_run.stdout, b"true true true\n"),
				_ => {}
			}
			if label == "byte-reader" {
				assert_eq!(engine_run.stdout, b"2 6\n");
			}
			let expected = match label {
				"raised-cast" => {
					Some("Panicked: cast: `dtype` must be DataTypeExpr or DataType, found P")
				}
				"raised-path" => Some(
					"Panicked: LazyCsvReader::new: `path` must be String or PlRefPath, found ::std::bool",
				),
				"moved-key" => Some("Cannot read the value: it has been moved"),
				"moved-alias" | "moved-list" | "moved-field" | "moved-capture" => {
					Some("Cannot take the value: it has been moved")
				}
				"builder-wrong-type" => {
					Some("Expected type `std::bool` but found `std::option::Option`")
				}
				"typed-wrong-type" => Some("Expected type `std::option::Option` but found `P`"),
				"inline-index" => Some("Expected number type, but found `std::bool`"),
				"argument-after-take" => {
					Some("Expected type `std::string::String` but found `std::i64`")
				}
				"writer-and-reader" | "nested-writer" => {
					Some("Cannot read argument 1: it is being written")
				}
				_ => None,
			};
			if let Some(expected) = expected {
				assert_eq!(engine_run.status.code(), Some(1));
				assert!(String::from_utf8_lossy(&engine_run.stderr).contains(expected));
			}
			if label.starts_with("missing-") {
				assert_eq!(engine_run.status.code(), Some(1), "{}", dir.display());
				assert_eq!(engine_run.stdout, b"argument\n", "{}", dir.display());
				assert!(
					String::from_utf8_lossy(&engine_run.stderr).contains("no method `skip` on "),
					"{}",
					dir.display()
				);
			}
			if matches!(label, "raised-cast" | "raised-path") {
				assert_eq!(engine_run.stdout, b"effect-once\n");
			}
			if label == "terminal" {
				assert_eq!(
					engine_run
						.stdout
						.split(|b| *b == b'\n')
						.filter(|line| *line == b"effect-once")
						.count(),
					1
				);
			}
		}
	}
	let cases = names.join("\",\"");
	fs::write(
		root.join("RESULT.json"),
		format!(
			"{{\"status\":\"PASS\",\"native_modes\":[\"off\",\"on\"],\"cases\":[\"{cases}\"]}}\n"
		),
	)
	.unwrap();
	println!(
		"PASS adapter routing; receipt {}",
		root.join("RESULT.json").display()
	);
}
