//! Routing is exercised through the real adapter command line.
#![cfg(unix)]
#[path = "../../../tests/support/adapter_routing.rs"]
mod routing;
#[test]
fn one_shot_routing_matches_legacy_and_never_retries_a_terminal_failure() {
	routing::verify(
		env!("CARGO_BIN_EXE_rnx-candle"),
		env!("CARGO_MANIFEST_DIR"),
		r#"pub fn main(args) {
			println!("effect-once");
			let compare = candle::similarity;
			let t = candle::Tensor::ones([2,3],"f32")?;
			let block = t.to_dense(["a","b","c"])?;
			let result = compare(block, block, ["l","r"])?;
			Ok(())
		}"#,
		Some((
			r#"
			pub fn main(args) {
				let a = candle::Tensor::zeros([1], "f32")?;
				let b = candle::Tensor::ones([2], "f32").unwrap();
				let zeros = b.zeros_like()?;
				let ones = zeros.ones_like()?;
				println!("{} {} {} {}", b, zeros, ones, ones.is_contiguous());
				let squared = b.sqr()?;
				let dot = squared.dot(squared)?;
				println!("{}", dot);
				let pair = pass([a, b]);
				let read = || pass(pair)[1].elem_count();
				println!("{} {}", pair[0].elem_count(), read());
				Ok(())
			}
			fn pass(x) { x }
		"#,
			r#"candle::Tensor::ones([2], "f32")?"#,
		)),
	);
}
