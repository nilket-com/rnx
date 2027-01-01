//! A stock options wrapper owns two boolean vectors, including spare capacity.
pub(crate) use crate::generated::types::W_polars_core__chunked_array__ops__sort__options__SortMultipleOptions as Options;
pub(crate) fn retained(value: &Options) -> usize {
	rnx::rune::runtime::AnyObj::owned_allocation_bytes::<Options>()
		.saturating_add(backing(&value.0))
}
pub(crate) fn backing(value: &polars::prelude::SortMultipleOptions) -> usize {
	value
		.descending
		.capacity()
		.saturating_add(value.nulls_last.capacity())
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::rune;
	use rune::execution::domain::file::{FileOutcome, FileProgram, Installer};
	use std::sync::{Arc, Mutex};

	#[test]
	fn checked_options_preserve_all_stock_fields() {
		let observations = Arc::new(Mutex::new(Vec::new()));
		let seen = observations.clone();
		let mut context = rune::Context::with_default_modules().unwrap();
		let mut module = rune::Module::with_crate("polars").unwrap();
		crate::build(&mut module).unwrap();
		module
			.opaque_method::<Options, _, _>(
				"inspect",
				move |v: &Options| {
					seen.lock().unwrap().push(v.0.clone());
				},
				None,
			)
			.unwrap();
		let mut install = Installer::new(&mut context);
		install.install(module).unwrap();
		let files = install.finish().unwrap();
		let mut src = rune::Sources::new();
		src.insert(
			rune::Source::memory(
				r#"pub fn main(args) {
            let a=polars::SortMultipleOptions::new();
            a.inspect();
            let b=a.with_order_descending(true);
            if a.maintain_order() || !a.multithreaded() ||
                b.maintain_order() || !b.multithreaded() {
                panic!("changed scalar option");
            }
            let changed = b.with_maintain_order(true).with_multithreaded(false).with_nulls_last(true);
            changed.inspect();
            changed.with_maintain_order(false).with_multithreaded(true).with_nulls_last(false).inspect();
            b.inspect();
            a.with_order_descending(false).inspect();
            b.with_order_descending(false).inspect();
            a.inspect();
            b.inspect();
            Ok(())
        }"#,
			)
			.unwrap(),
		)
		.unwrap();
		let FileProgram::Checked(main) = files
			.compile(
				&mut src,
				&context,
				&mut rune::Diagnostics::new(),
				1,
				&mut rune::compile::NoopSourceLoader::default(),
			)
			.unwrap()
		else {
			panic!("ordinary file")
		};
		let mut vm = main.prepare(&[], Default::default(), false).unwrap();
		assert!(matches!(
			vm.drive(10000, |_| true, || false).unwrap(),
			FileOutcome::Complete
		));
		vm.close().unwrap();
		let stock = polars::prelude::SortMultipleOptions::new();
		let down = stock.clone().with_order_descending(true);
		assert_eq!(
			*observations.lock().unwrap(),
			[
				stock.clone(),
				down.clone()
					.with_maintain_order(true)
					.with_multithreaded(false)
					.with_nulls_last(true),
				down.clone()
					.with_maintain_order(false)
					.with_multithreaded(true)
					.with_nulls_last(false),
				down.clone(),
				stock.clone().with_order_descending(false),
				down.clone().with_order_descending(false),
				stock,
				down
			]
		);
	}
}
