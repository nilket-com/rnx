#!/bin/bash
# Pre-sign controls for ADR 0361 (Cargo home remapping in export-rustc.sh).
# Control 1: build one revision's engine image twice with Cargo homes at paths
# of different lengths (everything else equal): byte-identical images, and
# neither contains either Cargo home path. Also verifies a Git dependency's
# file!() under a relative symlinked CARGO_HOME remaps to
# /rnx-build/cargo/git/checkouts/.
# Control 2: the same build with the published pre-0361 wrapper gives different
# images (proving the control detects the defect).
# Usage: bash engine/launcher/tests/export-cargo-home-repro.sh <repo> <rev> <out-dir> [published-wrapper-rev]
set -euo pipefail
repo=$(realpath "$1")
rev=$(git -C "$repo" rev-parse --verify "$2^{commit}")
helper=$(cd "$(dirname -- "$0")/../../.." && pwd -P)/tools/rust-toolchain.sh
channel=$(git -C "$repo" show "$rev:rust-toolchain.toml" | sh "$helper")
out=$(realpath -m "$3")
pub_rev=$(git -C "$repo" rev-parse --verify "${4:-11a26320}^{commit}")
mkdir "$out"
cleanup() {
	local s=$?
	rm -rf -- "$out/c1" "$out/a-deliberately-longer-cargo-home-directory" "$out/work" "$out/git-probe"
	if (( s )); then echo FAIL > "$out/verdict"; fi
}
trap cleanup EXIT

export LC_ALL=C TZ=UTC CARGO_INCREMENTAL=0
export CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-4}
unset RUSTC_WRAPPER RUSTC_WORKSPACE_WRAPPER

src_cargo=${CARGO_HOME:-$HOME/.cargo}
src_cargo=$(realpath "$src_cargo")
[[ -d "$src_cargo/registry" ]] || { echo "missing Cargo registry cache at $src_cargo/registry" >&2; exit 1; }

seed_cargo_home() {
	local dst=$1
	rm -rf -- "$dst"
	mkdir -p "$dst/registry"
	cp -a --reflink=auto "$src_cargo/registry/." "$dst/registry/"
	if [[ -d "$src_cargo/git" ]]; then
		mkdir -p "$dst/git"
		cp -a --reflink=auto "$src_cargo/git/." "$dst/git/"
	fi
	# Verify layout (no nested registry/registry).
	[[ ! -d "$dst/registry/registry" ]] || { echo "nested registry/registry in $dst" >&2; return 1; }
	[[ -d "$dst/registry/src" || -d "$dst/registry/cache" ]] || { echo "missing registry contents in $dst" >&2; return 1; }
}

cargo_a="$out/c1"
cargo_b="$out/a-deliberately-longer-cargo-home-directory"
seed_cargo_home "$cargo_a"
seed_cargo_home "$cargo_b"

# Verify isolation: creating a fresh marker with mktemp inside the owned seed
# does not appear in the source or peer seed, and existing files do not share inodes.
sentinel=$(mktemp "$cargo_a/registry/.0361-isolation-XXXXXXXX")
sentinel_name=$(basename "$sentinel")
printf 'seed-only\n' > "$sentinel"
[[ ! -e "$src_cargo/registry/$sentinel_name" ]] || { echo "seed write leaked to source Cargo home" >&2; exit 1; }
[[ ! -e "$cargo_b/registry/$sentinel_name" ]] || { echo "seed write leaked to peer Cargo home" >&2; exit 1; }
rm -f "$sentinel"
sample_rel=$(cd "$src_cargo/registry" && find . -type f -print -quit)
if [[ -n "$sample_rel" ]]; then
	ino_src=$(stat -c '%d:%i' "$src_cargo/registry/$sample_rel")
	ino_a=$(stat -c '%d:%i' "$cargo_a/registry/$sample_rel")
	ino_b=$(stat -c '%d:%i' "$cargo_b/registry/$sample_rel")
	[[ "$ino_src" != "$ino_a" && "$ino_src" != "$ino_b" && "$ino_a" != "$ino_b" ]] || {
		echo "seed shares inode with source or peer Cargo home" >&2
		exit 1
	}
fi

# Relative symlinked CARGO_HOME + Git dependency file!() check.
git_probe="$out/git-probe"
mkdir -p "$git_probe/dep/src" "$git_probe/app/src" "$git_probe/app/engine/launcher/installed" "$git_probe/store" "$git_probe/tmp" "$git_probe/target"
cat > "$git_probe/dep/Cargo.toml" <<'EOF'
[package]
name = "git-probe-dep"
version = "0.1.0"
edition = "2021"
EOF
printf 'pub fn where_am_i() -> &'\''static str { file!() }\n' > "$git_probe/dep/src/lib.rs"
git -C "$git_probe/dep" init -q
git -C "$git_probe/dep" -c commit.gpgsign=false -c user.name=fixture -c user.email=fixture@invalid add -A
git -C "$git_probe/dep" -c commit.gpgsign=false -c user.name=fixture -c user.email=fixture@invalid commit -qm "init dep"

cat > "$git_probe/app/Cargo.toml" <<EOF
[workspace]

[package]
name = "git-probe-app"
version = "0.1.0"
edition = "2021"

[dependencies]
git-probe-dep = { git = "file://$git_probe/dep" }
EOF
printf 'fn main() { println!("{}", git_probe_dep::where_am_i()); }\n' > "$git_probe/app/src/main.rs"
git -C "$repo" show "$rev:engine/launcher/installed/build-export.sh" > "$git_probe/app/engine/launcher/installed/build-export.sh"
git -C "$repo" show "$rev:engine/launcher/installed/export-rustc.sh" > "$git_probe/app/engine/launcher/installed/export-rustc.sh"
chmod +x "$git_probe/app/engine/launcher/installed/build-export.sh" "$git_probe/app/engine/launcher/installed/export-rustc.sh"
ln -s "$git_probe/store" "$git_probe/app/alias"
(cd "$git_probe/app" && CARGO_HOME=alias TMPDIR="$git_probe/tmp" CARGO_TARGET_DIR="$git_probe/target" \
	sh engine/launcher/installed/build-export.sh \
	cargo "+$channel" build --release) > "$out/git-probe-build.log" 2>&1
probe_out=$("$git_probe/target/release/git-probe-app")
printf 'alias: %s\n' "$probe_out" > "$out/git-probe-file.txt"
case "$probe_out" in
	/rnx-build/cargo/git/checkouts/*) ;;
	*) echo "relative symlinked CARGO_HOME Git-dep file!() not remapped: $probe_out" >&2; exit 1 ;;
esac
# Also verify a literal `../` spelling reaching the same store.
rm -rf -- "$git_probe/target"
mkdir -p "$git_probe/target"
(cd "$git_probe/app" && CARGO_HOME=../store TMPDIR="$git_probe/tmp" CARGO_TARGET_DIR="$git_probe/target" \
	sh engine/launcher/installed/build-export.sh \
	cargo "+$channel" build --release) > "$out/git-probe-dotdot-build.log" 2>&1
probe_dotdot=$("$git_probe/target/release/git-probe-app")
printf 'dotdot: %s\n' "$probe_dotdot" >> "$out/git-probe-file.txt"
case "$probe_dotdot" in
	/rnx-build/cargo/git/checkouts/*) ;;
	*) echo "dotdot CARGO_HOME Git-dep file!() not remapped: $probe_dotdot" >&2; exit 1 ;;
esac
rm -rf -- "$git_probe"

source "$(dirname "$0")/export-controller.sh"
build_once() {
	local cargo_home=$1 role=$2 wrapper_rev=$3
	local work="$out/work" row="$out/$role"
	local src="$work/source" tmp="$work/temporary" target="$work/target"
	rm -rf -- "$work"
	mkdir -p "$src" "$tmp" "$target" "$row"
	(cd "$repo"; sh tools/export-source.sh "$rev") >"$row/source.tar"
	tar -xf "$row/source.tar" -C "$src"
	if [[ -n "$wrapper_rev" ]]; then
		git -C "$repo" show "$wrapper_rev:engine/launcher/installed/build-export.sh" > "$src/engine/launcher/installed/build-export.sh"
		git -C "$repo" show "$wrapper_rev:engine/launcher/installed/export-rustc.sh" > "$src/engine/launcher/installed/export-rustc.sh"
		chmod +x "$src/engine/launcher/installed/build-export.sh" "$src/engine/launcher/installed/export-rustc.sh"
		# The negative control must be refused before compilation by the real driver.
		if CARGO_HOME="$cargo_home" checked_export "$repo" "$rev" "$row" "$src" "$target" "$tmp"; then return 1; fi
		grep -Fq 'source differs from export' "$row/build.log"
		[[ ! -e "$row/export/candidate-EXPORT.json" ]]
		mv "$row/build.log" "$row/refusal.log"
		(cd "$src"; RNX_EXPORT_DRIVER=wrapper-control CARGO_HOME="$cargo_home" TMPDIR="$tmp" CARGO_TARGET_DIR="$target" \
			sh engine/launcher/installed/build-export.sh \
			cargo "+$channel" build --locked --offline --release --bin rnx) > "$row/build.log" 2>&1
		[[ ! -e "$row/export/candidate-EXPORT.json" ]]
	else
		CARGO_HOME="$cargo_home" checked_export "$repo" "$rev" "$row" "$src" "$target" "$tmp"
	fi
	cp "$target/release/rnx" "$row/rnx"
	printf 'pub fn main(args) { 42 }\n' > "$row/witness.rn"
	XDG_CACHE_HOME="$row/cache" "$row/rnx" run --debug-engine "$row/witness.rn" > "$row/stdout" 2> "$row/stderr"
	grep -Fxq 42 "$row/stdout"
	grep -Fq 'rnx: engine=execution' "$row/stderr"
	local generations=("$row"/cache/rnx-file-images/*)
	[[ ${#generations[@]} == 1 ]]
	cp "${generations[0]}/engine" "$row/engine"
	cp "${generations[0]}/helper" "$row/helper"
	for member in engine helper rnx; do
		sha256sum < "$row/$member" > "$row/$member.sha256"
	done
	rm -rf -- "$work" "$row/cache"
}

check_no_cargo_path_in_load_segments() {
	local row=$1 member=$2 offset size
	readelf -lW "$row/$member" > "$row/$member.segments"
	grep -q "^[[:space:]]*LOAD " "$row/$member.segments"
	while read -r offset size; do
		dd if="$row/$member" of="$row/segment" iflag=skip_bytes,count_bytes skip="$((offset))" count="$((size))" status=none
		if grep -aF -e "$cargo_a" -e "$cargo_b" -e "$src_cargo" "$row/segment" >/dev/null; then
			rm -f "$row/segment"
			echo "$member ($row) contains a physical Cargo home path" >&2
			return 1
		fi
	done < <(awk '$1=="LOAD"{print $2,$5}' "$row/$member.segments")
	rm -f "$row/segment"
}

# Control 1: candidate wrapper with two Cargo homes of different lengths.
build_once "$cargo_a" cand-a ""
build_once "$cargo_b" cand-b ""
for member in engine helper rnx; do
	cmp -s "$out/cand-a/$member" "$out/cand-b/$member" || {
		echo "Control 1 failed: $member differs across Cargo homes" >&2
		exit 1
	}
	check_no_cargo_path_in_load_segments "$out/cand-a" "$member"
	check_no_cargo_path_in_load_segments "$out/cand-b" "$member"
done

# Control 2: published pre-0361 wrapper with the same two Cargo homes must differ.
build_once "$cargo_a" pub-a "$pub_rev"
build_once "$cargo_b" pub-b "$pub_rev"
if cmp -s "$out/pub-a/engine" "$out/pub-b/engine"; then
	echo "Control 2 failed: published wrapper produced identical engine images across Cargo homes" >&2
	exit 1
fi

echo PASS > "$out/verdict"
