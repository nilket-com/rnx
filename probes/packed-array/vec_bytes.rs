use rune::experimental_core::heap::{Limits, Store};
use rune::experimental_core::value::Type;

fn main() {
	println!("type\tlength\tpayload_bytes\tbookkeeping_bytes\tlive_entries");
	for kind in ["i64", "f64", "bool"] {
		for n in [256, 4096, 65536] {
			let mut store = Store::new(Limits::default()).unwrap();
			let initial = store.bookkeeping_bytes().unwrap();
			let vector = store.root_list(Type::Vec, &[]).unwrap();
			for i in 0..n {
				let element = match kind {
					"i64" => store.root_i64(i % 31 - 12),
					"f64" => store.root_f64((i % 31) as f64 * 0.1 + 0.125),
					"bool" => store.root_bool(i % 3 == 0),
					_ => unreachable!(),
				};
				store.root_push(&vector, &element).unwrap();
				store.root_release(element).unwrap();
			}
			println!(
				"{kind}\t{n}\t{}\t{}\t{}",
				store.payload_bytes(),
				store.bookkeeping_bytes().unwrap() - initial,
				store.live_entries()
			);
			store.root_release(vector).unwrap();
			assert_eq!((store.payload_bytes(), store.live_entries()), (0, 0));
		}
	}
}
