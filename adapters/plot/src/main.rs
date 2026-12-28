fn main() -> Result<(), Box<dyn std::error::Error>> {
	rnx::main_with(
		rnx::Extensions::none()
			.with("plot", rnx_plot::build)
			.present("plot", rnx_plot::present),
	)
}
