#!/usr/bin/env bash
# bit-count.sh [--vec-condition] RUNNER SOURCE_TREE NEW_RECEIPT CPU sources|parity|baseline|score [BASE_RECEIPT]
set -euo pipefail
comparison=bit-count
kinds=(bool f64 i64)
if [[ ${1:-} == --vec-condition ]]; then
    comparison=vec-condition
    kinds=(bool)
    shift
fi
[[ $# == 5 && ( $5 == sources || $5 == parity || $5 == baseline ) || $# == 6 && $5 == score ]]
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
echo "$mode" > mode
echo "$comparison" > comparison
git -C "$tree" rev-parse HEAD > source.commit
sha256sum "$runner" > binary.sha256
(cd "$here" && sha256sum bit-count.sh bit_count.rs vec_dot.rs compare.rs length.rs bitmap_count.c sum.c sum.rn.in METHOD.md) > method.sha256
if [[ $mode == score ]]; then
    cmp "$base/comparison" comparison
    cmp "$base/method.sha256" method.sha256
fi
flags=(-O2 -fno-fast-math -fno-associative-math -ffp-contract=off)
{ hostname; uname -a; lscpu; gcc --version; rustc -Vv; echo "cpu=$cpu gcc_flags=${flags[*]}"; cat "/sys/devices/system/cpu/cpu$cpu/cpufreq/scaling_governor"; } > host.txt
rustc --edition=2021 -O "$here/compare.rs" -o compare
for kind in "${kinds[@]}"; do
    mkdir "$kind"
    (
        cd "$kind"
        ../compare "$comparison" "$runner" "$kind" sources -
        sha256sum ./*.rn > inputs.sha256
        if [[ $mode == sources ]]; then exit 0; fi
        if [[ $mode == score ]]; then cmp "$base/$kind/inputs.sha256" inputs.sha256; fi
        case $kind in
            bool) id=3
                  if [[ $comparison == vec-condition ]]; then
                      gcc "${flags[@]}" -DKIND=3 -DBOOL_PATTERNS "$here/sum.c" -o c-bool-parity
                  else
                      gcc "${flags[@]}" -fopt-info-vec-all=bitmap.vec "$here/bitmap_count.c" -o c-bitmap
                      objdump -d --disassemble=count c-bitmap > bitmap.asm
                  fi ;;
            i64) id=1 ;;
            f64) id=2 ;;
        esac
        gcc "${flags[@]}" -fopt-info-vec-all=sum.vec -DKIND="$id" "$here/sum.c" -o "c-$kind"
        objdump -d --disassemble=main "c-$kind" > sum.asm
        taskset -c "$cpu" ../compare "$comparison" "$runner" "$kind" "$mode" "$base" > timings.tsv
    )
done
echo PASS > RESULT
