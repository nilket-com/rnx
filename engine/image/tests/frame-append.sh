#!/bin/sh
# Compare all columns of a frame produced by a borrowed (frame, block) pair.
set -eu
here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
. "$here/parity-case.sh"
stock=$1 linked=$2 data=$3 tmp=$4
legacy_file_oracle=$5
file=$tmp/append.rn
compare_append() {
	name=$1 input=$2 status=$3
	old=0
	"$legacy_file_oracle" run "$file" "$input" >"$tmp/expected" 2>"$tmp/legacy.err" || old=$?
	test "$old" = "$status"
	for mode in off on; do
		stock_code=0
		"$stock" run --native="$mode" --debug-engine "$file" "$input" >"$tmp/stock.out" 2>"$tmp/route" || stock_code=$?
		test "$stock_code" = "$old"
		grep -Fxq "rnx: engine=execution native-requested=$mode" "$tmp/route"
		sed '/^rnx: engine=execution native-requested=/d' "$tmp/route" >"$tmp/stock.err"
		cmp "$tmp/expected" "$tmp/stock.out"
		cmp "$tmp/legacy.err" "$tmp/stock.err"
		new=0
		RNX_TEST_DENSE_CELLS="$tmp/append-cells" "$linked" run --native="$mode" "$file" "$input" >"$tmp/actual" 2>"$tmp/file.err" || new=$?
		test "$new" = "$old"
		cmp "$tmp/expected" "$tmp/actual"
		cmp "$tmp/legacy.err" "$tmp/file.err"
		if [ "$#" -eq 4 ]; then
			test "$(sha256sum <"$tmp/append-cells" | cut -d' ' -f1)" = "$4"
			rm -- "$tmp/append-cells"
		fi
		parity_case "append-$name-$mode" "$old" "$new" "$tmp/actual" "$tmp/file.err"
	done
}
# Display compares names, order and types with stock. Re-export the appended
# frame as f64 so the same bit-pattern observer covers every numeric cell.
readback() {
	printf 'println!("{}", result);let names=%s;let all=candle::Tensor::from_dense(result.to_dense(names,"f64")?)?; let out=all.to_dense(names)?;println!("{:?}",out.shape());Ok(())\n}\n' "$1"
}
sed '/let top =/,$d' "$data/../candle/model.rn" >"$file"
printf 'let result=scored;\n' >>"$file"
readback '["id","a","b","c","score"]' >>"$file"
# 320 row-major f64 bit patterns from the independent notebook model_expected.
compare_append model "$data" 0 8fa2155b8ee8444ff6b78e759af1cc036aa82adf6bb1705ee0bb3317ad2f9994

printf 'id\n7\n9\n' >"$tmp/ids.csv"
printf 'x,y\n1.25,-2.5\n3.75,4.5\n' >"$tmp/block.csv"
prefix='pub fn main(args){let dir=args[0];let f=polars::read_csv(`${dir}/ids.csv`,[("id","i64")])?;'
for dtype in f32 f64; do
	for origin in frame tensor; do
		printf '%slet src=polars::read_csv(`${dir}/block.csv`,[("x","f64"),("y","f64")])?;let d=src.to_dense(["y","x"],"%s")?;\n' "$prefix" "$dtype" >"$file"
		case $origin in
			frame) echo 'let result=f.with_dense(d)?;println!("{} {:?}",f.width(),d.names());' ;;
			tensor) echo 'let t=candle::Tensor::from_dense(d)?;let result=f.with_dense(t.to_dense(["y","x"])?)?;' ;;
		esac >>"$file"
		readback '["id","y","x"]' >>"$file"
		# Rows [7,-2.5,1.25] and [9,4.5,3.75].
		compare_append "$origin-$dtype" "$tmp" 0 64d03df0ac80416dc73ad9cacd9160d6f061fe9b0415eacc86fb726c292fbdb7
	done
done
for problem in height duplicate both; do
	case $problem in duplicate) values='7\n9' ;; *) values=7 ;; esac
	case $problem in height) column=x ;; *) column=id ;; esac
	printf '%s\n%b\n' "$column" "$values" >"$tmp/invalid.csv"
	for form in caught propagated; do
		printf '%slet other=polars::read_csv(`${dir}/invalid.csv`,[("%s","i64")])?;let d=other.to_dense(["%s"],"f64")?;println!("before");\n' "$prefix" "$column" "$column" >"$file"
		case $form in
			caught) echo 'match f.with_dense(d){Ok(_)=>panic!("expected error"),Err(e)=>println!("{e}")};Ok(())}' >>"$file"; code=0; stream=expected ;;
			propagated) echo 'let result=f.with_dense(d)?;result.width()}' >>"$file"; code=1; stream=legacy.err ;;
		esac
		compare_append "$problem-$form" "$tmp" "$code"
		grep -Fxq before "$tmp/expected"
		case $problem in
			duplicate) grep -Fq 'id' "$tmp/$stream" ;;
			*) grep -Fq 'with_dense: the block has 1 rows, the frame 2' "$tmp/$stream" ;;
		esac
	done
done
# The unmodified script's next operation requires fallback. An effect before
# the newly enrolled prefix must still be emitted only once.
sed 's/let dir =/println!("model-start"); let dir =/' "$data/../candle/model.rn" >"$file"
"$legacy_file_oracle" run "$file" "$data" >"$tmp/expected" 2>"$tmp/legacy.err"
for mode in off on; do
	"$stock" run --native="$mode" --debug-engine "$file" "$data" >"$tmp/actual" 2>"$tmp/route"
	grep -q '^rnx: engine=legacy refusal=OpaqueReceiver' "$tmp/route"
	test "$(grep -Fxc model-start "$tmp/actual")" = 1
	cmp "$tmp/expected" "$tmp/actual"
	sed '/^rnx: engine=legacy /d' "$tmp/route" >"$tmp/stock.err"
	cmp "$tmp/legacy.err" "$tmp/stock.err"
	parity_case "append-model-fallback-$mode" 0 0 "$tmp/actual" "$tmp/stock.err"
done
"$stock" --no-splash --color=never repl --engine=execution >"$tmp/session.out" 2>"$tmp/session.err" <<'RUNE'
println!("append-start");let f=polars::read_csv("unopened",[("id","i64")])?;let d=f.to_dense(["id"],"f32")?;f.with_dense(d)?.width()
println!("continued {}",42)
:quit
RUNE
grep -Fq 'refused:' "$tmp/session.err"
grep -Fq 'continued 42' "$tmp/session.out"
if grep -Fq append-start "$tmp/session.out"; then exit 1; fi
parity_case append-session-refusal
