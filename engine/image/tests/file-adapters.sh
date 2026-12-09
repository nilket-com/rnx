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
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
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
		"$build/release/examples/libfile_provider.a" "$tmp/observer" "$oracle" --observe
	observer=$tmp/observer/rnx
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
"$oracle" --inventory >"$tmp/stock-inventory"
"$plain" inventory >"$tmp/provider-inventory"
sort "$tmp/stock-inventory" >"$tmp/stock-rows"
sort "$tmp/provider-inventory" >"$tmp/provider-rows"
compare_rows() { diff -u "$1" "$2"; }
expect_difference() {
	code=0
	compare_rows "$1" "$2" >"$tmp/inventory-diff" || code=$?
	test "$code" -eq 1
}
compare_rows "$tmp/stock-rows" "$tmp/provider-rows"
parity_case inventory
"$oracle" --inventory-extra-stock >"$tmp/extra"
sort "$tmp/extra" >"$tmp/extra-rows"
expect_difference "$tmp/extra-rows" "$tmp/provider-rows"
test "$(comm -23 "$tmp/extra-rows" "$tmp/provider-rows" | cut -f1)" = "polars::planted_inventory_extra"
parity_case inventory-extra-stock
"$plain" inventory-missing >"$tmp/missing-table"
sort "$tmp/missing-table" >"$tmp/missing-rows"
expect_difference "$tmp/stock-rows" "$tmp/missing-rows"
test "$(comm -23 "$tmp/stock-rows" "$tmp/missing-rows" | wc -l)" -eq 1
parity_case inventory-missing-provider
"$extended" inventory >"$tmp/extended-inventory"
sort "$tmp/extended-inventory" >"$tmp/extended-rows"
expect_difference "$tmp/stock-rows" "$tmp/extended-rows"
test "$(comm -13 "$tmp/stock-rows" "$tmp/extended-rows" | cut -f1)" = "candle::Tensor::fixture_copy"
parity_case inventory-extended-provider
frame='let f=polars::read_csv(`${args[0]}/features.csv`,[("id","i64"),("a","f64"),("b","f64"),("c","f64")])?;'
dense="$frame"'let d=f.to_dense(["a","b","c"],"f32")?;'
tensor="$dense"'let x=candle::Tensor::from_dense(d)?;'
model='let m=candle::Mlp::load(`${args[0]}/mlp.safetensors`)?;'
script() { printf 'pub fn main(args){%s}\n' "$1" >"$tmp/main.rn"; }
compare() {
	script "$2"
	"$stock" run --debug-engine "$tmp/main.rn" "$data" >"$tmp/want" 2>"$tmp/route"
	grep -Fxq 'rnx: engine=execution native-requested=on' "$tmp/route"
	"$plain" checked "$tmp/main.rn" "$data" >"$tmp/got" 2>"$tmp/err"
	test ! -s "$tmp/err"
	cmp "$tmp/want" "$tmp/got"
	parity_case "$1" 0 0 "$tmp/got" "$tmp/err"
}
declines() {
	code=0
	"$oracle" "$tmp/main.rn" >"$tmp/want-refusal"
	"$plain" checked-refusal "$tmp/main.rn" "$data" >"$tmp/got" 2>"$tmp/err" || code=$?
	test "$code" -eq 2
	test ! -s "$tmp/got"
	grep -Fq "refused: $2 " "$tmp/want-refusal"
	cmp "$tmp/want-refusal" "$tmp/err"
	"$counters" checked-refusal "$observer" "$tmp/main.rn" "$data"
	parity_case "$1" 0 2 "$tmp/got" "$tmp/err"
}
script "${frame}f.width()"
"$counters" checked "$observer" "$tmp/main.rn" "$data"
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
RNX_TEST_ADAPTER_CELLS="$tmp/scores" "$plain" checked "$tmp/main.rn" "$data" >"$tmp/got"
test "$(cat "$tmp/got")" = 64
# Final row contains the 64 f32 bit patterns from the model/CSV reference.
tail -n 1 "$tmp/scores" >"$tmp/row"
test "$(sha256sum <"$tmp/row" | cut -d' ' -f1)" = 5fd7e752a02335992226985b3c25d23d43a89d7ed43672f3f6fc58923ccedd86
parity_case forward-cells
script "${tensor}x.fixture_copy()?.rank()"
declines ordinary-copy OpaqueReceiver
RNX_TEST_ADAPTER_CELLS="$tmp/copy" "$extended" checked "$tmp/main.rn" "$data" >"$tmp/got"
test "$(cat "$tmp/got")" = 2
test "$(wc -l <"$tmp/copy")" -eq 2
head -n 1 "$tmp/copy" >"$tmp/before"
tail -n 1 "$tmp/copy" >"$tmp/after"
cmp "$tmp/before" "$tmp/after"
parity_case extended-copy
script "${model}let (i,h,o)=m.dims();o"
"$plain" checked "$tmp/main.rn" "$data" >"$tmp/dims"
test "$(cat "$tmp/dims")" = 1
"$extended" checked "$tmp/main.rn" "$data" >"$tmp/dims"
test "$(cat "$tmp/dims")" = 2
parity_case model-provider-variants
script "${frame}f.height()?"
declines height OpaqueOperation
script 'polars::DataFrame::empty().width()'
declines empty-frame OpaqueEntry
script "${frame}f.width()"
(export POLARS_PANIC_ON_ERR=1; declines panic-mode OpaqueEntry)
script 'polars::version()'
declines version Native
script 'polars::SortMultipleOptions::default_()'
declines sort-options Native
script 'polars::not_a_registered_operation_0320()'
declines unregistered FrontendDiagnostic
cp "$data/../candle/model.rn" "$tmp/main.rn"
declines model-refusal OpaqueReceiver
# Both oracles must now reach the sort on line 11 of the shipped model.
span=$(sed -n 's/.* bytes=\([0-9]*\)\.\.\([0-9]*\)$/\1 \2/p' "$tmp/want-refusal")
test -n "$span"
awk -v span="$span" 'BEGIN { split(span,b," ") }
	NR==11 { p=index($0,"scored.sort("); if (p && n+p-1==b[1] && substr($0,b[2]-n,2)=="?;") ok=1 }
	{ n+=length($0)+1 } END { exit !ok }' "$tmp/main.rn"
for body in 'candle::Mlp::load(args[0])?.dims()' 'polars::read_csv(args[0],[("id","bad")])?.width()'; do
	script "$body"
	old=0; new=0
	# The diagnostics report the operand path. Give both runners the same
	# logical name inside the private directory.
	(cd "$tmp" && "$stock" run main.rn missing) >"$tmp/want" 2>"$tmp/stock-error" || old=$?
	(cd "$tmp" && "$plain" checked main.rn missing) >"$tmp/got" 2>"$tmp/err" || new=$?
	case $body in candle*) case_id=missing-model ;; *) case_id=bad-schema ;; esac
	compare_host_error "$case_id" "$old" "$new" "$tmp"
done
mkdir "$tmp/file-product"
cp "$(dirname "$plain")/libengine_image.so" "$tmp/file-product/"
archive=$(sed -n '3s/^[^ ]*  //p' "$(dirname "$plain")/artifacts.sha256")
sh "$here/../../launcher/link.sh" "$tmp/file-product" "$archive" "$tmp/file-product"
product_hash=$(sha256sum <"$tmp/file-product/rnx")
printf 'PRODUCT\t%s\n' "${product_hash%% *}"
sh "$here/tensor-export.sh" "$tmp/file-product/rnx" "$data" "$tmp" "$legacy_file_oracle"
sh "$here/frame-append.sh" "$stock" "$tmp/file-product/rnx" "$data" "$tmp" "$legacy_file_oracle"
sh "$here/sort-options.sh" "$stock" "$tmp/file-product/rnx" "$tmp" "$legacy_file_oracle"
if [ "$#" -ge 7 ]; then
	sh "$here/paired-file-refusal.sh" "$stock" "$7" "$archive" "$data" "$tmp" "$legacy_file_oracle"
fi
