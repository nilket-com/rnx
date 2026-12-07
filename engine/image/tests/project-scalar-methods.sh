#!/bin/sh
# Usage: project-scalar-methods.sh STOCK_MANAGER EMPTY_OUTPUT_DIR
set -eu
manager=$(realpath -- "$1")
out=$(realpath -m -- "$2")
root=$(CDPATH= cd -- "$(dirname -- "$0")/../../.." && pwd)
mkdir -- "$out"
trap 'printf "FAIL %s\n" "$out" >&2' EXIT
mkdir -p "$out/project/src" "$out/images"
export RNX_PROJECT_CACHE="$out/cache" XDG_CACHE_HOME="$out/images"
export LC_ALL=C POLARS_MAX_THREADS=4 RAYON_NUM_THREADS=4
unset PERF_BUILDID_DIR RNX_FILE_ROUTE_FD
manifest=$out/project/rnx.toml
entry=$out/project/src/main.rn
data=$root/demos/data
corpus=$root/rune/tools/xtask/corpus/0185-s-field-s0-final1
cat >"$manifest" <<TOML
format = 2
[application]
entry = "src/main.rn"
[runtime]
path = "$root"
[native.candle]
path = "$root/adapters/candle"
package = "rnx-candle"
builder = "build"
hook = "plain"
presentation = true
[native.polars]
path = "$root/adapters/polars"
package = "rnx-polars"
builder = "build"
hook = "plain"
presentation = true
TOML
# Seed the supported project lock path with the runtime's pinned versions.
cp "$root/Cargo.lock" "$out/project/rnx.Cargo.lock"
app=
compare() {
	label=$1 expected=$2 reason=$3
	shift 3
	mkdir "$out/$label"
	dir=$out/$label
	"$manager" project lock --manifest "$manifest" --offline >"$dir/lock.log" 2>&1
	"$manager" project build --manifest "$manifest" --offline >"$dir/build.log" 2>&1
	cp "$out/project/.rnx/receipt.json" "$dir/project-receipt.json"
	candidate=$(jq -er '"\(.assembly_key)/artifacts/\(.executable_blake3)"' "$dir/project-receipt.json")
	if [ -n "$app" ]; then
		test "$app" = "$out/cache/entries/$candidate"
	else
		app=$out/cache/entries/$candidate
		sha256sum "$app" "$manager" >"$out/artifacts.sha256"
	fi

	for native in off on; do
		legacy=$dir/legacy-$native
		code=0
		"$app" run --native="$native" --engine=legacy "$entry" "$@" >"$legacy.out" 2>"$legacy.err" || code=$?
		test "$code" = "$expected"
		if [ "$reason" = execution ]; then
			case $label in
				mortgage|00179) cmp "$root/demos/out/01_mortgage.txt" "$legacy.out" ;;
				wrong-type) grep -Fq 'no method `abs` on `std::bool`' "$legacy.err" ;;
				overflow) grep -Fq 'Numerical overflow' "$legacy.err" ;;
			esac
			case $label in
				wrong-type|overflow) printf 'before\n' | cmp - "$legacy.out" ;;
			esac
		fi
		case $label in
			shapes|wrong-type|overflow)
				code=0
				"$manager" run --native="$native" --debug-engine "$entry" "$@" \
					>"$dir/stock-$native.out" 2>"$dir/stock-$native.route" || code=$?
				test "$code" = "$expected"
				grep -Fxq "rnx: engine=execution native-requested=$native" "$dir/stock-$native.route"
				sed '/^rnx: engine=execution native-requested=/d' "$dir/stock-$native.route" >"$dir/stock-$native.err"
				cmp "$legacy.out" "$dir/stock-$native.out"
				cmp "$legacy.err" "$dir/stock-$native.err"
				;;
		esac
		for via in manager direct; do
			record=$dir/$via-$native
			code=0
			if [ "$via" = manager ]; then
				RNX_FILE_ROUTE_FD=9 "$manager" project run --verify --manifest "$manifest" --native="$native" -- "$@" \
					>"$record.out" 2>"$record.err" 9>"$record.route" || code=$?
			else
				RNX_FILE_ROUTE_FD=9 "$app" run --native="$native" "$entry" "$@" \
					>"$record.out" 2>"$record.err" 9>"$record.route" || code=$?
			fi
			test "$code" = "$expected"
			cmp "$legacy.out" "$record.out"
			cmp "$legacy.err" "$record.err"
			if [ "$reason" = execution ]; then
				jq -es 'length == 1 and .[0].route == "execution"' "$record.route" >/dev/null
			else
				jq -es --arg reason "$reason" \
					'length == 1 and .[0].route == "legacy_refusal" and .[0].category == $reason' "$record.route" >/dev/null
			fi
		done
	done
}

cp "$root/demos/01_mortgage.rn" "$entry"
compare mortgage 0 execution
cp "$corpus/00179.source.rn" "$entry"
compare 00179 0 execution
for id in 00309 00348; do
	case $id in 00309) fn=test_float_fns ;; 00348) fn=int_ops ;; esac
	sed '/^#\[test\]$/d' "$corpus/$id.source.rn" >"$entry"
	printf '\npub fn main(_) { %s(); 0 }\n' "$fn" >>"$entry"
	sha256sum "$corpus/$id.source.rn" "$entry" >"$out/$id-input.sha256"
	compare "$id" 0 execution
done
cat >"$entry" <<'RUNE'
fn measure(a, b) { [a.abs(), b.round()] }
pub fn main(args) {
	let (f, i) = (-2.5, -3);
	let balance = f;
	for j in 0..2 { balance -= 1.0; if j == 1 { println!("{}", balance.abs()); } }
	let selected = if args.len() == 0 { f } else { () };
	[(-2.5).abs(), (-3).abs(), (-2.5).round(), f.abs(), i.abs(), selected.round(),
		measure(balance, f), measure(i, f), 1.0 / (-0.0).abs(), 1.0 / (-0.0).round(),
		std::f64::NAN.abs(), std::f64::NAN.round(), (2.5).round(),
		(2.0).powf(3.0), (3).cmp(1)]
}
RUNE
compare shapes 0 execution
for kind in wrong-type overflow; do
	case $kind in wrong-type) body='true.abs()' ;; overflow) body='i64::MIN.abs()' ;; esac
	printf 'pub fn main(_) { println!("before"); %s }\n' "$body" >"$entry"
	compare "$kind" 1 execution
done

# Use the same source layout for precise and ambiguous Tensor receivers.
tensor='let f=polars::read_csv(args[0],[("id","i64"),("a","f64"),("b","f64"),("c","f64")])?; let t=candle::Tensor::from_dense(f.to_dense(["a","b","c"],"f32")?)?;'
printf 'fn scalar(x) { x.round() }\npub fn main(args) { %s [t.abs()?.elem_count(), t.round()?.elem_count(), t.abs()?.sqrt()?.elem_count(), scalar(-2.5)] }\n' "$tensor" >"$entry"
compare tensor-and-scalar 0 execution "$data/features.csv"
printf 'pub fn main(args) { %s let x=if args.len()==1 { -2.5 } else { t }; x.abs() }\n' "$tensor" >"$entry"
compare mixed-receiver 0 OpaqueReturn "$data/features.csv"
printf 'pub fn main(args) { %s t.powf(2.0)?.elem_count() }\n' "$tensor" >"$entry"
compare tensor-powf 0 OpaqueReceiver "$data/features.csv"
printf 'struct User; impl User { fn abs(self) { 99 } } pub fn main(_) { (-2.5).abs() }\n' >"$entry"
compare script-shadow 0 Method
sha256sum -c --status "$out/artifacts.sha256"
printf 'PASS %s\n' "$out"
trap - EXIT
