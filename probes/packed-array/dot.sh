#!/usr/bin/env bash
# Usage: dot.sh INSTALLED_RNX MATCHING_SOURCE_TREE NEW_RECEIPT_DIRECTORY CPU baseline|score
set -euo pipefail
[[ $# == 5 && ( $5 == baseline || $5 == score ) ]]
here=$(cd "$(dirname "$0")" && pwd -P)
runner=$(realpath "$1")
tree=$(realpath "$2")
out=$(realpath -m "$3")
mkdir "$out"
cd "$out"
trap 'rc=$?; if ((rc)); then echo "FAIL $rc" > RESULT; fi' EXIT
export LC_ALL=C RNX_CONFIG=
sha256sum "$runner" > binary.sha256
(cd "$here" && sha256sum dot.sh dot.rn.in compare.rs sum.c vector.rn.in conversion.rn.in METHOD.md) > method.sha256
git -C "$tree" rev-parse HEAD > source.commit
flags=(-O2 -fno-fast-math -fno-associative-math -ffp-contract=off)
{ gcc --version; rustc -Vv; uname -a; lscpu; echo "cpu=$4 gcc_flags=${flags[*]}"; cat "/sys/devices/system/cpu/cpu$4/cpufreq/scaling_governor"; } > host.txt
gcc "${flags[@]}" -DDOT -DKIND=1 "$here/sum.c" -o c-i64
gcc "${flags[@]}" -DDOT -DKIND=2 "$here/sum.c" -o c-f64
rustc --edition=2021 -O "$here/compare.rs" -o compare
for row in array-off vec-on array-on; do
    mkdir "$row"
    (
        cd "$row"
        ln -s ../c-{i64,f64} .
        window="dot-${row%-*}"
        if [[ $5 == score && $row == array-on ]]; then window=dot-score; fi
        taskset -c "$4" ../compare "$runner" "${row#*-}" "$window" > timings.tsv
    )
done
sha256sum */*.rn c-i64 c-f64 compare > inputs.sha256
echo PASS > RESULT
