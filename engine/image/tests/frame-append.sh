#!/bin/sh
# Compare all columns of a frame produced by a borrowed (frame, block) pair.
set -eu
here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
. "$here/parity-case.sh"
stock=$1 linked=$2 data=$3 scratch_dir=$4
legacy_file_oracle=$5
file=$scratch_dir/append.rn
compare_append() {
	name=$1 input=$2 status=$3
	old=0
	"$legacy_file_oracle" run "$file" "$input" >"$scratch_dir/expected" 2>"$scratch_dir/legacy.err" || old=$?
	test "$old" = "$status"
	for mode in off on; do
		stock_code=0
		"$stock" run --native="$mode" --debug-engine "$file" "$input" >"$scratch_dir/stock.out" 2>"$scratch_dir/route" || stock_code=$?
		test "$stock_code" = "$old"
		grep -Fxq "rnx: engine=execution native-requested=$mode" "$scratch_dir/route"
		sed '/^rnx: engine=execution native-requested=/d' "$scratch_dir/route" >"$scratch_dir/stock.err"
		cmp "$scratch_dir/expected" "$scratch_dir/stock.out"
		cmp "$scratch_dir/legacy.err" "$scratch_dir/stock.err"
		new=0
		RNX_TEST_DENSE_CELLS="$scratch_dir/append-cells" "$linked" run --native="$mode" "$file" "$input" >"$scratch_dir/actual" 2>"$scratch_dir/file.err" || new=$?
		test "$new" = "$old"
		cmp "$scratch_dir/expected" "$scratch_dir/actual"
		cmp "$scratch_dir/legacy.err" "$scratch_dir/file.err"
		if [ "$#" -eq 4 ]; then
			test "$(sha256sum <"$scratch_dir/append-cells" | cut -d' ' -f1)" = "$4"
			rm -- "$scratch_dir/append-cells"
		fi
		parity_case "append-$name-$mode" "$old" "$new" "$scratch_dir/actual" "$scratch_dir/file.err"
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

printf 'id\n7\n9\n' >"$scratch_dir/ids.csv"
printf 'x,y\n1.25,-2.5\n3.75,4.5\n' >"$scratch_dir/block.csv"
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
		compare_append "$origin-$dtype" "$scratch_dir" 0 64d03df0ac80416dc73ad9cacd9160d6f061fe9b0415eacc86fb726c292fbdb7
	done
done
for problem in height duplicate both; do
	case $problem in duplicate) values='7\n9' ;; *) values=7 ;; esac
	case $problem in height) column=x ;; *) column=id ;; esac
	printf '%s\n%b\n' "$column" "$values" >"$scratch_dir/invalid.csv"
	for form in caught propagated; do
		printf '%slet other=polars::read_csv(`${dir}/invalid.csv`,[("%s","i64")])?;let d=other.to_dense(["%s"],"f64")?;println!("before");\n' "$prefix" "$column" "$column" >"$file"
		case $form in
			caught) echo 'match f.with_dense(d){Ok(_)=>panic!("expected error"),Err(e)=>println!("{e}")};Ok(())}' >>"$file"; code=0; stream=expected ;;
			propagated) echo 'let result=f.with_dense(d)?;result.width()}' >>"$file"; code=1; stream=legacy.err ;;
		esac
		compare_append "$problem-$form" "$scratch_dir" "$code"
		grep -Fxq before "$scratch_dir/expected"
		case $problem in
			duplicate) grep -Fq 'id' "$scratch_dir/$stream" ;;
			*) grep -Fq 'with_dense: the block has 1 rows, the frame 2' "$scratch_dir/$stream" ;;
		esac
	done
done
# Keep the original model and the version call as direct controls. Holding
# the same function as a value still forces fallback before the first print.
for variant in direct version fallback; do
	case $variant in
		direct) model_end='Ok(())' ;;
		version) model_end='polars::version();Ok(())' ;;
		fallback) model_end='let version = polars::version; version();Ok(())' ;;
	esac
	sed -e 's/let dir =/println!("model-start"); let dir =/' -e "s/Ok(())/$model_end/" "$data/../candle/model.rn" >"$file"
	for mode in off on; do
		"$legacy_file_oracle" run --native="$mode" "$file" "$data" >"$scratch_dir/expected" 2>"$scratch_dir/legacy.err"
		"$stock" run --native="$mode" --debug-engine "$file" "$data" >"$scratch_dir/actual" 2>"$scratch_dir/route"
		route="engine=execution native-requested=$mode"
		if [ "$variant" = fallback ]; then route='engine=legacy refusal=OpaqueEntry'; fi
		test "$(grep -c '^rnx: engine=' "$scratch_dir/route")" = 1
		grep -Fxq "rnx: $route" "$scratch_dir/route"
		test "$(grep -Fxc model-start "$scratch_dir/actual")" = 1
		cmp "$scratch_dir/expected" "$scratch_dir/actual"
		sed '/^rnx: engine=/d' "$scratch_dir/route" >"$scratch_dir/stock.err"
		cmp "$scratch_dir/legacy.err" "$scratch_dir/stock.err"
		parity_case "append-model-$variant-$mode" 0 0 "$scratch_dir/actual" "$scratch_dir/stock.err"
	done
done
"$stock" --no-splash --color=never repl --engine=execution >"$scratch_dir/session.out" 2>"$scratch_dir/session.err" <<'RUNE'
println!("append-start");let f=polars::read_csv("unopened",[("id","i64")])?;let d=f.to_dense(["id"],"f32")?;f.with_dense(d)?.width()
println!("continued {}",42)
:quit
RUNE
grep -Fq 'refused:' "$scratch_dir/session.err"
grep -Fq 'continued 42' "$scratch_dir/session.out"
if grep -Fq append-start "$scratch_dir/session.out"; then exit 1; fi
parity_case append-session-refusal
