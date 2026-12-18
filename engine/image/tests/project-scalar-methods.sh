#!/bin/sh
# Usage: project-scalar-methods.sh BUILTIN_MANAGER EMPTY_OUTPUT_DIR MINILM_MODEL_DIR LEGACY_FILE_ORACLE
set -eu
manager=$(realpath -- "$1")
out=$(realpath -m -- "$2")
model=$(realpath -- "$3")
legacy_file_oracle=$(realpath -- "$4")
root=$(CDPATH= cd -- "$(dirname -- "$0")/../../.." && pwd)
mkdir -- "$out"
trap 'printf "FAIL %s\n" "$out" >&2' EXIT
mkdir -p "$out/project/src" "$out/images"
export RNX_PROJECT_CACHE="$out/cache" XDG_CACHE_HOME="$out/images"
export LC_ALL=C POLARS_MAX_THREADS=4 RAYON_NUM_THREADS=4 TOKENIZERS_PARALLELISM=false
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
effect=
needle=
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
		sha256sum "$app" "$manager" "$legacy_file_oracle" >"$out/artifacts.sha256"
	fi

	for native in off on; do
		legacy=$dir/legacy-$native
		code=0
		if [ -n "$effect" ]; then rm -f -- "$effect"; fi
		"$legacy_file_oracle" run --native="$native" "$entry" "$@" >"$legacy.out" 2>"$legacy.err" || code=$?
		test "$code" = "$expected"
		if [ -n "$effect" ]; then printf x | cmp - "$effect"; fi
		if [ "$label" = polars-unenrolled ]; then
			rm -- "$effect"
			code=0
			RNX_FILE_ROUTE_FD=9 "$app" run --native="$native" --engine=legacy "$entry" "$@" \
				>"$dir/removed-$native.out" 2>"$dir/removed-$native.err" \
				9>"$dir/removed-$native.route" || code=$?
			test "$code" = 1
			test ! -s "$dir/removed-$native.out"
			test ! -s "$dir/removed-$native.route"
			test ! -e "$effect"
			grep -Fq 'the file engine option --engine= was removed' "$dir/removed-$native.err"
		fi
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
					>"$dir/builtin-$native.out" 2>"$dir/builtin-$native.route" || code=$?
				test "$code" = "$expected"
				grep -Fxq "rnx: engine=execution native-requested=$native" "$dir/builtin-$native.route"
				sed '/^rnx: engine=execution native-requested=/d' "$dir/builtin-$native.route" >"$dir/builtin-$native.err"
				cmp "$legacy.out" "$dir/builtin-$native.out"
				cmp "$legacy.err" "$dir/builtin-$native.err"
				;;
		esac
		for via in manager direct; do
			record=$dir/$via-$native
			code=0
			if [ -n "$effect" ]; then rm -f -- "$effect"; fi
			if [ "$via" = manager ]; then
				RNX_FILE_ROUTE_FD=9 "$manager" project run --verify --manifest "$manifest" --native="$native" -- "$@" \
					>"$record.out" 2>"$record.err" 9>"$record.route" || code=$?
			else
				RNX_FILE_ROUTE_FD=9 "$app" run --native="$native" "$entry" "$@" \
					>"$record.out" 2>"$record.err" 9>"$record.route" || code=$?
			fi
			if [ "$reason" = execution ]; then
				test "$code" = "$expected"
				cmp "$legacy.out" "$record.out"
				cmp "$legacy.err" "$record.err"
				jq -es 'length == 1 and .[0].route == "execution"' "$record.route" >/dev/null
				if [ -n "$effect" ]; then printf x | cmp - "$effect"; fi
			else
				test "$code" = 1
				test ! -s "$record.out"
				if [ -n "$effect" ]; then test ! -e "$effect"; fi
				grep -F 'compile error' "$record.err" | grep -Fq "$reason"
				if [ -n "$needle" ]; then grep -Fq "$needle" "$record.err"; fi
				jq -es --arg category "$reason" '
					length == 1 and .[0].route == "compile_refusal" and .[0].category == $category
					and (.[0].reason | type == "string" and length > 0)
					and (if $category == "Import" then .[0].location == null
						else .[0].location | .source == 0 and (.revision | type == "number") and .end > .start end)
				' "$record.route" >/dev/null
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
cat >"$entry" <<'RUNE'
pub fn main(args) {
	let frame = polars::read_csv(args[0], [("id","i64"),("a","f64"),("b","f64"),("c","f64")])?;
	let input = candle::Tensor::from_dense(frame.to_dense(["a","b","c"], "f32")?)?;
	let model = candle::Mlp::load(args[1])?;
	model.forward(input)?.elem_count()
}
RUNE
compare model-prefix 0 execution "$data/features.csv" "$data/mlp.safetensors"
cat >"$entry" <<'RUNE'
pub fn main(args) {
	let frame = polars::read_csv(args[0], [("id","i64"),("a","f64"),("b","f64"),("c","f64")])?;
	let input = candle::Tensor::from_dense(frame.to_dense(["a","b","c"], "f32")?)?;
	let model = candle::Mlp::load(args[1])?;
	let values = model.forward(input)?;
	let dense = values.to_dense(["score"])?;
	let scored = frame.with_dense(dense)?;
	[scored.width(), values.elem_count()]
}
RUNE
compare model-shape 0 execution "$data/features.csv" "$data/mlp.safetensors"
cat >"$entry" <<'RUNE'
pub fn main(args) {
	println!("before");
	let initial = polars::SortMultipleOptions::new();
	let descending = initial.with_order_descending(args[0] == "down");
	descending.with_order_descending(false).with_order_descending(true);
	initial.with_order_descending(false);
	println!("after");
	Ok(())
}
RUNE
compare sort-options 0 execution down
{
	printf '%s\n' 'mod inner {'
	sed 's/^pub fn main(/pub fn work(/' "$entry"
	printf '%s\n' '}' 'pub use inner::work as main;'
} >"$out/alias-checked.rn"
cp "$out/alias-checked.rn" "$entry"
compare alias-checked 0 execution down
cat >"$out/project/src/dep.rn" <<'RUNE'
pub fn value() { [325, 1.25, true] }
pub fn fail(message) { panic!("{}", message); }
RUNE
effect=$out/effect
cat >"$entry" <<'RUNE'
mod dep;
pub fn main(args) {
	fs::append(args[0], "x")?;
	println!("module-start");
	[dep::value(), args[1], args[2], env::args()[1], env::args()[2]]
}
RUNE
compare module-args 0 execution "$effect" "two words" ""
cat >"$entry" <<'RUNE'
mod dep;
pub fn main(args) {
	fs::append(args[0], "x")?;
	println!("terminal-start");
	dep::fail(args[1])
}
RUNE
compare module-terminal 1 execution "$effect" intentional-runtime-failure
rm -- "$out/project/src/dep.rn"
effect=
for case in model sales search; do
	case $case in
		model) cp "$root/demos/candle/model.rn" "$entry"; needle='scored.sort('; set -- "$data" ;;
		sales) cp "$root/demos/polars/sales.rn" "$entry"; needle='sales.lazy('; set -- "$data/sales.csv" ;;
		search) cp "$root/demos/candle/search.rn" "$entry"; needle='articles.strings('; set -- "$data" "$model" ;;
	esac
	compare "$case" 0 OpaqueReceiver "$@"
done
effect=$out/effect
for case in polars-unenrolled candle-unenrolled unregistered; do
	case $case in
		polars-unenrolled) call='polars::version()'; needle='polars::version('; reason=Native; code=0 ;;
		candle-unenrolled) call='candle::Tensor::ones([2,2], "f32")?.to_vec2()'; needle='candle::Tensor::ones('; reason=Native; code=0 ;;
		unregistered) call='let d = polars::read_csv(args[1], [("id","i64")])?; d.no_such_0420_method()'; needle='d.no_such_0420_method('; reason=OpaqueReceiver; code=1 ;;
	esac
	printf 'pub fn main(args) { fs::append(args[0], "x")?; println!("effect"); %s }\n' "$call" >"$entry"
	compare "$case" "$code" "$reason" "$effect" "$data/features.csv"
done
effect=
needle=$entry
printf '%s\n' 'mod inner { pub fn work(_) { 7 } } pub use inner::work as main;' >"$entry"
compare alias-entry 0 execution
# A generated project without the reviewed adapter pair retains its routes.
mkdir -p "$out/retained/src"
retained_manifest=$out/retained/rnx.toml
sed '/^\[native.candle\]/,$d' "$manifest" >"$retained_manifest"
cp "$root/Cargo.lock" "$out/retained/rnx.Cargo.lock"
cp "$entry" "$out/retained/src/main.rn"
"$manager" project lock --manifest "$retained_manifest" --offline >"$out/retained-lock.log" 2>&1
"$manager" project build --manifest "$retained_manifest" --offline >"$out/retained-build.log" 2>&1
retained_key=$(jq -er '"\(.assembly_key)/artifacts/\(.executable_blake3)"' "$out/retained/.rnx/receipt.json")
retained=$out/cache/entries/$retained_key
for native in off on; do
	RNX_FILE_ROUTE_FD=9 "$manager" project run --verify --manifest "$retained_manifest" --native="$native" \
		>"$out/retained-$native.out" 9>"$out/retained-$native.route"
	printf '7\n' | cmp - "$out/retained-$native.out"
	jq -es 'length == 1 and .[0].route == "execution"' \
		"$out/retained-$native.route" >/dev/null
done
printf '%s\n' 'mod inner { pub fn work(_) { let value = async || 7; let saved = value; 7 } } pub use inner::work as main;' \
	>"$out/retained/src/main.rn"
"$manager" project lock --manifest "$retained_manifest" --offline >"$out/retained-refusal-lock.log" 2>&1
"$manager" project build --manifest "$retained_manifest" --offline >"$out/retained-refusal-build.log" 2>&1
for native in off on; do
	RNX_FILE_ROUTE_FD=9 "$manager" project run --verify --manifest "$retained_manifest" --native="$native" \
		>"$out/retained-refusal-$native.out" 9>"$out/retained-refusal-$native.route"
	printf '7\n' | cmp - "$out/retained-refusal-$native.out"
	jq -es 'length == 1 and .[0].route == "legacy_refusal" and .[0].category == "CallClosure"' \
		"$out/retained-refusal-$native.route" >/dev/null
done
sh "$root/engine/image/tests/project-continuation.sh" "$app" "$retained" "$legacy_file_oracle" >"$out/continuation.log" 2>&1
sha256sum -c --status "$out/artifacts.sha256"
printf 'PASS %s\n' "$out"
trap - EXIT
