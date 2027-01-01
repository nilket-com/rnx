//! Routing is exercised through the real adapter command line.
#![cfg(unix)]
#[path = "../../../tests/support/adapter_routing.rs"]
mod routing;
#[test]
fn one_shot_routing_matches_legacy_and_never_retries_a_terminal_failure() {
	routing::verify(
		env!("CARGO_BIN_EXE_rnx-polars"),
		env!("CARGO_MANIFEST_DIR"),
		if cfg!(feature = "generated") {
			r#"pub fn main(args){println!("effect-once");let f=polars::cast;let v=f(polars::col("x"),polars::DataType::Int64());Ok(())}"#
		} else {
			r#"pub fn main(args){println!("effect-once");polars::DataFrame::empty().width()}"#
		},
		cfg!(feature = "generated").then_some((
			r#"
			pub fn main(args) {
				if !polars::Series::is_series() || polars::BooleanChunked::is_series() {
					panic!("wrong IntoSeries predicate");
				}
				let a = polars::SortOptions::new();
				let b = a.with_order_reversed();
				let pair = pass(#{ left: a, right: b });
				let read = || pass(pair.right).descending();
				let t = polars::DataType::Boolean();
				let u = std::clone::clone(t);
				let builder = polars::Int32ChunkedBuilder::new("numbers", 1)?;
				let alias = builder;
				builder.append_option(Some(3))?;
				alias.append_null();
				let numbers = builder.finish();
				let series = polars::Series::from_iter_i64([4, 5, 6])?;
				let equal = series.equal(series)?;
				let options = a.with_limit(Some(7))?;
				let text = options.to_json()?;
				let restored = polars::SortOptions::from_json(text)?;
				let invalid = match polars::SortOptions::from_json("!") {
					Ok(_) => panic!("invalid JSON accepted"),
					Err(e) => e.kind(),
				};
				let flags = polars::OptFlags::all() & polars::OptFlags::empty();
				std::mem::drop(flags);
				let ns = polars::Expr::default_().name();
				let renamed = ns.suffix("_x");
				std::mem::drop(renamed);
				println!("{} {} {:?} {}", numbers.len()?, equal.len()?, restored.limit(), invalid);
				println!("{} {} {} {}", pair.left.descending(), read(), u.is_bool(), t == u);
			}
			fn pass(x) { x }
		"#,
			"polars::SortOptions::new()",
		)),
	);
}
