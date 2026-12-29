#!/bin/sh
# Build the common process-owning image independently of the selected provider.
set -eu
work=$1
shift
# Give the nested Cargo its own target lock and the outer build's jobserver.
# Cargo names it for a build script. The project tool passes on its caller's.
export MAKEFLAGS="${CARGO_MAKEFLAGS-${MAKEFLAGS-}}"
# Cargo sets enabled feature variables but child processes inherit the rest.
unset CARGO_FEATURE_BUILTIN_CLI CARGO_FEATURE_CROSS_VERIFICATION CARGO_FEATURE_TEST_SUPPORT CARGO_FEATURE_PROJECT_SOURCES
# Clippy owns the outer lint invocation. This command links a production cdylib.
case ${RUSTC_WORKSPACE_WRAPPER-} in
	*/clippy-driver|clippy-driver) unset RUSTC_WORKSPACE_WRAPPER CLIPPY_ARGS ;;
esac
# The compiler emits the C main for an ordinary Rust process. Rename that
# entry so the C helper can verify its pinned descriptors first. Link only
# the entry object into the image, so startup and script execution share std.
process_compiler() {
	if [ -n "${RNX_EXPORT_NESTED-}" ]; then "$RUSTC_WRAPPER" "$RUSTC" "$@"; else "$RUSTC" "$@"; fi
}
# Use a separate function so the Cargo features in "$@" stay intact.
startup() {
	if [ -n "$RNX_EXPORT_DRIVER" ]; then
		set -- "$@" "--emit=obj=$work/process.o,dep-info=$work/process.d"
		printf '%s\0' "$RUSTC" "$@" >"$work/process.argv"
	else
		set -- "$@" --emit=obj -o "$work/process.o"
	fi
	process_compiler "$@"
}
RNX_EXPORT_DRIVER=${RNX_EXPORT_DRIVER-}
startup --edition=2024 --crate-name rnx_installed_process --target "$TARGET" \
	-O -C relocation-model=pic engine/launcher/installed/process.rs
objcopy --redefine-sym main=rnx_installed_start "$work/process.o" "$work/start.o"
affinity() {
	if [ -n "$RNX_EXPORT_DRIVER" ]; then
		set -- "$@" -MD -MF "$work/affinity.d" -MT affinity.o
		printf '%s\0' cc "$@" >"$work/affinity.argv"
	fi
	cc "$@"
}
affinity -std=c11 -O2 -Wall -Wextra -Werror -fPIC -c engine/image/src/affinity.c -o "$work/affinity.o"
ar crs "$work/libinstalled_start.a" "$work/start.o" "$work/affinity.o"
# The native object is opaque to rustc's ThinLTO. Keep its Rust references
# visible using the symbol names from this build of rustc. These declarations
# take addresses only. The compiler-generated object makes the actual calls.
nm --undefined-only --format=posix "$work/start.o" >"$work/imports"
awk '$1 ~ /^_R[A-Za-z0-9_]+$/ {
	printf "unsafe extern \"C\" { #[link_name=\"%s\"] fn import_%d(); }\n", $1, NR
	printf "#[used] static KEEP_%d: unsafe extern \"C\" fn() = import_%d;\n", NR, NR
}' "$work/imports" >"$work/runtime_imports.rs"
if [ "${1-}" = --start-only ]; then exit 0; fi
export RNX_INSTALLED_RUNTIME_IMPORTS="$work/runtime_imports.rs"
"$CARGO" rustc --locked --release --manifest-path engine/image/Cargo.toml \
	--target "$TARGET" --target-dir "$work/target" --example engine_image --features "$@" -- --cfg rnx_installed_start -L "native=$work"
