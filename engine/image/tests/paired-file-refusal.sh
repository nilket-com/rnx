#!/bin/sh
# Keep the standalone oracle and exercise the installed project CLI as well.
set -eu
stock=$1 image=$2 archive=$3 data=$4 scratch_dir=$5
legacy_file_oracle=$6
here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
. "$here/parity-case.sh"
pair=$scratch_dir/paired
mkdir "$pair"
cp "$image" "$pair/engine"
sh "$here/../../launcher/installed/link.sh" "$pair/engine" "$pair/helper" "$archive"
hash=$(sha256sum <"$pair/helper")
printf 'PAIRED\t%s\n' "${hash%% *}"
entry=$pair/main.rn
sed 's/let dir =/println!("model-start"); let dir =/' "$data/../candle/model.rn" >"$entry"
for mode in off on; do
	(cd "$pair" && "$legacy_file_oracle" run --native="$mode" main.rn "$data") >"$pair/legacy.out" 2>"$pair/legacy.err"
	test "$(grep -Fxc model-start "$pair/legacy.out")" = 1
	code=0
	RNX_FILE_ROUTE_FD=8 bash -c '
		pair=$1 stock=$2
		shift 2
		cd "$pair" || exit
		exec "$pair/helper" 10,11,-1,12 "$@" 9<"$pair/engine" 10<"$pair" 11<"$pair/helper" 12<"$stock"
	' paired "$pair" "$stock" run --native="$mode" main.rn "$data" \
		>"$pair/auto.out" 2>"$pair/auto.err" 8>"$pair/route" || code=$?
	test "$code" = 1
	test ! -s "$pair/auto.out"
	grep -F 'compile error' "$pair/auto.err" | grep -Fq 'scored.sort('
	jq -es 'length == 1 and .[0].route == "compile_refusal" and .[0].category == "OpaqueReceiver"
		and (.[0].location | .source == 0 and .end > .start)' "$pair/route" >/dev/null
	parity_case "paired-model-refusal-$mode" 0 1 "$pair/auto.out" "$pair/auto.err"
done
