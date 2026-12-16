#!/bin/bash
# Exercise the real build-script emitter without rebuilding the release.
# Usage: bash proof.sh REPOSITORY COMMIT EMPTY-OUTPUT-NAME [legacy]
set -euo pipefail
export LC_ALL=C TZ=UTC GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 GIT_NO_REPLACE_OBJECTS=1
unset GIT_DIR GIT_INDEX_FILE GIT_WORK_TREE CARGO_FEATURE_ENGINE_IMAGE
repo=$(realpath "$1")
ref=$(git -C "$repo" rev-parse --verify "$2^{commit}")
mkdir "$3"
out=$(realpath "$3")
mode=${4:-candidate}
cd "$out"
mkdir outer bin
git init -q outer
git -C outer -c user.name=test -c user.email=test@invalid commit --no-gpg-sign --allow-empty -qm enclosing
git clone -q --shared --no-checkout "$repo" clean
git -C clean checkout -q --detach "$ref"
cp -R clean plain
rm -rf plain/.git
mv plain outer/copy
mkdir outer/export
(cd clean; sh tools/export-source.sh "$ref") | tar xf - -C outer/export
proof=outer/export/.rnx-export
cp "$proof" valid
cp valid outer/copy/.rnx-export
REAL_GIT=$(command -v git)
export REAL_GIT
export TRACE="$out/trace"
cat >bin/git <<'GIT'
#!/bin/sh
printf '%s\n' "$*" >>"$TRACE"
case " $* " in
	*" --git-dir="*" hash-object "*) exec "$REAL_GIT" "$@" ;;
esac
case "$ACCESS" in
	own) exec "$REAL_GIT" "$@" ;;
	status-error) case " $* " in *" status "*) exit 91 ;; *) exec "$REAL_GIT" "$@" ;; esac ;;
	*) echo "unexpected Git discovery" >>"$TRACE"; exit 92 ;;
esac
GIT
chmod +x bin/git
cat >probe.rs <<'RS'
#[path = "ROOT/tools/build_identity.rs"]
mod identity;
fn main() {
	identity::emit(std::path::Path::new("."));
}
RS
for src in clean outer/copy outer/export; do
	sed "s@ROOT@$src@" probe.rs >actual.rs
	rustc --edition 2024 actual.rs -o "${src##*/}-probe"
done

probe() (
	src=$1
	log="$out/$2.log"
	export ACCESS=$3 PATH="$out/bin:$PATH" CARGO_MANIFEST_DIR="$out/$src"
	export TARGET=x86_64-unknown-linux-gnu HOST=x86_64-unknown-linux-gnu PROFILE=release
	: > "$TRACE"
	cd "$src"
	status=0
	"$out/${src##*/}-probe" >"$log" 2>&1 || status=$?
	cp "$TRACE" "$log.git"
	if grep -Fq 'unexpected Git discovery' "$TRACE"; then exit 1; fi
	if [[ $4 == reject ]]; then
		test "$status" != 0
		grep -Eiq "$5" "$log"
		! grep -q 'cargo:rustc-env=RNX_ENGINE_IDENTITY=' "$log" || exit 1
	else
		test "$status" = 0
		grep -F 'cargo:rustc-env=RNX_ENGINE_IDENTITY=' "$log" | grep -Fq "$4"
	fi
)
if [[ $mode == legacy ]]; then
	probe outer/export valid none "monorepo $ref;"
	probe outer/copy literal none 'monorepo unknown; engine unknown; dirty=true'
	probe clean clean own 'dirty=false'
	probe clean failed-status status-error 'dirty=true'
else
	probe outer/export valid none 'source=verified-export)'
	probe outer/copy literal none 'source=unknown-dirty)'
	probe clean clean own 'source=checkout-clean)'
	probe clean failed-status status-error 'source=unknown-dirty)'
fi
grep -q status failed-status.log.git
printf '\n' >>clean/README.md
if [[ $mode == legacy ]]; then
	probe clean dirty own 'dirty=true'
else
	probe clean dirty own 'source=checkout-dirty)'
fi

rm "$proof"
probe outer/export missing none reject 'missing export|missing proof'
head -c -1 valid >"$proof"
probe outer/export damaged none reject 'root tree|invalid proof|damaged proof'
# Keep the expected revision and tree payload. Lie about the Rune directory.
head -c 40 valid >"$proof"
printf ' %040d\n' 0 >>"$proof"
tail -n +2 valid >>"$proof"
probe outer/export rune none reject 'rune subtree|rune tree'
# Substitute the complete proof of a different commit.
foreign=$(git -C clean rev-parse "$ref^")
(cd clean; sh tools/export-source.sh "$foreign") | tar xf - -O .rnx-export >"$proof"
test "$(head -c 40 "$proof")" = "$foreign"
probe outer/export crossed none reject 'revision|commit'
# Change only the header revision.
printf '%040d' 0 >"$proof"
tail -c +41 valid >>"$proof"
probe outer/export revision none reject 'revision|commit'
cp valid "$proof"
echo PASS >verdict
