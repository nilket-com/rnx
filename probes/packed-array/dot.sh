#!/usr/bin/env bash
# Usage: dot.sh INSTALLED_RNX MATCHING_SOURCE_TREE NEW_RECEIPT_DIRECTORY CPU baseline|score|vec-score [dot|sum|negated|i64-negated]
set -euo pipefail
operation=${6:-dot}
if [[ $operation == i64-negated ]]; then
    [[ $# == 6 && ( $5 == baseline || $5 == vec-score ) ]] || exit 2
else
    [[ ( $# == 5 || $# == 6 ) && ( $operation == dot || $operation == sum || $operation == negated ) && ( $5 == baseline || $5 == score || ( $5 == vec-score && $operation == negated ) ) ]]
fi
here=$(cd "$(dirname "$0")" && pwd -P)
runner=$(realpath "$1")
tree=$(realpath "$2")
out=$(realpath -m "$3")
mkdir "$out"
cd "$out"
trap 'rc=$?; if ((rc)); then echo "FAIL $rc" > RESULT; fi' EXIT
export LC_ALL=C RNX_CONFIG=
sha256sum "$runner" > binary.sha256
(cd "$here" && sha256sum dot.sh length.rs dot.rn.in sum.rn.in negated-sum.rn.in compare.rs sum.c vector.rn.in conversion.rn.in METHOD.md) > method.sha256
git -C "$tree" rev-parse HEAD > source.commit
flags=(-O2 -fno-fast-math -fno-associative-math -ffp-contract=off)
{ gcc --version; rustc -Vv; uname -a; lscpu; echo "cpu=$4 gcc_flags=${flags[*]}"; cat "/sys/devices/system/cpu/cpu$4/cpufreq/scaling_governor"; } > host.txt
if [[ $operation == dot ]]; then flags+=(-DDOT); fi
if [[ $operation == i64-negated ]]; then
    gcc "${flags[@]}" -DKIND=1 "$here/sum.c" -o c-i64-plain
fi
if [[ $operation == negated || $operation == i64-negated ]]; then flags+=(-DNEGATED_SUM); fi
gcc "${flags[@]}" -DKIND=1 "$here/sum.c" -o c-i64
gcc "${flags[@]}" -DKIND=2 "$here/sum.c" -o c-f64
rustc --edition=2021 -O "$here/compare.rs" -o compare
rows=(array-off vec-on array-on)
if [[ $operation == i64-negated ]]; then rows+=(plain-vec-on); fi
for row in "${rows[@]}"; do
    mkdir "$row"
    (
        cd "$row"
        window="${operation}-${row%-*}"
        if [[ $5 == score && $row == array-on ]]; then window="${operation}-score"; fi
        if [[ $5 == vec-score && $row == vec-on ]]; then window="${operation}-vec-score"; fi
        if [[ $row == plain-vec-on ]]; then
            ln -s ../c-i64-plain c-i64
            window=i64-sum-vec
        else
            ln -s ../c-{i64,f64} .
        fi
        taskset -c "$4" ../compare "$runner" "${row##*-}" "$window" > timings.tsv
    )
done
sha256sum */*.rn c-i64* c-f64 compare > inputs.sha256
echo PASS > RESULT
