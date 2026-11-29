#!/bin/sh
# Cargo fingerprints include RUSTFLAGS. Supply physical prefix mappings to
# the compiler after Cargo has chosen its target names and crate metadata.
set -eu
export RNX_EXPORT_SOURCE="$(pwd -P)" RNX_EXPORT_TARGET="${CARGO_TARGET_DIR:?}"
export RNX_EXPORT_TMP="${TMPDIR:-/tmp}" RNX_EXPORT_COMPILER_WRAPPER="${RUSTC_WRAPPER-}"
cargo_home_raw="${CARGO_HOME:-$HOME/.cargo}"
cargo_home_raw="${cargo_home_raw%/}"
cargo_home_phys="$cargo_home_raw"
cargo_home_logical="$cargo_home_raw"
cargo_home_from_phys=""
if [ -d "$cargo_home_raw" ]; then
	cargo_home_phys=$(cd -P "$cargo_home_raw" && pwd -P)
	cargo_home_logical=$(cd -L "$cargo_home_raw" && pwd -L)
else
	case "$cargo_home_raw" in
		/*) ;;
		*) cargo_home_logical="$(pwd -L)/$cargo_home_raw" ;;
	esac
fi
case "$cargo_home_raw" in
	/*)
		cargo_home_verbatim="$cargo_home_raw"
		;;
	*)
		cargo_home_verbatim="$RNX_EXPORT_SOURCE/$cargo_home_raw"
		if [ -d "$RNX_EXPORT_SOURCE/$cargo_home_raw" ]; then
			cargo_home_from_phys=$(cd "$RNX_EXPORT_SOURCE" && cd -L "$cargo_home_raw" && pwd -L)
		else
			cargo_home_from_phys="$RNX_EXPORT_SOURCE/$cargo_home_raw"
		fi
		;;
esac
export RNX_EXPORT_CARGO_HOME="$cargo_home_phys" \
	RNX_EXPORT_CARGO_HOME_LOGICAL="$cargo_home_logical" \
	RNX_EXPORT_CARGO_HOME_FROM_PHYS="$cargo_home_from_phys" \
	RNX_EXPORT_CARGO_HOME_VERBATIM="$cargo_home_verbatim"
export RUSTC_WRAPPER="$RNX_EXPORT_SOURCE/engine/launcher/installed/export-rustc.sh"
exec "$@"
