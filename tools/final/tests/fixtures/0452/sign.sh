#!/bin/bash
# Called with a private temporary directory containing index.json and freeze.json.
# No personal agent, signing key, policy or Git settings.
set -euo pipefail
cd "$1"
export HOME="$PWD" PATH=/usr/bin:/bin LC_ALL=C TZ=UTC
export GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null GIT_NO_REPLACE_OBJECTS=1
unset SSH_AUTH_SOCK GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE GIT_CONFIG_COUNT
umask 077
for key in trusted other; do
	ssh-keygen -q -t ed25519 -N '' -C fixture -f "$key"
done
printf 'test@example.invalid %s\n' "$(cat trusted.pub)" >allowed
ssh-keygen -lf trusted.pub -E sha256 | awk '{print $2}' >fingerprint
git init -q --template= --object-format=sha1 -b main scores
git init -q --template= --object-format=sha1 --bare checked
s=$PWD/scores
git -C "$s" config user.name fixture
git -C "$s" config user.email test@example.invalid
git -C "$s" config gpg.format ssh
git -C "$s" config gpg.ssh.program /usr/bin/ssh-keygen
mkdir -p "$s/evidence/fixture"
cp freeze.json "$s/evidence/fixture/"
git -C "$s" add evidence
git -C "$s" -c user.signingkey="$PWD/trusted" commit -q -S -m freeze
git -C "$s" rev-parse HEAD >freeze.oid
for name in signed wrong unsigned; do
	git -C "$s" checkout -q --detach "$(cat freeze.oid)"
	cp index.json "$s/evidence/fixture/"
	git -C "$s" add evidence/fixture/index.json
	if [[ $name == unsigned ]]; then
		git -C "$s" commit -q --no-gpg-sign -m score
	else
		key=trusted
		if [[ $name == wrong ]]; then key=other; fi
		git -C "$s" -c user.signingkey="$PWD/$key" commit -q -S -m score
	fi
	git -C "$s" rev-parse HEAD >"$name.oid"
	git -C "$s" update-ref "refs/scores/$name" "$(cat "$name.oid")"
done
rm trusted other
git -C "$s" pack-objects --stdout --all >objects.pack
git -C checked index-pack --stdin --strict <objects.pack >/dev/null
verify() {
	git -C checked -c gpg.format=ssh -c gpg.ssh.program=/usr/bin/ssh-keygen \
		-c gpg.ssh.allowedSignersFile="$PWD/allowed" "$@"
}
for name in freeze signed wrong unsigned; do
	oid=$(cat "$name.oid")
	if [[ $name != freeze ]]; then
		test "$(git -C checked rev-parse "$oid^{tree}")" = "$(git -C checked rev-parse "$(cat signed.oid)^{tree}")"
		git -C checked cat-file blob "$oid:evidence/fixture/index.json" | cmp - index.json
	fi
	result=0
	verify verify-commit "$oid" >"$name.log" 2>&1 || result=$?
	if [[ $name == signed || $name == freeze ]]; then
		test "$result" = 0
		verify log --no-walk --format=%G?%x00%GS%x00%GF "$oid" -- >"$name.fields"
		printf 'G\0test@example.invalid\0%s\n' "$(cat fingerprint)" | cmp - "$name.fields"
	else
		test "$result" != 0
	fi
done
