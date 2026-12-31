//! A visit holds an exclusive domain borrow. Collection may run while
//! an iterator waits for a consumer, and again after the visit exits.
use super::tests::{call, compile, context, domain};
use super::*;
use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicUsize, Ordering::SeqCst};

#[test]
fn packed_stage_survives_collection_and_a_suspended_visit() {
	static ROWS: AtomicUsize = AtomicUsize::new(0);
	let mut c = context();
	let mut module = crate::Module::with_crate("seen").unwrap();
	module
		.host_function("row", || {
			ROWS.fetch_add(1, SeqCst);
		})
		.unwrap();
	c.install(module).unwrap();
	for native in [false, true] {
		for cancel in [false, true] {
			ROWS.store(0, SeqCst);
			let mut d = domain(&c);
			d.executor.set_native_enabled(native);
			let maker = compile(
				&mut d,
				&c,
				"pub fn main(){let offset=[3.0]; |x|{seen::row(); x+offset[0]}}",
			);
			let stage = call(&mut d, maker, &[], 1);
			let builder = compile(
				&mut d,
				&c,
				"fn pass(x){x}
				pub fn main(f){
					let a=std::num::Array::from_f64_vec([1.0,2.0]);
					pass(a.iter()).map(f)
				}",
			);
			let iter = call(&mut d, builder, &[&stage], 1);
			drop(stage);
			let report = d.collect_programs().unwrap();
			assert_eq!((report.retained, report.leases), (1, 0));
			assert_eq!(ROWS.load(SeqCst), 0);
			let reader = compile(&mut d, &c, "pub fn main(it){it.sum() as i64}");
			let entry = d
				.function(&reader, crate::Hash::type_hash(["main"]))
				.unwrap();
			let mut visit = d.start(&reader, entry, &[&iter], 10_000).unwrap();
			drop(iter);
			let mut suspended = false;
			let result = loop {
				match visit.resume(NonZeroUsize::MIN) {
					CrossOutcome::Limited if ROWS.load(SeqCst) == 1 => {
						suspended = true;
						if cancel {
							let failure = visit.cancel();
							assert_eq!(failure.failure.error.kind, ErrorKind::Cancelled);
							assert!(failure.failure.cleanup_error.is_none());
							break None;
						}
					}
					CrossOutcome::Limited => {}
					CrossOutcome::Complete(root) => break Some(root),
					CrossOutcome::Failed(f) => panic!("{}", f.message()),
				}
			};
			drop(visit);
			assert!(suspended);
			assert_eq!(ROWS.load(SeqCst), if cancel { 1 } else { 2 });
			if let Some(root) = result {
				assert!(!cancel);
				assert_eq!(d.scalar(&root).unwrap(), Some(Scalar::I64(9)));
			} else {
				assert!(cancel);
			}
			assert_eq!(d.collect_programs().unwrap().retained, 0);
			assert_eq!(d.live_counts(), (0, 0, 0));
			assert_eq!(d.store.payload_bytes(), 0);
		}
	}
}
