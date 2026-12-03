#!/usr/bin/env bash
# Usage: compare.sh INSTALLED_RNX MATCHING_SOURCE_TREE NEW_RECEIPT_DIRECTORY CPU [on|off] [short|baseline|parity|score|array|pack|unpack]
set -euo pipefail
[[ $# -ge 4 && $# -le 6 ]]
here=$(cd "$(dirname "$0")" && pwd -P)
runner=$(realpath "$1")
tree=$(realpath "$2")
out=$(realpath -m "$3")
cpu=$4
mkdir "$out"
cd "$out"
trap 'rc=$?; if (( rc )); then echo "FAIL $rc" > RESULT; fi' EXIT
export LC_ALL=C RNX_CONFIG=
sha256sum "$runner" > binary.sha256
(cd "$here" && sha256sum compare.sh length.rs compare.rs vector.rn.in conversion.rn.in sum.c vec_bytes.rs METHOD.md) > method.sha256
git -C "$tree" rev-parse HEAD > source.commit
flags=(-O2 -fno-fast-math -fno-associative-math -ffp-contract=off)
{ gcc --version; rustc -Vv; uname -a; lscpu; echo "cpu=$cpu gcc_flags=${flags[*]}"; cat "/sys/devices/system/cpu/cpu$cpu/cpufreq/scaling_governor"; } > host.txt
for pair in i64:1 f64:2 bool:3; do
    gcc "${flags[@]}" "-DKIND=${pair#*:}" "$here/sum.c" -o "c-${pair%:*}"
done
rustc --edition=2021 -O "$here/compare.rs" -o compare
cargo build --manifest-path "$tree/Cargo.toml" --locked -p rune --no-default-features --features execution --message-format=json > cargo.jsonl
lib=$(jq -r 'select(.reason=="compiler-artifact" and .target.name=="rune") | .filenames[] | select(endswith(".rlib"))' cargo.jsonl)
test -f "$lib"
rustc --edition=2021 "$here/vec_bytes.rs" --extern "rune=$lib" -L "dependency=$(dirname "$lib")/deps" -o vec-bytes
./vec-bytes > memory.tsv
taskset -c "$cpu" ./compare "$runner" "${5:-off}" "${6:-short}" > timings.tsv
sha256sum ./*.rn ./c-i64 ./c-f64 ./c-bool ./compare ./vec-bytes > inputs.sha256
echo PASS > RESULT
