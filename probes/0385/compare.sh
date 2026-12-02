#!/usr/bin/env bash
# Run on a quiet host: compare.sh /absolute/installed/rnx /new/receipt/dir 2
set -euo pipefail
if [[ $# -ne 3 ]]; then
    echo "usage: $0 INSTALLED_RNX NEW_RECEIPT_DIRECTORY CPU" >&2
    exit 2
fi
here=$(cd "$(dirname "$0")" && pwd -P)
runner=$(realpath "$1")
out=$(realpath -m "$2")
cpu=$3
export LC_ALL=C RNX_CONFIG=
test -x "$runner"
mkdir "$out"
trap 'rc=$?; if (( rc )); then printf "{\"status\":\"FAIL\",\"exit\":%d}\n" "$rc" > "$out/RESULT.json"; fi' EXIT
cd "$out"
steps=(2000000 10000000 40000000 200000000)
flags=(-O2 -fno-fast-math -fno-associative-math -ffp-contract=off)
{
    gcc --version
    rustc -V
    uname -a
    printf 'runner=%s\ncpu=%s\ngcc_flags=%s\n' "$runner" "$cpu" "${flags[*]}"
    lscpu
    if [[ -r /sys/devices/system/cpu/cpu$cpu/cpufreq/scaling_governor ]]; then
        cat "/sys/devices/system/cpu/cpu$cpu/cpufreq/scaling_governor"
    fi
} > host.txt
sha256sum "$runner" > binary.sha256
(cd "$here" && sha256sum scalar.rn scalar.c compare.sh compare.rs) > harness.sha256
for n in "${steps[@]}"; do
    sed "s/200000000/$n/" "$here/scalar.rn" > "loop-$n.rn"
    sed "s/200000000/$n/" "$here/scalar.c" > "loop-$n.c"
    gcc "${flags[@]}" "loop-$n.c" -o "c-$n"
done
sha256sum loop-*.{rn,c} c-* > inputs.sha256
rustc --edition=2021 -O "$here/compare.rs" -o driver
taskset -c "$cpu" ./driver "$runner" "${steps[@]}" > RESULT.tmp.json
mv RESULT.tmp.json RESULT.json
