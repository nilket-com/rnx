#!/usr/bin/env bash
# Usage: dot.sh INSTALLED_RNX MATCHING_SOURCE_TREE NEW_RECEIPT_DIRECTORY CPU baseline|score|vec-score [dot|sum|negated]
set -euo pipefail
operation=${6:-dot}
[[ ( $# == 5 || $# == 6 ) && ( $operation == dot || $operation == sum || $operation == negated ) && ( $5 == baseline || $5 == score || ( $5 == vec-score && $operation == negated ) ) ]]
here=$(cd "$(dirname "$0")" && pwd -P)
runner=$(realpath "$1")
tree=$(realpath "$2")
out=$(realpath -m "$3")
mkdir "$out"
cd "$out"
trap 'rc=$?; if ((rc)); then echo "FAIL $rc" > RESULT; fi' EXIT
export LC_ALL=C RNX_CONFIG=
sha256sum "$runner" > binary.sha256
(cd "$here" && sha256sum dot.sh dot.rn.in sum.rn.in negated-sum.rn.in compare.rs sum.c vector.rn.in conversion.rn.in METHOD.md) > method.sha256
git -C "$tree" rev-parse HEAD > source.commit
flags=(-O2 -fno-fast-math -fno-associative-math -ffp-contract=off)
{ gcc --version; rustc -Vv; uname -a; lscpu; echo "cpu=$4 gcc_flags=${flags[*]}"; cat "/sys/devices/system/cpu/cpu$4/cpufreq/scaling_governor"; } > host.txt
if [[ $operation == dot ]]; then flags+=(-DDOT); fi
if [[ $operation == negated ]]; then flags+=(-DNEGATED_SUM); fi
gcc "${flags[@]}" -DKIND=1 "$here/sum.c" -o c-i64
gcc "${flags[@]}" -DKIND=2 "$here/sum.c" -o c-f64
rustc --edition=2021 -O "$here/compare.rs" -o compare
for row in array-off vec-on array-on; do
    mkdir "$row"
    (
        cd "$row"
        ln -s ../c-{i64,f64} .
        window="${operation}-${row%-*}"
        if [[ $5 == score && $row == array-on ]]; then window="${operation}-score"; fi
        if [[ $5 == vec-score && $row == vec-on ]]; then window="negated-vec-score"; fi
        taskset -c "$4" ../compare "$runner" "${row#*-}" "$window" > timings.tsv
    )
done
sha256sum */*.rn c-i64 c-f64 compare > inputs.sha256
echo PASS > RESULT
