#!/bin/sh
# The product launcher selects the linked file provider in either native mode.
set -eu
here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
. "$here/parity-case.sh"
linked=$1
data=$2
scratch_dir=$3
legacy_file_oracle=$4
file=$scratch_dir/export.rn
start='let frame=polars::read_csv(args[0],[("a","f64"),("b","f64"),("c","f64")])?;'
printf 'a,b,c\n1.25,-2.5,3.75\n8.5,-9.25,10.125\n' >"$scratch_dir/matrix.csv"
parity() {
	case_id=$1
	input=$2
	expected=$3
	shift 3
	old=0
	"$legacy_file_oracle" run "$file" "$input" >"$scratch_dir/expected" 2>"$scratch_dir/stock.err" || old=$?
	test "$old" = "$expected"
	for mode in off on; do
		new=0
		RNX_TEST_DENSE_CELLS="$scratch_dir/cells" "$linked" run --native="$mode" "$file" "$input" >"$scratch_dir/actual" 2>"$scratch_dir/file.err" || new=$?
		test "$new" = "$expected"
		cmp "$scratch_dir/actual" "$scratch_dir/expected"
		cmp "$scratch_dir/file.err" "$scratch_dir/stock.err"
		if [ "$#" -gt 0 ]; then
			test "$(sha256sum <"$scratch_dir/cells" | cut -d' ' -f1)" = "$1"
			rm -- "$scratch_dir/cells"
		fi
		parity_case "export-$case_id-$mode" "$old" "$new" "$scratch_dir/actual" "$scratch_dir/file.err"
	done
}
# Validate the 64 exported f32 bit patterns against the established model oracle.
sed '/let scored =/,$d' "$data/../candle/model.rn" >"$file"
cat >>"$file" <<'RUNE'
	let d=y.to_dense(["score"])?;
	println!("{:?} {:?} {} {}", d.shape(), d.names(), d.dtype(), y.elem_count());
	Ok(())
}
RUNE
parity model "$data" 0 5fd7e752a02335992226985b3c25d23d43a89d7ed43672f3f6fc58923ccedd86
for dtype in f32 f64; do
	matrix="let t=candle::Tensor::from_dense(frame.to_dense([\"c\",\"a\",\"b\"],\"$dtype\")?)?;"
	printf 'pub fn main(args){%s%s%s}\n' "$start" "$matrix" 'let labels=["z","x","y"]; let d=t.to_dense(labels)?; drop(t); println!("{:?} {:?} {} {:?}",d.shape(),d.names(),d.dtype(),labels); Ok(())' >"$file"
	# Row-major c, a, b. Independent IEEE-754 encodings for the two rows.
	case $dtype in
		f32) bits='40700000 3fa00000 c0200000 41220000 41080000 c1140000' ;;
		f64) bits='400e000000000000 3ff4000000000000 c004000000000000 4024400000000000 4021000000000000 c022800000000000' ;;
	esac
	hash=$(printf '%s \n' "$bits" | sha256sum | cut -d' ' -f1)
	parity "$dtype" "$scratch_dir/matrix.csv" 0 "$hash"
done
long=$(printf '%0257d' 0)
for setup in 'scalar|let n=7;' 'empty|let n=[];' 'mixed|let n=["a",7];' 'duplicate|let n=["a","a"];' \
	'short|let n=["a"];' 'mixed-duplicate|let n=["a","a",7];' 'moved-string|let s="x"; let n=[s]; drop(s);' \
	'moved-list|let n=["a"]; drop(n);' 'too-many|let n=[]; for i in 0..4097 { n.push("x"); }' \
	"long|let n=[\"$long\"];"; do
	name=${setup%%|*}
	setup=${setup#*|}
	for use in 'match t.to_dense(n) { Err(e)=>println!("{e}"), Ok(_)=>panic!("unexpected block") }; Ok(())' \
		'let d=t.to_dense(n)?; d.shape()'; do
		printf 'pub fn main(args){%s%s%s println!("before"); %s}\n' "$start" "$matrix" "$setup" "$use" >"$file"
		case $use in match*) status=0 ;; *) status=1 ;; esac
		parity "names-$name-$status" "$scratch_dir/matrix.csv" "$status"
		grep -Fxq before "$scratch_dir/actual"
	done
done

# A finite source cell reaches each IEEE non-finite through an enrolled unary.
start='let f=polars::read_csv(args[0],[("x","f64")])?;let t=candle::Tensor::from_dense(f.to_dense(["x"],"f32")?)?;'
for op in sqrt recip; do
	case $op in sqrt) cell=-1 ;; recip) cell=0 ;; esac
	printf 'x\n%s\n' "$cell" >"$scratch_dir/value.csv"
	for form in caught propagated bad-names; do
		message='interchange: a non-finite value at row 0, column "x"'
		case $form in
			caught) status=0; use='match y.to_dense(["x"]) {Err(e)=>println!("{e}"),Ok(_)=>panic!("expected error")};Ok(())' ;;
			propagated) status=1; use='let d=y.to_dense(["x"])?;d.shape()' ;;
			bad-names) status=1; use='let d=y.to_dense(["x","z"])?;d.shape()'; message='2 names for 1 columns' ;;
		esac
		printf 'pub fn main(args){%s let y=t.%s()?;println!("before");%s}\n' "$start" "$op" "$use" >"$file"
		parity "$op-$form" "$scratch_dir/value.csv" "$status"
		grep -Fxq before "$scratch_dir/expected"
		case $form in caught) stream=expected ;; *) stream=stock.err ;; esac
		grep -Fq "$message" "$scratch_dir/$stream"
	done
done
