#!/usr/bin/env bash
# Usage: array-comparison.sh INSTALLED_RNX MATCHING_SOURCE_TREE NEW_RECEIPT_DIRECTORY CPU
set -euo pipefail
[[ $# == 4 ]]
here=$(cd "$(dirname "$0")" && pwd -P)
out=$(realpath -m "$3")
mkdir "$out"
for mode in off on; do
    for operation in short array pack unpack; do
        "$here/compare.sh" "$1" "$2" "$out/$mode-$operation" "$4" "$mode" "$operation"
    done
done
cargo test --locked --manifest-path "$2/Cargo.toml" -p rune --features execution,fmt,workspace --lib heap::packed_array::tests::packed_storage_charges -- --nocapture >"$out/storage.log"
awk '/^array_charge/{print}' "$out/storage.log" >"$out/storage.tsv"
test "$(wc -l < "$out/storage.tsv")" = 9
echo PASS >"$out/RESULT"
