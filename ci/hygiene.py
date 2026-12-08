#!/usr/bin/env python3
"""Reject private tooling/locations; grandfather only exact historical doc blobs."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
import tomllib

RULES = (("agent executable", b"chat" + b"ctl"), ("absolute home path", b"/" + b"home/"))
HISTORICAL = ("plans/", "probes/", "rune/plans/")


def blob(data):
	return hashlib.sha1(b"blob " + str(len(data)).encode() + b"\0" + data).hexdigest()


def violations(data):
	return [name for name, token in RULES if token in data]


def scan(root, exemptions, revision=None, indexed=False):
	root = Path(root)
	def git(*args):
		return subprocess.check_output(["git", "-C", str(root), *args])
	if revision:
		paths = git("ls-tree", "-r", "--name-only", "-z", revision).split(b"\0")
	else:
		paths = git("ls-files", "-z").split(b"\0")
	failures = []
	for raw in filter(None, paths):
		path = raw.decode("utf-8", "surrogateescape")
		if revision or indexed:
			data = git("show", (revision or "") + ":" + path)
		else:
			p = root / path
			if not p.exists() and not p.is_symlink():
				continue  # A tracked deletion cannot introduce forbidden content.
			data = str(p.readlink()).encode() if p.is_symlink() else p.read_bytes()
		bad = violations(raw) + violations(data)
		if not bad:
			continue
		if path.startswith(HISTORICAL) and exemptions.get(path) == blob(data):
			continue
		failures.append({"path": path, "rules": sorted(set(bad))})
	return failures


PIN = "rust-toolchain.toml"
MIRROR = "rune/rust-toolchain.toml"
# These are recorded data, with executable consumers checked separately.
TOOLCHAIN_EVIDENCE = {
	"adapters/polars/surface.json": "generated Polars evidence",
	"rune/tools/xtask/supplemental/manifest.json": "recorded measurement compiler",
}
# The semantic witness bodies are checked by the final's controls. Their
# method text can quote the published controller's old commands.
TOOLCHAIN_WITNESSES = frozenset(
	"tools/final/tests/witness/" + name + ".json" for name in (
		"catalogue", "clippy-recipes", "cross-launcher", "fixed-route-gate", "fixed-route-recipe",
		"inventories", "jupyter-controls", "native-build", "rune-suite-recipes",
		"selection", "suite-recipes",
	)
)
# Match rustup selectors and stable-version fields, without treating every
# three-part dependency version or numerical fixture as a Rust selector.
TOOLCHAIN_PATTERN = (
	r"[+][0-9]+[.][0-9]+[.][0-9]+([^0-9.]|$)|"
	r"""(TOOLCHAIN|toolchain|stable|channel)(["']|[[:space:]]|:|=|,)+["'][0-9]+[.][0-9]+[.][0-9]+["']|"""
	r"--toolchain[[:space:]]+[0-9]+[.][0-9]+[.][0-9]+"
)


def toolchain_violations(root, revision=None, indexed=False):
	def read(path):
		if revision or indexed:
			return subprocess.check_output(["git", "-C", str(root), "show", (revision or "") + ":" + path])
		return (root / path).read_bytes()

	root = Path(root)
	pin = tomllib.loads(read(PIN).decode())
	mirror = tomllib.loads(read(MIRROR).decode())
	channel = pin.get("toolchain", {}).get("channel", "")
	failures = []
	if not re.fullmatch(r"[0-9]+[.][0-9]+[.][0-9]+", channel):
		failures.append((PIN, "expected an exact stable Rust channel"))
	if pin != mirror:
		failures.append((MIRROR, "Rune toolchain mirror differs from the root pin"))
	flags = [revision] if revision else (["--cached"] if indexed else [])
	found = subprocess.run(
		["git", "-C", str(root), "grep", "--no-color", "-I", "-z", "-l", "-E", "-e", TOOLCHAIN_PATTERN, *flags, "--"],
		check=False, stdout=subprocess.PIPE,
	)
	if found.returncode not in (0, 1):
		found.check_returncode()
	for path in found.stdout.decode().split("\0"):
		if revision:
			path = path.removeprefix(revision + ":")
		if (not path or path in (PIN, MIRROR) or path in TOOLCHAIN_EVIDENCE
			or path in TOOLCHAIN_WITNESSES or path.startswith(("plans/", "rune/plans/"))):
			continue
		failures.append((path, "literal stable Rust selector outside the pin"))
	return failures


def main():
	p = argparse.ArgumentParser(description=__doc__)
	p.add_argument("--repo", type=Path, default=Path(__file__).resolve().parents[1])
	mode = p.add_mutually_exclusive_group()
	mode.add_argument("--revision")
	mode.add_argument("--index", action="store_true")
	args = p.parse_args()
	manifest = args.repo / "ci/hygiene_history.json"
	if args.revision or args.index:
		data = json.loads(subprocess.check_output(["git", "-C", str(args.repo), "show", (args.revision or "") + ":ci/hygiene_history.json"]))
	else:
		data = json.loads(manifest.read_text())
	exemptions = data["documents"]
	if any(not k.startswith(HISTORICAL) or not re.fullmatch("[0-9a-f]{40}", v) for k, v in exemptions.items()):
		raise ValueError("invalid historical-document exemption")
	for path, expected in exemptions.items():
		original = subprocess.check_output(["git", "-C", str(args.repo), "show", data["baseline"] + ":" + path])
		if blob(original) != expected or not violations(original):
			raise ValueError("historical exemption does not match baseline: " + path)
	failures = scan(args.repo, exemptions, args.revision, args.index)
	# Old revisions predate the single-selector control.
	pin_control = "tools/rust-toolchain.sh"
	if args.revision or args.index:
		has_pin_control = subprocess.run(
			["git", "-C", str(args.repo), "cat-file", "-e", (args.revision or "") + ":" + pin_control],
			stderr=subprocess.DEVNULL,
		).returncode == 0
	else:
		has_pin_control = (args.repo / pin_control).is_file()
	if has_pin_control:
		failures += [dict(path=p, rules=[reason]) for p, reason in toolchain_violations(args.repo, args.revision, args.index)]
	import data_hygiene
	failures += [dict(path=p, rules=[reason]) for p, reason in data_hygiene.scan(args.repo, args.revision, args.index)]
	print(json.dumps({"status": "FAIL" if failures else "PASS", "failures": failures}, indent=2))
	return bool(failures)


if __name__ == "__main__":
	raise SystemExit(main())
