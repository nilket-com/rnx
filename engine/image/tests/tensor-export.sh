#!/bin/sh
# The product launcher selects the linked file provider in either native mode.
set -eu
stock=$1
linked=$2
data=$3
tmp=$4
file=$tmp/export.rn
start='let frame=polars::read_csv(args[0],[("a","f64"),("b","f64"),("c","f64")])?;'
printf 'a,b,c\n1.25,-2.5,3.75\n8.5,-9.25,10.125\n' >"$tmp/matrix.csv"
parity() {
	input=$1
	expected=$2
	shift 2
	old=0
	"$stock" run --engine=legacy "$file" "$input" >"$tmp/expected" 2>"$tmp/stock.err" || old=$?
	test "$old" = "$expected"
	for mode in off on; do
		new=0
		RNX_TEST_DENSE_CELLS="$tmp/cells" "$linked" run --native="$mode" "$file" "$input" >"$tmp/actual" 2>"$tmp/file.err" || new=$?
		test "$new" = "$expected"
		cmp "$tmp/actual" "$tmp/expected"
		cmp "$tmp/file.err" "$tmp/stock.err"
		if [ "$#" -gt 0 ]; then
			test "$(sha256sum <"$tmp/cells" | cut -d' ' -f1)" = "$1"
			rm -- "$tmp/cells"
		fi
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
parity "$data" 0 5fd7e752a02335992226985b3c25d23d43a89d7ed43672f3f6fc58923ccedd86
for dtype in f32 f64; do
	matrix="let t=candle::Tensor::from_dense(frame.to_dense([\"c\",\"a\",\"b\"],\"$dtype\")?)?;"
	printf 'pub fn main(args){%s%s%s}\n' "$start" "$matrix" 'let labels=["z","x","y"]; let d=t.to_dense(labels)?; drop(t); println!("{:?} {:?} {} {:?}",d.shape(),d.names(),d.dtype(),labels); Ok(())' >"$file"
	# Row-major c, a, b. Independent IEEE-754 encodings for the two rows.
	case $dtype in
		f32) bits='40700000 3fa00000 c0200000 41220000 41080000 c1140000' ;;
		f64) bits='400e000000000000 3ff4000000000000 c004000000000000 4024400000000000 4021000000000000 c022800000000000' ;;
	esac
	hash=$(printf '%s \n' "$bits" | sha256sum | cut -d' ' -f1)
	parity "$tmp/matrix.csv" 0 "$hash"
done
long=$(printf '%0257d' 0)
for setup in 'let n=7;' 'let n=[];' 'let n=["a",7];' 'let n=["a","a"];' \
	'let n=["a"];' 'let n=["a","a",7];' 'let s="x"; let n=[s]; drop(s);' \
	'let n=["a"]; drop(n);' 'let n=[]; for i in 0..4097 { n.push("x"); }' \
	"let n=[\"$long\"];"; do
	for use in 'match t.to_dense(n) { Err(e)=>println!("{e}"), Ok(_)=>panic!("unexpected block") }; Ok(())' \
		'let d=t.to_dense(n)?; d.shape()'; do
		printf 'pub fn main(args){%s%s%s println!("before"); %s}\n' "$start" "$matrix" "$setup" "$use" >"$file"
		case $use in match*) status=0 ;; *) status=1 ;; esac
		parity "$tmp/matrix.csv" "$status"
		grep -Fxq before "$tmp/actual"
	done
done
