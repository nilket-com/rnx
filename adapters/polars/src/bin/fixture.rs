//! The generated wrapper's shape, for the adapter's own presentation tests:
//! one Polars extension with its presenter, nothing else. Built only with
//! `test-support`; no project uses it.
fn main() -> Result<(), Box<dyn std::error::Error>> {
	#[cfg(feature = "generated")]
	if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--dense-peak")) {
		if std::env::args_os().len() != 2 {
			return Err("unexpected argument to --dense-peak".into());
		}
		rnx_polars::check_dense_peak();
		println!("dense peak checks passed");
		return Ok(());
	}
	rnx::main_with(
		rnx::Extensions::none()
			.with("polars", rnx_polars::build)
			.present("polars", rnx_polars::present),
	)
}
