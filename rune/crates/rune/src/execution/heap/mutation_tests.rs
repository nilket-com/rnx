//! Every body of the shared names, with each allocation and each limit failing,
//! and the hold that `Vec.extend` fills.
use super::super::error::{Detail, HostCause, MovedAccess, TypeName};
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

const BODIES: [(Kind, Body); 15] = [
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
	(Kind::Bytes, Body::Bytes(ByteMethod::Extend)),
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
		Body::Bytes(ByteMethod::Extend) => s.import_host_bytes(&[8; 50]).unwrap(),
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
				Body::Bytes(ByteMethod::Reserve | ByteMethod::Extend)
					| Body::String(Operation::Reserve)
			);
			assert!(!grows || (failures[0] > 0 && failures[2] > 0), "{body:?}");
		}
	}
}

/// A vector of `size` strings, and its hold.
fn hold(s: &mut Store, size: usize) -> (Value, Value) {
	let [vector, first, second] = operands(s, Kind::Vec, BODIES[0].1, size, false);
	s.release(first).unwrap();
	s.release(second).unwrap();
	let hold = s.hold_vector(vector, Value::Unit).unwrap();
	(vector, hold)
}

/// A hold appends as `push` does: the same contents, capacity and charges.
#[test]
fn a_hold_appends_as_push_does() {
	for size in [0, 1, 2, 4, 5] {
		let fill = |held: bool| {
			let mut s = Store::new(Limits::default()).unwrap();
			let (vector, mut target) = hold(&mut s, size);
			if !held {
				s.release(target).unwrap();
				target = vector;
			}
			for at in 0..40 {
				let child = s.string("added").unwrap();
				let value = if at % 3 == 0 { Value::I64(at) } else { child };
				if held {
					s.push_held(target, value).unwrap();
				} else {
					s.push(target, value).unwrap();
				}
				s.release(child).unwrap();
			}
			if held {
				assert!(s.held(vector));
				s.release(target).unwrap();
			}
			assert!(!s.held(vector));
			let Value::Heap(handle) = vector else {
				unreachable!()
			};
			let Payload::List { values, .. } = s.payload(handle).unwrap() else {
				unreachable!()
			};
			let capacity = values.capacity();
			let text = s.format_value(vector, true).unwrap();
			let found = (
				text,
				capacity,
				s.test_strong(vector),
				s.live,
				s.bytes,
				s.edges,
			);
			s.release(vector).unwrap();
			assert_eq!((s.live, s.bytes, s.edges), (0, 0, 0));
			found
		};
		assert_eq!(fill(true), fill(false), "{size}");
	}
}

/// The hold owns the vector and what it appends.
#[test]
fn a_hold_outlives_the_other_owners() {
	let mut s = Store::new(Limits::default()).unwrap();
	let (vector, hold) = hold(&mut s, 1);
	let child = s.string("added").unwrap();
	s.push_held(hold, child).unwrap();
	s.push_held(hold, vector).unwrap();
	s.release(child).unwrap();
	s.release(vector).unwrap();
	assert_eq!(s.len(vector).unwrap_err().detail, Detail::ReadExclusive);
	let second = s.hold_vector(vector, Value::Unit).unwrap_err();
	assert_eq!(second.kind, ErrorKind::AccessConflict);
	s.push_held(hold, Value::Unit).unwrap();
	let [first, added, own, unit] = {
		s.release(hold).unwrap();
		[0, 1, 2, 3].map(|at| s.get(vector, at).unwrap())
	};
	assert_eq!((added, own, unit), (child, vector, Value::Unit));
	// The vector is one of its own elements.
	let args = [own, Value::Unit, Value::Unit];
	s.mutation(Mutation::VecClear, &args).unwrap();
	for value in [first, added, own] {
		s.release(value).unwrap();
	}
	assert_eq!((s.live, s.bytes, s.edges), (0, 0, 0));
}

#[test]
fn a_failed_append_keeps_the_hold_and_the_elements_before_it() {
	for size in [0, 1, 3] {
		let mut failures = [0; 3];
		for (at, failed) in failures.iter_mut().enumerate() {
			for budget in 0.. {
				assert!(budget < 4096, "never succeeds");
				let mut s = Store::new(Limits::default()).unwrap();
				let (vector, hold) = hold(&mut s, size);
				let child = s.string("added").unwrap();
				match at {
					1 => s.limits.entries = s.live + budget,
					2 => s.limits.bytes = s.bytes + budget,
					_ => (),
				}
				let mut added = 0usize;
				let mut fill = || {
					for _ in 0..20 {
						s.push_held(hold, child)?;
						added += 1;
					}
					Ok(())
				};
				let result: Result<()> = if at == 0 {
					limit::with(budget, fill).call()
				} else {
					fill()
				};
				s.limits = Limits::default();
				assert_eq!(s.test_strong(child) as usize, 1 + added);
				assert_eq!(s.len(vector).unwrap_err().detail, Detail::ReadExclusive);
				s.push_held(hold, Value::Unit).unwrap();
				s.release(hold).unwrap();
				assert_eq!(s.len(vector).unwrap(), size + added + 1);
				s.release(vector).unwrap();
				s.release(child).unwrap();
				assert_eq!((s.live, s.bytes, s.edges), (0, 0, 0));
				if result.is_ok() {
					break;
				}
				*failed += 1;
			}
		}
		assert!(failures[0] > 0 && failures[2] > 0, "{failures:?}");
		assert_eq!(failures[1], 0);
	}
}

/// A failure to make the hold leaves the vector as it was.
#[test]
fn a_failed_hold_changes_nothing() {
	for (at, expected) in [
		(0, ErrorKind::Allocation),
		(1, ErrorKind::StoreCapacity),
		(2, ErrorKind::StoreCapacity),
	] {
		let mut s = Store::new(Limits::default()).unwrap();
		let vector = s.list(Type::Vec, &[Value::I64(1)]).unwrap();
		let before = state(&s, vector);
		match at {
			1 => s.limits.entries = s.live,
			2 => s.limits.bytes = s.bytes,
			_ => (),
		}
		let result = if at == 0 {
			limit::with(0, || s.hold_vector(vector, Value::Unit)).call()
		} else {
			s.hold_vector(vector, Value::Unit)
		};
		assert_eq!(result.unwrap_err().kind, expected);
		assert_eq!(state(&s, vector), before);
		assert!(!s.held(vector));
		s.release(vector).unwrap();
	}
}

/// Who gets the error, and in which order: the type, then the access.
#[test]
fn a_hold_names_what_is_wrong_with_the_receiver() {
	let mut s = Store::new(Limits::default()).unwrap();
	let bytes = s.import_host_bytes(b"ab").unwrap();
	let vector = s.list(Type::Vec, &[]).unwrap();
	let adapter = |found: TypeName| {
		let at = TypeName::ADAPTERS.iter().position(|&t| t == found);
		Value::U64(at.unwrap() as u64)
	};
	let detail = |s: &mut Store, receiver, found| {
		let error = s.hold_vector(receiver, found).unwrap_err();
		(error.kind, error.detail)
	};
	let wrong = |arg, expected, found| {
		(
			ErrorKind::Type,
			Detail::NumericArgumentType {
				cause: HostCause::ExpectedType,
				arg,
				expected,
				found,
			},
		)
	};
	assert_eq!(
		detail(&mut s, bytes, adapter(TypeName::Rev)),
		wrong(1, TypeName::Bytes, TypeName::Rev)
	);
	assert_eq!(
		detail(&mut s, bytes, Value::Unit),
		wrong(0, TypeName::Vec, TypeName::Bytes)
	);
	assert_eq!(
		detail(&mut s, Value::I64(1), Value::Unit),
		wrong(0, TypeName::Vec, TypeName::I64)
	);
	for (receiver, found) in [(bytes, Value::U64(99)), (Value::I64(1), Value::U64(0))] {
		assert_eq!(
			detail(&mut s, receiver, found),
			(ErrorKind::InvalidCode, Detail::None)
		);
	}
	let iterator = s.iterator(vector).unwrap();
	let write = |s: &mut Store| match s.hold_vector(vector, Value::Unit).unwrap_err() {
		Error {
			kind: ErrorKind::AccessConflict,
			detail,
			..
		} => detail,
		error => panic!("{error:?}"),
	};
	assert!(matches!(
		write(&mut s),
		Detail::SharedArgument { arg: 0, readers: 1 }
	));
	s.release(iterator).unwrap();
	s.invalidate(vector).unwrap();
	assert!(matches!(
		write(&mut s),
		Detail::MovedArgument {
			access: MovedAccess::Write,
			arg: 0
		}
	));
	assert_eq!(
		s.push(vector, Value::Unit).unwrap_err().kind,
		ErrorKind::AccessConflict
	);
	s.release(vector).unwrap();
	s.release(bytes).unwrap();
	assert_eq!((s.live, s.bytes, s.edges), (0, 0, 0));
}
