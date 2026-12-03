#!/usr/bin/env bash
# length.sh RUNNER SOURCE_TREE NEW_RECEIPT CPU sources|baseline|score [BASE_RECEIPT]
set -euo pipefail
[[ $# == 5 && ( $5 == sources || $5 == baseline ) || $# == 6 && $5 == score ]]
here=$(cd "$(dirname "$0")" && pwd -P)
runner=$(realpath "$1")
tree=$(realpath "$2")
out=$(realpath -m "$3")
cpu=$4
mode=$5
base=-
if [[ $mode == score ]]; then
    base=$(realpath "$6")
    [[ $(cat "$base/RESULT") == PASS && $(cat "$base/mode") == baseline ]]
fi
mkdir "$out"
cd "$out"
trap 'rc=$?; if ((rc)); then echo "FAIL $rc" > RESULT; fi' EXIT
export LC_ALL=C RNX_CONFIG=
printf '%s\n' "$mode" > mode
sha256sum "$runner" > binary.sha256
git -C "$tree" rev-parse HEAD > source.commit
(cd "$here" && sha256sum length.sh length.rs compare.rs vector.rn.in sum.rn.in negated-sum.rn.in sum.c METHOD.md) > method.sha256
if [[ $mode == score ]]; then cmp "$base/method.sha256" method.sha256; fi
flags=(-O2 -fno-fast-math -fno-associative-math -ffp-contract=off)
{ hostname; uname -a; lscpu; gcc --version; rustc -Vv; echo "cpu=$cpu gcc_flags=${flags[*]}"; cat "/sys/devices/system/cpu/cpu$cpu/cpufreq/scaling_governor"; } > host.txt
rustc --edition=2021 -O "$here/compare.rs" -o compare
for row in vec-f64 vec-i64 packed-neg-f64 packed-f64; do
    mkdir "$row"
    (
        cd "$row"
        ../compare length "$runner" "$row" sources -
        sha256sum ./*.rn > inputs.sha256
        if [[ $mode == sources ]]; then exit 0; fi
        if [[ $mode == score ]]; then cmp "$base/$row/inputs.sha256" inputs.sha256; fi
        kind=f64
        opts=(-DKIND=2)
        if [[ $row == vec-i64 ]]; then kind=i64; opts=(-DKIND=1); fi
        if [[ $row == packed-neg-f64 ]]; then opts+=(-DNEGATED_SUM); fi
        gcc "${flags[@]}" "${opts[@]}" "$here/sum.c" -o "c-$kind"
        taskset -c "$cpu" ../compare length "$runner" "$row" "$mode" "$base" > timings.tsv
    )
done
echo PASS > RESULT
