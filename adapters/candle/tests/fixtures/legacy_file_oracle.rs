fn main() -> Result<(), Box<dyn std::error::Error>> {
	rnx::main_with_legacy_file_oracle(
		rnx::Extensions::none()
			.with("candle", rnx_candle::build)
			.present("candle", rnx_candle::present),
	)
}
