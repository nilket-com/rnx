#!/usr/bin/env bash
# compare.sh INSTALLED_RNX NEW_RECEIPT_DIR CPU baseline|parity|score [SCORE_LIMIT]
set -euo pipefail
[[ $# == 4 || $# == 5 ]]
here=$(cd "$(dirname "$0")" && pwd -P)
runner=$(realpath "$1")
out=$(realpath -m "$2")
test -x "$runner"
mkdir "$out"
cd "$out"
trap 'rc=$?; if ((rc)); then echo "FAIL $rc" > RESULT; fi' EXIT
export LC_ALL=C RNX_CONFIG=
flags=(-O2 -fno-fast-math -fno-associative-math -ffp-contract=off)
(cd "$here" && sha256sum compare.sh driver.rs decay.rn.in deviation.rn.in reference.c METHOD.md) > method.sha256
sha256sum "$runner" > binary.sha256
{ gcc --version; rustc -Vv; uname -a; lscpu; echo "cpu=$3 flags=${flags[*]}"; cat "/sys/devices/system/cpu/cpu$3/cpufreq/scaling_governor"; } > host.txt
gcc "${flags[@]}" "$here/reference.c" -o reference
rustc --edition=2021 -O "$here/driver.rs" -o driver
taskset -c "$3" ./driver "$runner" "${@:4}" > timing.tsv
sha256sum reference driver ./*.rn > inputs.sha256
echo PASS > RESULT
