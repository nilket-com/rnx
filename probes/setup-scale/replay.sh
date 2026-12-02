#!/usr/bin/env bash
# Run from this evidence checkout on the frozen host with verified Cargo downloads.
set -euo pipefail
root=$(git rev-parse --show-toplevel)
cd "$root"
out=$(realpath -m "${1:?supply a new calibration directory}")
mkdir "$out"
base=fd75cf0f33a6f313e1111b5e5cbe1b21f0b8e35f
export RNX_VALGRIND_ROOT="${RNX_VALGRIND_ROOT:?supply the frozen Valgrind installation}"
cargo=$(command -v cargo)
scorer="$root/target/debug/examples/setup_calibration"
probe="$root/probes/setup-scale"
verify="$root/target/fixed-route-inputs"
if test -n "${RNX_LOADER_CACHE:-}"; then
    hash=$(sha256sum "$RNX_LOADER_CACHE" | cut -d' ' -f1)
    mkdir -p "$verify"
    cp "$RNX_LOADER_CACHE" "$verify/$hash"
fi
cargo build --manifest-path tools/final/Cargo.toml --target-dir "$root/target" --locked --example setup_calibration
for variant in training-link training-cold reserve-link reserve-cold plant; do
    dir="$out/$variant"
    tree="$out/$variant-tree"
    mkdir "$dir"
    git worktree add --quiet --detach "$tree" "$base"
    python3 "$probe/variants.py" "$variant" "$tree"
    git -C "$tree" add -u
    git -C "$tree" -c commit.gpgsign=false commit -qm "scratch: apply frozen $variant"
    revision=$(git -C "$tree" rev-parse HEAD)
    args=()
    if test -f "$out/base.json"; then args=(--baseline-input "$out/base.json"); fi
    python3 tools/column/paired_build.py --cargo "$cargo" --out "$dir/pair" \
        --baseline "$base" --candidate "$revision" "${args[@]}"
    if test "$variant" = training-link; then jq '.builds[0]' "$dir/pair/RESULT.json" > "$out/base.json"; fi
    if test "$variant" = plant; then
        python3 "$probe/plants.py" "$out/plants" "$dir/pair/RESULT.json" "$scorer" "$RNX_VALGRIND_ROOT"
    else
        python3 tools/column/fixed_route_vectors.py --capture-only --native-phases --out "$dir/vectors" \
            --build-receipt "$dir/pair/RESULT.json" --valgrind-root "$RNX_VALGRIND_ROOT"
        args=()
        case "$variant" in
            training-cold) args=(--cold-symbol rnx_engine_run_file_v1);;
            reserve-cold) args=(--cold-symbol rnx_engine_handles_v2);;
        esac
        python3 "$probe/paths.py" "$dir" "${args[@]}"
        "$scorer" "$dir"
        jq -e '.status=="PASS"' "$dir/score.json" >/dev/null
    fi
done
