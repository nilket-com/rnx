#!/bin/sh
# Run on the frozen image pair. Both providers use the image-controls feature.
# Arguments: stock runner, ordinary and extended launchers, demo data, stock installer oracle,
# optionally the observer launcher, startup-linked image and legacy file oracle.
set -eu
stock=$(realpath -- "$1")
plain=$(realpath -- "$2")
extended=$(realpath -- "$3")
data=$(realpath -- "$4")
oracle=$(realpath -- "${5:?expected stock_file_inventory binary}")
here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
. "$here/parity-case.sh"
counters=$here/file-effect-counters.sh
scratch_dir=$(mktemp -d)
trap 'rm -rf -- "$scratch_dir"' EXIT
if [ "$#" -lt 8 ]; then
	root=$(realpath "$here/../../..")
	build=$(realpath -m "${CARGO_TARGET_DIR:-$root/target}")
fi
if [ "$#" -ge 8 ]; then
	legacy_file_oracle=$(realpath -- "$8")
else
	cargo build --manifest-path "$root/demos/candle/Cargo.toml" --target-dir "$build" --locked --offline \
		--release --example legacy_file_oracle_candle_polars --features image-controls,legacy-file-oracle
	legacy_file_oracle=$build/release/examples/legacy_file_oracle_candle_polars
fi
if [ "$#" -ge 6 ]; then
	observer=$(realpath -- "$6")
else
	cargo build --manifest-path "$root/Cargo.toml" --target-dir "$build" --locked --offline \
		--release -p rnx-engine-image --example engine_image --features image-controls
	cargo build --manifest-path "$root/demos/candle/Cargo.toml" --target-dir "$build" --locked --offline \
		--release --example file_provider --features image-controls
	"$here/../build-adapter-launcher.sh" "$build/release/examples/libengine_image.so" \
		"$build/release/examples/libfile_provider.a" "$scratch_dir/observer" "$oracle" --observe
	observer=$scratch_dir/observer/rnx
fi
for input in "$stock" "$plain" "$extended" "$observer" "$oracle" "$legacy_file_oracle"; do test -x "$input"; done
for tool in awk cat cc cmp comm cp cut diff env grep head mkdir mktemp realpath rm sed sha256sum sort tail wc; do
	command -v "$tool" >/dev/null
done
# Record the archive, launcher and DSO identities on both measured paths.
for launcher in "$plain" "$extended" "$observer"; do
	receipt="$(dirname "$launcher")/artifacts.sha256"
	test "$(wc -l < "$receipt")" -eq 5
	for entry in "4:$launcher" "5:$(dirname "$launcher")/libengine_image.so"; do
		expected=$(awk -v n="${entry%%:*}" 'NR==n { print $1 }' "$receipt")
		test "$(sha256sum <"${entry#*:}" | cut -d' ' -f1)" = "$expected"
	done
	cat "$receipt"
done
unset POLARS_PANIC_ON_ERR POLARS_BACKTRACE_IN_ERR RNX_TEST_ADAPTER_CELLS
# Compare the installed stock surface to the table submitted by the launcher.
# The mutants alter actual registration or table cardinality before enumeration.
export LC_ALL=C
"$oracle" --inventory >"$scratch_dir/stock-inventory"
"$plain" inventory >"$scratch_dir/provider-inventory"
sort "$scratch_dir/stock-inventory" >"$scratch_dir/stock-rows"
sort "$scratch_dir/provider-inventory" >"$scratch_dir/provider-rows"
compare_rows() { diff -u "$1" "$2"; }
expect_difference() {
	code=0
	compare_rows "$1" "$2" >"$scratch_dir/inventory-diff" || code=$?
	test "$code" -eq 1
}
compare_rows "$scratch_dir/stock-rows" "$scratch_dir/provider-rows"
parity_case inventory
"$oracle" --inventory-extra-stock >"$scratch_dir/extra"
sort "$scratch_dir/extra" >"$scratch_dir/extra-rows"
expect_difference "$scratch_dir/extra-rows" "$scratch_dir/provider-rows"
test "$(comm -23 "$scratch_dir/extra-rows" "$scratch_dir/provider-rows" | cut -f1)" = "polars::planted_inventory_extra"
parity_case inventory-extra-stock
"$plain" inventory-missing >"$scratch_dir/missing-table"
sort "$scratch_dir/missing-table" >"$scratch_dir/missing-rows"
expect_difference "$scratch_dir/stock-rows" "$scratch_dir/missing-rows"
test "$(comm -23 "$scratch_dir/stock-rows" "$scratch_dir/missing-rows" | wc -l)" -eq 1
parity_case inventory-missing-provider
"$extended" inventory >"$scratch_dir/extended-inventory"
sort "$scratch_dir/extended-inventory" >"$scratch_dir/extended-rows"
expect_difference "$scratch_dir/stock-rows" "$scratch_dir/extended-rows"
test "$(comm -13 "$scratch_dir/stock-rows" "$scratch_dir/extended-rows" | cut -f1)" = "candle::Tensor::fixture_copy"
parity_case inventory-extended-provider
frame='let f=polars::read_csv(`${args[0]}/features.csv`,[("id","i64"),("a","f64"),("b","f64"),("c","f64")])?;'
dense="$frame"'let d=f.to_dense(["a","b","c"],"f32")?;'
tensor="$dense"'let x=candle::Tensor::from_dense(d)?;'
model='let m=candle::Mlp::load(`${args[0]}/mlp.safetensors`)?;'
script() { printf 'pub fn main(args){%s}\n' "$1" >"$scratch_dir/main.rn"; }
compare() {
	script "$2"
	"$stock" run --debug-engine "$scratch_dir/main.rn" "$data" >"$scratch_dir/want" 2>"$scratch_dir/route"
	grep -Fxq 'rnx: engine=execution native-requested=on' "$scratch_dir/route"
	"$plain" checked "$scratch_dir/main.rn" "$data" >"$scratch_dir/got" 2>"$scratch_dir/err"
	test ! -s "$scratch_dir/err"
	cmp "$scratch_dir/want" "$scratch_dir/got"
	parity_case "$1" 0 0 "$scratch_dir/got" "$scratch_dir/err"
}
# The direct file runner can handle calls outside the installed ABI.
# Check its actual selection and both streams against the legacy runner
# before checking the provider's refusal and zero effects independently.
direct() {
	for mode in off on; do
		old=0
		"$legacy_file_oracle" run --native="$mode" "$scratch_dir/main.rn" "$data" >"$scratch_dir/want" 2>"$scratch_dir/legacy.err" || old=$?
		test "$old" = "$2"
		code=0
		"$stock" run --native="$mode" --debug-engine "$scratch_dir/main.rn" "$data" >"$scratch_dir/got" 2>"$scratch_dir/route" || code=$?
		test "$code" = "$old"
		test "$(grep -c '^rnx: engine=' "$scratch_dir/route")" = 1
		grep -Fxq "rnx: engine=execution native-requested=$mode" "$scratch_dir/route"
		sed '/^rnx: engine=/d' "$scratch_dir/route" >"$scratch_dir/err"
		cmp "$scratch_dir/want" "$scratch_dir/got"
		cmp "$scratch_dir/legacy.err" "$scratch_dir/err"
		parity_case "direct-$1-$mode" "$old" "$code" "$scratch_dir/got" "$scratch_dir/err"
	done
}
declines() {
	code=0
	"$oracle" "$scratch_dir/main.rn" >"$scratch_dir/want-refusal"
	"$plain" checked-refusal "$scratch_dir/main.rn" "$data" >"$scratch_dir/got" 2>"$scratch_dir/err" || code=$?
	test "$code" -eq 2
	test ! -s "$scratch_dir/got"
	grep -Fq "refused: $2 " "$scratch_dir/want-refusal"
	cmp "$scratch_dir/want-refusal" "$scratch_dir/err"
	"$counters" checked-refusal "$observer" "$scratch_dir/main.rn" "$data"
	parity_case "$1" 0 2 "$scratch_dir/got" "$scratch_dir/err"
}
script "${frame}f.width()"
"$counters" checked "$observer" "$scratch_dir/main.rn" "$data"
parity_case observer-width
compare frame-width "${frame}f.width()"
compare frame-display "${frame}format!(\"{f}\")"
for op in shape names dtype; do compare "dense-$op" "${dense}d.$op()"; done
compare dense-display "${dense}format!(\"{d}\")"
for op in rank elem_count; do compare "tensor-$op" "${tensor}x.$op()"; done
compare tensor-display "${tensor}format!(\"{x}\")"
compare model-dims "${model}m.dims()"
for op in exp log sqrt sqr abs neg recip tanh relu gelu gelu_erf silu sin cos floor ceil round sign erf; do
	compare "unary-$op" "${tensor}x.$op()?.rank()"
done
compare forward "${tensor}${model}m.forward(x)?.elem_count()"
RNX_TEST_ADAPTER_CELLS="$scratch_dir/scores" "$plain" checked "$scratch_dir/main.rn" "$data" >"$scratch_dir/got"
test "$(cat "$scratch_dir/got")" = 64
# Final row contains the 64 f32 bit patterns from the model/CSV reference.
tail -n 1 "$scratch_dir/scores" >"$scratch_dir/row"
test "$(sha256sum <"$scratch_dir/row" | cut -d' ' -f1)" = 5fd7e752a02335992226985b3c25d23d43a89d7ed43672f3f6fc58923ccedd86
parity_case forward-cells
script "${tensor}x.fixture_copy()?.rank()"
direct ordinary-copy 1
declines ordinary-copy OpaqueReceiver
RNX_TEST_ADAPTER_CELLS="$scratch_dir/copy" "$extended" checked "$scratch_dir/main.rn" "$data" >"$scratch_dir/got"
test "$(cat "$scratch_dir/got")" = 2
test "$(wc -l <"$scratch_dir/copy")" -eq 2
head -n 1 "$scratch_dir/copy" >"$scratch_dir/before"
tail -n 1 "$scratch_dir/copy" >"$scratch_dir/after"
cmp "$scratch_dir/before" "$scratch_dir/after"
parity_case extended-copy
script "${model}let (i,h,o)=m.dims();o"
"$plain" checked "$scratch_dir/main.rn" "$data" >"$scratch_dir/dims"
test "$(cat "$scratch_dir/dims")" = 1
"$extended" checked "$scratch_dir/main.rn" "$data" >"$scratch_dir/dims"
test "$(cat "$scratch_dir/dims")" = 2
parity_case model-provider-variants
script "${frame}f.height()?"
direct height 0
declines height OpaqueOperation
script 'polars::DataFrame::empty().width()'
direct empty-frame 0
declines empty-frame OpaqueEntry
script "${frame}f.width()"
(export POLARS_PANIC_ON_ERR=1; declines panic-mode OpaqueEntry)
script 'polars::version()'
direct version 0
declines version Native
# Compare the returned option through its value. The raw object markers
# differ by the leading root separator, so they cannot prove parity.
script 'polars::SortMultipleOptions::default_().maintain_order()'
direct sort-options 0
script 'polars::SortMultipleOptions::default_()'
declines sort-options Native
script 'polars::not_a_registered_operation_0320()'
declines unregistered FrontendDiagnostic
cp "$data/../candle/model.rn" "$scratch_dir/main.rn"
declines model-refusal OpaqueReceiver
# Both oracles must now reach the sort on line 11 of the shipped model.
span=$(sed -n 's/.* bytes=\([0-9]*\)\.\.\([0-9]*\)$/\1 \2/p' "$scratch_dir/want-refusal")
test -n "$span"
awk -v span="$span" 'BEGIN { split(span,b," ") }
	NR==11 { p=index($0,"scored.sort("); if (p && n+p-1==b[1] && substr($0,b[2]-n,2)=="?;") ok=1 }
	{ n+=length($0)+1 } END { exit !ok }' "$scratch_dir/main.rn"
for body in 'candle::Mlp::load(args[0])?.dims()' 'polars::read_csv(args[0],[("id","bad")])?.width()'; do
	script "$body"
	reference_status=0; actual_status=0
	# The diagnostics report the operand path. Give both runners the same
	# logical name inside the private directory.
	(cd "$scratch_dir" && "$stock" run main.rn missing) >"$scratch_dir/want" 2>"$scratch_dir/stock-error" || reference_status=$?
	(cd "$scratch_dir" && "$plain" checked main.rn missing) >"$scratch_dir/got" 2>"$scratch_dir/err" || actual_status=$?
	case $body in candle*) case_id=missing-model ;; *) case_id=bad-schema ;; esac
	compare_host_error "$case_id" "$reference_status" "$actual_status" "$scratch_dir"
done
mkdir "$scratch_dir/file-product"
cp "$(dirname "$plain")/libengine_image.so" "$scratch_dir/file-product/"
archive=$(sed -n '3s/^[^ ]*  //p' "$(dirname "$plain")/artifacts.sha256")
sh "$here/../../launcher/link.sh" "$scratch_dir/file-product" "$archive" "$scratch_dir/file-product"
product_hash=$(sha256sum <"$scratch_dir/file-product/rnx")
printf 'PRODUCT\t%s\n' "${product_hash%% *}"
sh "$here/tensor-export.sh" "$scratch_dir/file-product/rnx" "$data" "$scratch_dir" "$legacy_file_oracle"
sh "$here/frame-append.sh" "$stock" "$scratch_dir/file-product/rnx" "$data" "$scratch_dir" "$legacy_file_oracle"
sh "$here/sort-options.sh" "$stock" "$scratch_dir/file-product/rnx" "$scratch_dir" "$legacy_file_oracle"
if [ "$#" -ge 7 ]; then
	sh "$here/paired-file-refusal.sh" "$stock" "$7" "$archive" "$data" "$scratch_dir" "$legacy_file_oracle"
fi
