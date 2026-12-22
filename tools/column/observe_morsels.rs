//! Insertion-only observer for an isolated measurement tree.
use std::{fs, path::Path, process::Command};

pub struct Patch {
	pub path: &'static str,
	pub digest: &'static str,
	// Original one-based line, unique literal context, and insertion.
	pub edits: &'static [(usize, &'static str, &'static str)],
}
const PATCHES: &[Patch] = &[
	Patch {
		path: "rune/crates/rune/Cargo.toml",
		digest: "e074a7da8b0af5d003bbf790b7e23cd3a48577f2ac6d3bedf46839af8ed24997",
		edits: &[(
			19,
			"default = [\"emit\", \"std\", \"anyhow\"]\n",
			r##"morsel-observe = []
"##,
		)],
	},
	Patch {
		path: "rune/crates/rune/src/execution/column/mod.rs",
		digest: "9c53ff4d629bb2e4fad2891414e619c08727c09583d0caf168bc51e86607bb79",
		edits: &[(
			11,
			"mod lease;\n",
			r##"#[cfg(feature = "morsel-observe")]
/// Synchronous instrumentation for the isolated Arrow measurement build.
pub mod observe {
 use super::{Column,ColumnSlice,BitSlice};
 use std::cell::Cell;
 /// Event name, input index, local row, byte address, bit offset, rows.
 pub type Event = (&'static str, usize, usize, usize, usize, usize);
 std::thread_local! {
  static SINK: Cell<Option<fn(Event)>> = const { Cell::new(None) };
  static INPUT: Cell<usize> = const { Cell::new(0) };
  static ROW: Cell<usize> = const { Cell::new(0) };
 }
 /// Install a per-thread event consumer for this invocation.
 pub fn install(sink:Option<fn(Event)>) { SINK.set(sink); }
 fn emit(event:Event){if let Some(f)=SINK.get(){f(event)}}
 pub(super) fn input(i:usize){INPUT.set(i)}
 pub(super) fn conversion<T>(src:&[T],dst:&[i64]){
  assert_eq!(src.len(),dst.len());
  emit(("widen",INPUT.get(),current(),src.as_ptr() as usize,dst.as_ptr() as usize,src.len()));
 }
 pub(super) fn mark(tag:&'static str){emit((tag,0,0,0,0,0))}
 pub(super) fn row(r:usize){ROW.set(r)}
 pub(super) fn current()->usize{ROW.get()}
 pub(super) fn bytes(tag:&'static str,i:usize,r:usize,addr:usize,n:usize){emit((tag,i,r,addr,0,n))}
 pub(super) fn bits(tag:&'static str,i:usize,r:usize,b:BitSlice<'_>,offset:usize,n:usize){
  let (address,bit)=b.observed(offset,n);
  emit((tag,i,r,address,bit,n));
 }
 pub(super) fn read(tag:&'static str,i:usize,r:usize,v:ColumnSlice<'_>,offset:usize,n:usize){
  match v{
   ColumnSlice::I8(x)=>bytes(tag,i,r,x[offset..offset+n].as_ptr() as usize,n),
   ColumnSlice::I16(x)=>bytes(tag,i,r,x[offset..offset+n].as_ptr() as usize,n),
   ColumnSlice::I32(x)=>bytes(tag,i,r,x[offset..offset+n].as_ptr() as usize,n),
   ColumnSlice::U8(x)=>bytes(tag,i,r,x[offset..offset+n].as_ptr() as usize,n),
   ColumnSlice::U16(x)=>bytes(tag,i,r,x[offset..offset+n].as_ptr() as usize,n),
   ColumnSlice::U32(x)=>bytes(tag,i,r,x[offset..offset+n].as_ptr() as usize,n),
   ColumnSlice::I64(x)=>bytes(tag,i,r,x[offset..offset+n].as_ptr() as usize,n),
   ColumnSlice::F64(x)=>bytes(tag,i,r,x[offset..offset+n].as_ptr() as usize,n),
   ColumnSlice::Bool(b)=>bits(tag,i,r,b,offset,n),
  }
 }
 pub(super) fn entry(columns:&[Column<'_>]){
  mark("entry");
  for (i,c) in columns.iter().enumerate(){
   let mut row=0;
   for chunk in c.chunks {
    let n=chunk.values.len();
    if n>0{
     read("descriptor",i,row,chunk.values,0,n);
     if let Some(b)=chunk.validity{bits("validity",i,row,b,0,n)}
    }
    row+=n;
   }
  }
 }
}

"##,
		)],
	},
	Patch {
		path: "rune/crates/rune/src/execution/column/lease.rs",
		digest: "beb31ba8734d24258c24bdcd29dbbae5cadefa2eded3bd18ec88bdbf3cd2dfa6",
		edits: &[
			(
				12,
				"\t/// Validate that every logical bit is accessible; reject overflow.\n",
				r##"#[cfg(feature = "morsel-observe")]
 pub(super) fn observed(self,index:usize,n:usize)->(usize,usize){
  assert!(index<=self.len && n<=self.len-index);
  let bit=self.offset.checked_add(index).unwrap();
  ((self.bytes.as_ptr() as usize).checked_add(bit/8).unwrap(),bit%8)
 }
"##,
			),
			(
				209,
				"\t\tmatch self {\n\t\t\tSelf::I8(v) => v.get(index).copied().map(i64::from),\n",
				r##"#[cfg(feature="morsel-observe")] if self.column_type().is_narrow() {
 crate::execution::column::observe::read("load",0,index,self,index,1);
}
"##,
			),
		],
	},
	Patch {
		path: "rune/crates/rune/src/execution/column/run.rs",
		digest: "7d3554025ea3c5687d5ef4da9ecc9a1e208fd0b1eb3628ce718dcfe8fcf6113f",
		edits: &[
			(
				59,
				"\tfor (dst, value) in out.iter_mut().zip(source) {\n",
				r##"#[cfg(feature="morsel-observe")] { use crate::execution::column::observe as o; o::conversion(source, out); }
"##,
			),
			(
				75,
				"\t\tmatch inputs[i] {\n",
				r##"#[cfg(feature="morsel-observe")] { use crate::execution::column::observe as o; o::input(i); }
"##,
			),
			(
				258,
				"\t\tlet allocation = |error| (error, None);\n\t\tif columns.len() != self.arity\n\t\t\t|| columns\n\t\t\t\t.iter()\n\t\t\t\t.zip(self.input_types())\n\t\t\t\t.any(|(c, ty)| c.ty != *ty)\n\t\t{\n\t\t\treturn Err((ColumnRefusal::Type, None));\n\t\t}\n\t\tlet len = columns[0].len;\n\t\tif columns.iter().any(|c| c.len != len) {\n\t\t\treturn Err((ColumnRefusal::Bounds, None));\n\t\t}\n\t\tif options.executor_limits.frames == 0 || options.executor_limits.slots < self.frame_slots {\n\t\t\treturn Err((ColumnRefusal::Memory, None));\n\t\t}\n\t\tif canceled() {\n\t\t\treturn Err((ColumnRefusal::Canceled, None));\n\t\t}\n\t\tlet mut room = self\n",
				r##"#[cfg(feature = "morsel-observe")] { use crate::execution::column::observe as o; o::entry(columns); }
"##,
			),
			(
				592,
				"\t\tlet mut path = Path::Scalar;\n",
				r##"#[cfg(feature = "morsel-observe")] { use crate::execution::column::observe as o; o::mark(if matches!(plan.fast,Some(Fast::BoolNot(_))){"zipper/BoolNot"}else if plan.fast.is_none(){"zipper/generic"}else{"zipper/fast"}); }
"##,
			),
			(
				610,
				"\t\t\t\tlet (inputs, offsets) = block_inputs(inputs, offsets, count, blocks);\n",
				r##"#[cfg(feature="morsel-observe")] { use crate::execution::column::observe as o; o::row(row); }
"##,
			),
			(
				638,
				"\t\t\t\t\t\tSome(engine.fused(\n",
				r##"#[cfg(feature = "morsel-observe")] { use crate::execution::column::observe as o; o::bytes("read",i,row,x[offsets[i]..].as_ptr() as usize,count); o::bytes("read",j,row,y[offsets[j]..].as_ptr() as usize,count); }
"##,
			),
			(
				657,
				"\t\t\t\t\t\tengine.float_pair(\n",
				r##"#[cfg(feature = "morsel-observe")] { use crate::execution::column::observe as o; o::bytes("read",i,row,x[offsets[i]..].as_ptr() as usize,count); o::bytes("read",j,row,y[offsets[j]..].as_ptr() as usize,count); }
"##,
			),
			(
				670,
				"\t\t\t\t\t\t\tengine.bits(x, &mut out[row / 8..(row + count) / 8]);\n",
				r##"#[cfg(feature = "morsel-observe")] { use crate::execution::column::observe as o; o::bytes("byte",i,row,x.as_ptr() as usize,count); }
"##,
			),
			(
				681,
				"\t\t\t\t\tlet (fault, simd) = operands::execute(\n",
				r##"#[cfg(feature = "morsel-observe")] { use crate::execution::column::observe as o; o::row(row); }
"##,
			),
			(
				753,
				"\tlet mut path = Path::Scalar;\n\tlet mut output = out;\n",
				r##"#[cfg(feature = "morsel-observe")] { use crate::execution::column::observe as o; o::mark("packed_not"); o::row(0); }
"##,
			),
			(
				770,
				"\t\t\tengine.bits(input, output);\n",
				r##"#[cfg(feature = "morsel-observe")] { use crate::execution::column::observe as o; o::bytes("byte",0,o::current(),input.as_ptr() as usize,input.len()*8); o::row(o::current()+input.len()*8); }
"##,
			),
			(
				781,
				"\t\t\t\ttail |= u8::from(!bits.bit(bytes.len() * 8 + bit)) << bit;\n",
				r##"#[cfg(feature = "morsel-observe")] { use crate::execution::column::observe as o; o::bits("tail",0,o::current(),bits,bytes.len()*8+bit,1); o::row(o::current()+1); }
"##,
			),
		],
	},
	Patch {
		path: "rune/crates/rune/src/execution/column/masked.rs",
		digest: "b1dbcac62e1b44ff69f9074eb7e4c0cc6a405e0e90c8075c916d5820310f60aa",
		edits: &[
			(
				15,
				"\tlet mut row = 0;\n\tlet mut valid = 0;\n",
				r##"#[cfg(feature = "morsel-observe")] { use crate::execution::column::observe as o; o::mark("intersect"); }
"##,
			),
			(
				34,
				"\t\t\t\tif !copied {\n",
				r##"#[cfg(feature = "morsel-observe")] { use crate::execution::column::observe as o; let i=cursors.iter().position(|c|core::ptr::eq(c,cursor)).unwrap(); o::bits("mask",i,row,*mask,cursor.offset,count); }
"##,
			),
			(
				83,
				"\t\tfor (i, node) in plan.nodes.iter().enumerate() {\n",
				r##"#[cfg(feature = "morsel-observe")] { use crate::execution::column::observe as o; for a in 0..plan.arity {o::read("recheck",a,row+j,inputs[a],offsets[a]+j,1);} }
"##,
			),
			(
				132,
				"\t\tlet validity_bits = BitSlice::new(validity.as_ref().expect(\"masked batch\"), 0, len)\n",
				r##"#[cfg(feature = "morsel-observe")] { use crate::execution::column::observe as o; o::mark(if matches!(plan.fast,Some(Fast::BoolNot(_))){"run_masked/BoolNot"}else if plan.fast.is_none(){"run_masked/generic"}else if matches!(plan.fast,Some(Fast::I64Add(..))){"run_masked/I64Add"}else{"run_masked/Fused"}); }
"##,
			),
			(
				208,
				"\t\t\t\tinput.read_words(offsets[i], count, &mut bits[..nwords]);\n",
				r##"#[cfg(feature = "morsel-observe")] { use crate::execution::column::observe as o; o::bits("read",i,row,input,offsets[i],count); }
"##,
			),
			(
				217,
				"\t\t\t\tlet (inputs, offsets) = block_inputs(inputs, offsets, count, blocks);\n",
				r##"#[cfg(feature="morsel-observe")] { use crate::execution::column::observe as o; o::row(row); }
"##,
			),
			(
				245,
				"\t\t\t\t\t\tlet (fault, simd) = operands::execute(\n",
				r##"#[cfg(feature="morsel-observe")] crate::execution::column::observe::row(output_row);
"##,
			),
			(
				330,
				"\t\t\tlet failed = engine.fused(x, y, out);\n",
				r##"#[cfg(feature = "morsel-observe")] { use crate::execution::column::observe as o; o::bytes("read",i,row,x.as_ptr() as usize,n); o::bytes("read",j,row,y.as_ptr() as usize,n); }
"##,
			),
		],
	},
	Patch {
		path: "rune/crates/rune/src/execution/column/masked_float.rs",
		digest: "05991a4e4e1a2325c851b64b0b8b591e61637f137b7b1b0e9c2d324a7da7e687",
		edits: &[
			(
				38,
				"\tlet validity_bits = BitSlice::new(validity.as_ref().expect(\"masked validity\"), 0, len)\n",
				r##"#[cfg(feature = "morsel-observe")] { use crate::execution::column::observe as o; o::mark("masked_float"); }
"##,
			),
			(
				81,
				"\t\t\toutput.masked_block(engine, x, rhs, &masks[..nwords]);\n",
				r##"#[cfg(feature = "morsel-observe")] { use crate::execution::column::observe as o; o::bytes("read",i,row,x.as_ptr() as usize,count); o::bytes("read",j,row,y.as_ptr() as usize,count); }
"##,
			),
		],
	},
	Patch {
		path: "rune/crates/rune/src/execution/column/flat.rs",
		digest: "2a037e8c4e5d6486e8b495ddbf3802a6b5a0a13e1596792faf091e78e8dce685",
		edits: &[
			(
				102,
				"\t\tlet mut row = 0;\n",
				r##"#[cfg(feature = "morsel-observe")] { use crate::execution::column::observe as o; o::mark("run_flat"); }
"##,
			),
			(
				108,
				"\t\t\tlet (views, offsets) = block_inputs(inputs, [row; 3], count, blocks);\n",
				r##"#[cfg(feature="morsel-observe")] { use crate::execution::column::observe as o; o::row(row); }
"##,
			),
			(
				120,
				"\t\t\t\t\tout.fused(\n",
				r##"#[cfg(feature = "morsel-observe")] { use crate::execution::column::observe as o; o::bytes("read",i,row,x[offsets[i]..offsets[i]+count].as_ptr() as usize,count); o::bytes("read",j,row,y[offsets[j]..offsets[j]+count].as_ptr() as usize,count); }
"##,
			),
			(
				143,
				"\t\t\t\t\tout.pair(\n",
				r##"#[cfg(feature = "morsel-observe")] { use crate::execution::column::observe as o; o::bytes("read",i,row,x[offsets[i]..offsets[i]+count].as_ptr() as usize,count); o::bytes("read",j,row,y[offsets[j]..offsets[j]+count].as_ptr() as usize,count); }
"##,
			),
		],
	},
	Patch {
		path: "rune/crates/rune/src/execution/column/operands.rs",
		digest: "190c5c746f7fc1a42bc676aa349b156b9e5581e537e2d67acbb2ae2468da3a76",
		edits: &[(
			86,
			"\t\tmatch operand {\n",
			r##"#[cfg(feature = "morsel-observe")] { use crate::execution::column::observe as o; if let Operand::Input(i)=operand {o::read("generic",i,o::current(),self.inputs[i],self.offsets[i],self.n);} }
"##,
		)],
	},
	Patch {
		path: "rune/crates/rune/src/execution/column/f64_plan.rs",
		digest: "d3ec7e7b3da7a568dbe9fc2de9d49da81078b75b372511e76888079a183d8f80",
		edits: &[
			(
				82,
				"\t\tmatch operand {\n",
				r##"#[cfg(feature = "morsel-observe")] { use crate::execution::column::observe as o; if let Operand::Input(i)=operand {o::bytes("read",i,o::current(),self.inputs[i].as_ptr() as usize,self.len);} }
"##,
			),
			(
				198,
				"\tlet mut row = 0;\n",
				r##"#[cfg(feature = "morsel-observe")] { use crate::execution::column::observe as o; o::mark("f64_plan"); }
"##,
			),
			(
				221,
				"\t\tfor node in &plan.nodes {\n",
				r##"#[cfg(feature = "morsel-observe")] { use crate::execution::column::observe as o; o::row(row); }
"##,
			),
		],
	},
	Patch {
		path: "rune/crates/rune/src/execution/column/predicate.rs",
		digest: "385a73a0effde1d6f12d88ced89904a398af9e3dbeac41996a5528d15671b845",
		edits: &[
			(
				234,
				"\t\t\t\tmatch self.inputs[i] {\n",
				r##"#[cfg(feature = "morsel-observe")] { use crate::execution::column::observe as o; o::read("read",i,o::current(),self.inputs[i],start,self.len); }
"##,
			),
			(
				383,
				"\tlet mut row = 0;\n",
				r##"#[cfg(feature = "morsel-observe")] { use crate::execution::column::observe as o; o::mark("predicate"); }
"##,
			),
			(
				405,
				"\t\tlet (inputs, offsets) = block_inputs(inputs, offsets, count, blocks);\n",
				r##"#[cfg(feature="morsel-observe")] { use crate::execution::column::observe as o; o::row(row); }
"##,
			),
			(
				406,
				"\t\tlet words = count.div_ceil(64);\n",
				r##"#[cfg(feature = "morsel-observe")] { use crate::execution::column::observe as o; o::row(row); }
"##,
			),
		],
	},
];

fn insert(source: &str, patch: &Patch) -> Option<String> {
	let mut result = source.to_owned();
	for &(line, anchor, addition) in patch.edits.iter().rev() {
		let index = source
			.split_inclusive('\n')
			.take(line - 1)
			.map(str::len)
			.sum::<usize>();
		if !source[index..].starts_with(anchor) || source.matches(anchor).count() != 1 {
			return None;
		}
		result.insert_str(index, addition);
	}
	Some(result)
}

fn edits(root: &Path, patches: &[Patch]) -> Vec<(&'static str, String)> {
	patches
		.iter()
		.map(|patch| {
			let path = root.join(patch.path);
			let check = Command::new("sha256sum").arg(&path).output().unwrap();
			assert!(check.status.success());
			assert_eq!(
				String::from_utf8(check.stdout)
					.unwrap()
					.split_whitespace()
					.next(),
				Some(patch.digest)
			);
			let source = fs::read_to_string(path).unwrap();
			(
				patch.path,
				insert(&source, patch).expect("observer anchor drift"),
			)
		})
		.collect()
}

fn git(path: &Path, args: &[&str]) -> Vec<u8> {
	let result = Command::new("git")
		.current_dir(path)
		.args(args)
		.output()
		.unwrap();
	assert!(result.status.success(), "{args:?} {:?}", result.stderr);
	result.stdout
}
fn matches_patch(paths: &[u8], expected: &[(&str, String)]) -> bool {
	let mut files: Vec<_> = expected.iter().map(|(path, _)| *path).collect();
	files.sort_unstable();
	files
		.iter()
		.flat_map(|p| p.bytes().chain([0]))
		.eq(paths.iter().copied())
}

/// Only write into a new local clone. Check all changes including new files.
pub fn stage(root: &Path, copy: &Path, receipt: &Path) {
	stage_with(root, copy, receipt, PATCHES)
}
pub fn stage_with(root: &Path, copy: &Path, receipt: &Path, patches: &[Patch]) {
	let changes = edits(root, patches);
	assert!(!copy.exists());
	git(
		root,
		&[
			"clone",
			"--quiet",
			"--local",
			"--no-checkout",
			".",
			copy.to_str().unwrap(),
		],
	);
	git(copy, &["checkout", "--quiet", "--detach", "HEAD"]);
	assert_eq!(
		git(root, &["rev-parse", "HEAD"]),
		git(copy, &["rev-parse", "HEAD"])
	);
	for (path, data) in &changes {
		fs::write(copy.join(path), data).unwrap();
	}
	git(copy, &["add", "--force", "--all"]);
	let diff = git(
		copy,
		&[
			"diff",
			"--cached",
			"--binary",
			"--no-ext-diff",
			"--no-renames",
			"HEAD",
		],
	);
	fs::write(receipt, &diff).unwrap();
	let paths = git(
		copy,
		&[
			"diff",
			"--cached",
			"--name-only",
			"--no-renames",
			"-z",
			"HEAD",
		],
	);
	assert!(matches_patch(&paths, &changes));
	assert!(git(copy, &["diff", "--cached", "--summary", "HEAD"]).is_empty());
	for (path, data) in changes {
		assert_eq!(git(copy, &["show", &format!(":{path}")]), data.as_bytes());
		assert_eq!(fs::read(copy.join(path)).unwrap(), data.as_bytes());
	}
	assert!(git(copy, &["diff", "--name-only"]).is_empty());
}

pub fn controls(root: &Path) {
	controls_with(root, PATCHES)
}
pub fn controls_with(root: &Path, patches: &[Patch]) {
	let changes = edits(root, patches);
	for patch in patches {
		let text = fs::read_to_string(root.join(patch.path)).unwrap();
		for &(_, anchor, _) in patch.edits {
			assert!(insert(&format!("\n{text}"), patch).is_none());
			assert!(insert(&text.replacen(anchor, "changed\n", 1), patch).is_none());
			assert!(insert(&text.replacen(anchor, "", 1), patch).is_none());
			assert!(insert(&format!("{text}{anchor}"), patch).is_none());
		}
	}
	let mut paths: Vec<_> = changes.iter().map(|(p, _)| *p).collect();
	paths.sort_unstable();
	let list = paths.join("\0") + "\0";
	assert!(matches_patch(list.as_bytes(), &changes));
	assert!(!matches_patch(
		(list + "unrelated.rs\0").as_bytes(),
		&changes
	));
}
