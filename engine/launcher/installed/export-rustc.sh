#!/bin/sh
set -eu
set -- "$@" "--remap-path-prefix=$RNX_EXPORT_TMP=/rnx-build/tmp" \
	"--remap-path-prefix=$RNX_EXPORT_SOURCE=/rnx-build/source" \
	"--remap-path-prefix=$RNX_EXPORT_TARGET=/rnx-build/target"
if [ -n "${RNX_EXPORT_NESTED-}" ]; then
	set -- "$@" "--remap-path-prefix=$RNX_EXPORT_NESTED=/rnx-build/stock-file"
fi
if [ -n "${RNX_EXPORT_CARGO_HOME-}" ]; then
	set -- "$@" \
		"--remap-path-prefix=$RNX_EXPORT_CARGO_HOME/registry/src=/rnx-build/cargo/registry/src" \
		"--remap-path-prefix=$RNX_EXPORT_CARGO_HOME/git/checkouts=/rnx-build/cargo/git/checkouts"
fi
if [ -n "${RNX_EXPORT_CARGO_HOME_LOGICAL-}" ] && [ "$RNX_EXPORT_CARGO_HOME_LOGICAL" != "${RNX_EXPORT_CARGO_HOME-}" ]; then
	set -- "$@" \
		"--remap-path-prefix=$RNX_EXPORT_CARGO_HOME_LOGICAL/registry/src=/rnx-build/cargo/registry/src" \
		"--remap-path-prefix=$RNX_EXPORT_CARGO_HOME_LOGICAL/git/checkouts=/rnx-build/cargo/git/checkouts"
fi
if [ -n "${RNX_EXPORT_CARGO_HOME_FROM_PHYS-}" ] && [ "$RNX_EXPORT_CARGO_HOME_FROM_PHYS" != "${RNX_EXPORT_CARGO_HOME-}" ] && [ "$RNX_EXPORT_CARGO_HOME_FROM_PHYS" != "${RNX_EXPORT_CARGO_HOME_LOGICAL-}" ]; then
	set -- "$@" \
		"--remap-path-prefix=$RNX_EXPORT_CARGO_HOME_FROM_PHYS/registry/src=/rnx-build/cargo/registry/src" \
		"--remap-path-prefix=$RNX_EXPORT_CARGO_HOME_FROM_PHYS/git/checkouts=/rnx-build/cargo/git/checkouts"
fi
if [ -n "${RNX_EXPORT_CARGO_HOME_VERBATIM-}" ] && [ "$RNX_EXPORT_CARGO_HOME_VERBATIM" != "${RNX_EXPORT_CARGO_HOME-}" ] && [ "$RNX_EXPORT_CARGO_HOME_VERBATIM" != "${RNX_EXPORT_CARGO_HOME_LOGICAL-}" ] && [ "$RNX_EXPORT_CARGO_HOME_VERBATIM" != "${RNX_EXPORT_CARGO_HOME_FROM_PHYS-}" ]; then
	set -- "$@" \
		"--remap-path-prefix=$RNX_EXPORT_CARGO_HOME_VERBATIM/registry/src=/rnx-build/cargo/registry/src" \
		"--remap-path-prefix=$RNX_EXPORT_CARGO_HOME_VERBATIM/git/checkouts=/rnx-build/cargo/git/checkouts"
fi
if [ -n "$RNX_EXPORT_COMPILER_WRAPPER" ]; then
	exec "$RNX_EXPORT_COMPILER_WRAPPER" "$@"
fi
exec "$@"
