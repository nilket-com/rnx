#!/usr/bin/env bash
# Score a single candidate run under the limits agreed after the baseline freeze.
# Usage: score.sh INSTALLED_RNX NEW_RECEIPT_DIR CPU
set -euo pipefail
[[ $# == 3 ]]
here=$(cd "$(dirname "$0")" && pwd -P)
out=$(realpath -m "$2")
mkdir "$out"
trap 'rc=$?; if ((rc)); then echo "FAIL $rc" > "$out/RESULT"; fi' EXIT
"$here/compare.sh" "$1" "$out/measurement" "$3" score 4.0
# The frozen driver enforces 4.0 on every cell. Apply the tighter scalar
# limit to the original integer nanoseconds, before display rounding.
LC_ALL=C awk -F '\t' '
$1 == "decay" && ($4 == 1 || $4 == 2) {
    if ($2 != 0 || $3 !~ /^[0-5]$/ || ($5 != "on" && $5 != "c") ||
        $6 !~ /^[0-9]+$/ || $7 != ($4 == 1 ? 5814541 : 11629081)) exit 1
    key = $3 SUBSEP $4 SUBSEP $5
    if (key in ns) exit 1
    ns[key] = $6
    rows++
}
END {
    if (rows != 24) exit 1
    for (r = 0; r < 6; r++) {
        visits = 11629081 - 5814541
        native = (ns[r,2,"on"] - ns[r,1,"on"]) / visits
        c = (ns[r,2,"c"] - ns[r,1,"c"]) / visits
        if (native <= 0 || c <= 0) exit 1
        ratio = native / c
        for (i = r; i > 0 && sorted[i-1] > ratio; i--) sorted[i] = sorted[i-1]
        sorted[i] = ratio
    }
    median = (sorted[2] + sorted[3]) / 2
    printf "decay_paired_median\t%.17g\nlimit\t2.0\n", median
    if (median > 2.0) exit 1
}' "$out/measurement/samples.tsv" > "$out/scalar-verdict.tsv"
echo PASS > "$out/RESULT"
