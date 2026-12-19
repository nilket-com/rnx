//! Exact insertion manifest for the isolated joined-worker witness.
use crate::observe_morsels::{Patch, controls_with, stage_with};
use std::path::Path;
const PATCHES: &[Patch] = &[
	Patch {
		path: "src/column.rs",
		digest: "8cf8802af71edb33839972b0f751ce173193acd8f9bd4de7db3cf0bbe969b019",
		edits: &[(
			19,
			"mod prepare;\n",
			r##"
/// Process-wide counters. Each instrumented test runs alone.
pub mod witness {
 use std::sync::atomic::{AtomicUsize,Ordering::SeqCst};
 static SLOTS:[AtomicUsize; 12]=[const{AtomicUsize::new(0)};12];
 pub static FAULT:AtomicUsize=AtomicUsize::new(0);
 pub fn mark(slot:usize){
 let worker=std::thread::current().name()==Some("rnx-polars-engine");
 SLOTS[slot+6*usize::from(worker)].fetch_add(1,SeqCst);
 }
 pub fn plant(n:usize)->bool{let hit=FAULT.load(SeqCst)==n;if hit{mark(5)}hit}
 pub fn take()->[usize;12]{std::array::from_fn(|i|SLOTS[i].swap(0,SeqCst))}
}

"##,
		)],
	},
	Patch {
		path: "src/column/prepare.rs",
		digest: "0c3f477842665b50f146c4ed95d43978a012e0ca26cd983a7386d61e54ee101b",
		edits: &[
			(
				124,
				"\tlet (refusal, context) =\n",
				r##"if super::witness::plant(3){
 sources=Sources::new();sources.insert(Source::memory("pub fn map(").unwrap()).unwrap();
}
let hash=if super::witness::plant(2){Hash::type_hash(["absent"])}else{hash};
"##,
			),
			(
				128,
				"\t\t\t\t\tlet graph =\n",
				r##"let limits=if super::witness::plant(1){Limits{bytes:263,..limits}}else{limits};
"##,
			),
			(
				130,
				"\t\t\t\t\tmatch graph {\n",
				r##"let graph=if super::witness::plant(4){Err(ColumnRefusal::EntryAuthority)}else if super::witness::plant(5){Err(ColumnRefusal::Bounds)}else{graph};
"##,
			),
			(
				132,
				"\t\t\t\t\t\t\tlet charge = prepared.row_charge();\n",
				r##"super::witness::mark(0);
"##,
			),
			(
				163,
				"\tif requires_core {\n",
				r##"if !requires_core {super::witness::mark(1);}
"##,
			),
		],
	},
	Patch {
		path: "src/column/views.rs",
		digest: "7be14282a9e8bd9a65172e0c381f69bcd0539e9f293de15e13fa674bfdcb9b81",
		edits: &[(
			110,
			"\tpub fn value(&mut self, input: Input<'_>) -> Scalar {\n",
			r##"pub(super) fn check_read(&mut self, input:Input<'_>, i:usize, row:usize){
 if !input.ty.is_narrow(){return;}
 let mut j=row;
 let expected=input.chunks.iter().find(|c|{
 if j<c.values.len(){true}else{j-=c.values.len();false}
 }).unwrap();
 fn addr(values:ColumnSlice<'_>, pos:usize)->usize{
  macro_rules! at {($v:ident)=>{std::ptr::from_ref(&$v[pos]) as usize}}
  match values{
   ColumnSlice::I8(v)=>at!(v), ColumnSlice::I16(v)=>at!(v), ColumnSlice::I32(v)=>at!(v),
   ColumnSlice::U8(v)=>at!(v), ColumnSlice::U16(v)=>at!(v), ColumnSlice::U32(v)=>at!(v),
   _=>unreachable!()
  }
 }
 assert_eq!(addr(self.current(input).values,self.offset),addr(expected.values,j),"input {i} row {row}");
}
"##,
		)],
	},
	Patch {
		path: "src/column/scalar.rs",
		digest: "7c93021cefcd9dbe12699560331c22ff30028ee4c13b5536e73f1255599fa504",
		edits: &[
			(
				63,
				"\t\t\t\t\targs[i] = cursors[i].value(*input);\n",
				r##"cursors[i].check_read(*input,i,row);
"##,
			),
			(
				132,
				"\t\tOk(match scalar {\n",
				r##"if matches!(scalar,Scalar::Stock{..}) {super::witness::mark(2);}
"##,
			),
			(
				171,
				"\t\t\t\tlet mut roots = [store.root_unit(), store.root_unit(), store.root_unit()];\n",
				r##"super::witness::mark(4);
"##,
			),
			(
				219,
				"\t\t\t\t\tlet result = match args.len() {\n",
				r##"super::witness::mark(3);
"##,
			),
		],
	},
	Patch {
		path: "adapters/polars/tests/column/narrow.rs",
		digest: "23d3b0e63edb414e6943490d70a847672b95e9d9d9377606164d44230ea0f6d7",
		edits: &[
			(
				180,
				"\t// Check the synchronous operation in the isolated build.\n",
				r##"let counts=host::witness::take();
eprintln!("worker events {counts:?}");
if _wide {
 assert_eq!(counts[1]+counts[7],1);
 assert_eq!((counts[2],counts[3],counts[8],counts[9]),(0,0,1,3));
} else {
 for i in [1,2,3,7,8,9]{assert_eq!(counts[i],0);}
}
if _core==usize::MAX{assert!((1..=200).contains(&counts[10]));return;}
assert_eq!(counts[4]+counts[10],_core);
if _core>0&&std::thread::current().name().unwrap().contains("borrowed"){assert_eq!(counts[10],_core)}

"##,
			),
			(
				245,
				"\t\t// Exercise isolated preparation failures here.\n",
				r##"use std::sync::atomic::Ordering::SeqCst;
let prior=host::witness::take();assert_eq!(prior,[0;12]);
for (i,reason) in crate::observe_narrow::FAILURES.iter().enumerate(){
 host::witness::FAULT.store(i+1,SeqCst);
 reject(&[ty],I64,ID,"map",reason);
 host::witness::FAULT.store(0,SeqCst);
 let counts=host::witness::take();assert_eq!(counts,[0,0,0,0,0,1,0,0,0,0,0,1]);
 eprintln!("injected {ty:?} {reason} {counts:?}");
}
"##,
			),
			(
				359,
				"\tcrate::observe_narrow::controls(\n",
				r##"let _unused = ||
"##,
			),
			(
				399,
				"\t\t\t\tlet mut unused = prepare(\"pub fn map(x,d) { d }\", &[ty, F64], F64);\n",
				r##"assert_eq!(host::witness::take(),[0;12]);
"##,
			),
			(
				428,
				"\t\t\t\tlet x = series(ty, 8192, false);\n",
				r##"let prior=host::witness::take(); for i in [1,2,3,7,8,9]{assert_eq!(prior[i],0);}
"##,
			),
		],
	},
];
pub const FAILURES: [&str; 5] = [
	"Refused(Memory)",
	"MissingFunction(Unsupported)",
	"Frontend(Unsupported",
	"Refused(EntryAuthority)",
	"Refused(Bounds)",
];
pub fn controls(root: &Path) {
	controls_with(root, PATCHES);
	for (i, &failure) in FAILURES.iter().enumerate() {
		assert_eq!(FAILURES.iter().position(|&s| s == failure), Some(i));
		assert!(
			PATCHES[1]
				.edits
				.iter()
				.filter(|e| e.2.contains(&format!("plant({})", i + 1)))
				.count()
				== 1
		);
	}
}
pub fn stage(root: &Path, copy: &Path, receipt: &Path) {
	controls(root);
	stage_with(root, copy, receipt, PATCHES);
}
