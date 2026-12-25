//! Every body of the shared names, with each allocation and each limit failing.
use super::*;
use crate::alloc::limit;
use crate::function::methods::ByteMethod;
use crate::function::object::{Method, Mutation};
use crate::function::string_builder::Operation;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
	Vec,
	Object,
	Bytes,
	String,
}

#[derive(Clone, Copy, Debug)]
enum Body {
	Mutation(Mutation),
	Object(Method),
	Bytes(ByteMethod),
	String(Operation),
}

const BODIES: [(Kind, Body); 14] = [
	(Kind::Vec, Body::Mutation(Mutation::VecInsert)),
	(Kind::Vec, Body::Mutation(Mutation::VecRemove)),
	(Kind::Vec, Body::Mutation(Mutation::VecPop)),
	(Kind::Vec, Body::Mutation(Mutation::VecClear)),
	(Kind::Object, Body::Mutation(Mutation::ObjectClear)),
	(Kind::Object, Body::Object(Method::Insert)),
	(Kind::Object, Body::Object(Method::Remove)),
	(Kind::Bytes, Body::Bytes(ByteMethod::Insert)),
	(Kind::Bytes, Body::Bytes(ByteMethod::Remove)),
	(Kind::Bytes, Body::Bytes(ByteMethod::Pop)),
	(Kind::Bytes, Body::Bytes(ByteMethod::Clear)),
	(Kind::Bytes, Body::Bytes(ByteMethod::Reserve)),
	(Kind::String, Body::String(Operation::Clear)),
	(Kind::String, Body::String(Operation::Reserve)),
];

/// A receiver with `size` elements, and the operands after it.
fn operands(s: &mut Store, kind: Kind, body: Body, size: usize, hit: bool) -> [Value; 3] {
	let receiver = match kind {
		Kind::Vec => {
			let vector = s.vec_with_capacity(size).unwrap();
			for _ in 0..size {
				let child = s.string("child").unwrap();
				s.push(vector, child).unwrap();
				s.release(child).unwrap();
			}
			vector
		}
		Kind::Object => {
			let object = s.record(Type::Object, &[]).unwrap();
			for at in 0..size {
				let key = s.string(&std::format!("key{at}")).unwrap();
				let child = s.string("child").unwrap();
				s.dynamic_set(object, key, child).unwrap();
				s.release(child).unwrap();
				s.release(key).unwrap();
			}
			object
		}
		Kind::Bytes => s.import_host_bytes(&std::vec![7; size]).unwrap(),
		Kind::String => s.string(&"a".repeat(size)).unwrap(),
	};
	let first = match body {
		Body::Object(_) => s.string(if hit { "key0" } else { "absent" }).unwrap(),
		Body::Bytes(ByteMethod::Reserve) | Body::String(Operation::Reserve) => Value::I64(400),
		_ => Value::I64(0),
	};
	let second = match kind {
		Kind::Vec | Kind::Object => s.string("new").unwrap(),
		_ => Value::I64(9),
	};
	[receiver, first, second]
}

fn run(s: &mut Store, body: Body, args: &[Value; 3]) -> Result<Value> {
	match body {
		Body::Mutation(method) => s.mutation(method, args),
		Body::Object(method) => s.object_method(method, &args[..method.arity() as usize]),
		Body::Bytes(method) => s.byte_method(method, &args[..method.arity() as usize]),
		Body::String(op) => s.string_builder(op, args[0], args[1]),
	}
}

/// What a script can see of the receiver, and what the store counts.
fn state(s: &Store, receiver: Value) -> (std::string::String, usize, usize, usize) {
	let Value::Heap(handle) = receiver else {
		unreachable!()
	};
	let content = std::format!("{:?}", s.payload(handle).unwrap());
	(content, s.live, s.bytes, s.edges)
}

fn finish(s: &mut Store, args: [Value; 3], result: Option<Value>) {
	for value in result.into_iter().chain(args) {
		s.release(value).unwrap();
	}
	assert_eq!((s.live, s.bytes, s.edges), (0, 0, 0));
}

#[test]
fn a_failure_at_any_allocation_or_limit_changes_nothing() {
	for (kind, body) in BODIES {
		for (size, hit) in [(0, false), (1, true), (3, true), (3, false), (40, true)] {
			let mut failures = [0; 3];
			for (at, failed) in failures.iter_mut().enumerate() {
				for budget in 0.. {
					assert!(budget < 4096, "{body:?} never succeeds");
					let mut s = Store::new(Limits::default()).unwrap();
					let args = operands(&mut s, kind, body, size, hit);
					let before = state(&s, args[0]);
					match at {
						1 => s.limits.entries = s.live + budget,
						2 => s.limits.bytes = s.bytes + budget,
						_ => (),
					}
					let result = if at == 0 {
						limit::with(budget, || run(&mut s, body, &args)).call()
					} else {
						run(&mut s, body, &args)
					};
					let error = match result {
						Err(error) if error.kind != ErrorKind::IndexOutOfBounds => error,
						result => {
							finish(&mut s, args, result.ok());
							break;
						}
					};
					let expected = [ErrorKind::Allocation, ErrorKind::StoreCapacity];
					assert_eq!(
						error.kind,
						expected[usize::from(at > 0)],
						"{body:?} {budget}"
					);
					assert_eq!(state(&s, args[0]), before, "{body:?} {size} {budget}");
					*failed += 1;
					finish(&mut s, args, None);
				}
			}
			let result = matches!(
				body,
				Body::Object(_) | Body::Mutation(Mutation::VecPop) | Body::Bytes(ByteMethod::Pop)
			);
			assert_eq!(failures[1], usize::from(result), "{body:?} {size}");
			let grows = matches!(
				body,
				Body::Bytes(ByteMethod::Reserve) | Body::String(Operation::Reserve)
			);
			assert!(!grows || (failures[0] > 0 && failures[2] > 0), "{body:?}");
		}
	}
}
