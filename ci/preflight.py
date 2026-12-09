#!/usr/bin/env python3
"""Run checker controls and adopted-history validation before expensive jobs."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import time
from commit_subjects import evaluate, git, HistoryError


def require(condition, message):
	if not condition:
		raise ValueError(message)


def digest(value):
	return hashlib.sha256(value).hexdigest()


def census(root):
	def checked_path(parent, name):
		path = Path(name)
		require(path.parts and not path.is_absolute() and ".." not in path.parts, f"unsafe census path: {name}")
		return parent / path
	fixtures = root / "tools/verify/fixtures"
	manifest = json.loads((fixtures / "census_manifest.json").read_bytes())
	rows = manifest["rows"]
	require(manifest["schema"] == 1 and manifest["count"] == len(rows) == 244, "invalid census manifest shape")
	policy = manifest["registration_policy"]
	for name, expected in policy["whole_files_sha256"].items():
		require(digest(checked_path(root, name).read_bytes()) == expected, f"census source hash differs: {name}")
	function = policy["install_core"]
	text = checked_path(root, function["path"]).read_bytes()
	start, end = function["start"].encode(), function["end"].encode()
	require(text.count(start) == 1, "ambiguous census install_core boundary")
	a = text.index(start)
	b = text.index(end, a)
	require(digest(text[a:b]) == function["sha256"], "census install_core hash differs")
	for row in rows:
		name = row["input"]
		data = checked_path(fixtures, name).read_bytes()
		require(len(data) == row["source_bytes"] and digest(data) == row["input_sha256"],
			f"census fixture hash or size differs: {name}")


def python_list(root):
	def names(text):
		listed = set()
		for line in text.splitlines():
			if not line.strip() or line.startswith("#"):
				continue
			fields = line.split("\t", 2)
			require(len(fields) >= 2 and fields[1] in {"port", "delete", "jupyter"}, f"invalid Python list row: {line}")
			path = fields[0]
			is_test = Path(path).name.startswith("test_") and path.endswith(".py")
			require(is_test == (len(fields) == 3 and bool(fields[2])), f"invalid Python test route: {path}")
			require(path not in listed, f"duplicate Python list row: {path}")
			listed.add(path)
		return listed
	path = "tools/python-files.txt"
	listed = names((root / path).read_text())
	tracked = set(filter(None, git(root, "ls-files", "-z", "--cached", "--others", "--exclude-standard", "*.py").split("\0")))
	require(listed == tracked, f"Python list and checkout differ: {sorted(listed ^ tracked)}")
	prior = names(git(root, "show", f"HEAD^:{path}"))
	require(listed <= prior, f"the Python list may only shrink: {sorted(listed - prior)}")


def nightly_lint(root):
	routes = json.loads((root / "tools/final/lint-package-no-std.json").read_bytes())
	writer, runner = routes["writer"], routes["runner"]
	require(isinstance(writer, str) and re.fullmatch(r"\+nightly-\d{4}-\d{2}-\d{2}", writer),
		"lint-package-no-std Cargo writer requires a dated nightly")
	require(writer == runner,
		"lint-package-no-std Cargo writer and runner use different toolchains")


def worktree_checks(root, development):
	subprocess.run([sys.executable, "-B", str(root / "ci/hygiene.py"), "--repo", str(root)],
		cwd=root, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, check=True)
	evaluate(root, development=development)


def static_phase(root, development):
	sys.path.insert(0, str(root / "tools/column"))
	from child_result import source
	started = time.monotonic()
	result = {"status": "FAIL", "phase": "static", "publication_eligible": False}
	try:
		result["candidate"] = git(root, "rev-parse", "HEAD").strip()
		result["source"] = source(root)
		census(root)
		python_list(root)
		nightly_lint(root)
		worktree_checks(root, development)
		require(result["candidate"] == git(root, "rev-parse", "HEAD").strip()
			and result["source"] == source(root), "source changed during static checks")
		result["status"] = "PASS"
	except subprocess.CalledProcessError as error:
		result["error"] = error.stdout or str(error)
	except (HistoryError, KeyError, OSError, ValueError) as error:
		result["error"] = str(error)
	result["seconds"] = time.monotonic() - started
	print(json.dumps(result, indent=2))
	return result["status"] != "PASS"


def main():
	parser = argparse.ArgumentParser(description=__doc__)
	parser.add_argument("--repo", type=Path, default=Path(__file__).resolve().parents[1])
	parser.add_argument("--static", action="store_true", help="run source checks before any compilation")
	parser.add_argument("--development", action="store_true", help="check an unsigned implementation or worktree")
	args = parser.parse_args()
	root = Path(git(args.repo, "rev-parse", "--show-toplevel").strip())
	if args.static:
		return static_phase(root, args.development)
	guard = ["cargo", "run", "--locked", "--quiet"]
	if route := os.environ.pop("RNX_FINAL_GUARD_ROUTE", None):
		guard = [os.environ.pop("RNX_FINAL_GUARD_CONTROLLER"), "build-cargo", route, *guard]
	else:
		guard.extend(["--target-dir", str(root / "target/execute-guard")])
	subprocess.run([*guard, "--manifest-path", str(root / "ci/execute_guard/Cargo.toml"), "--", str(root)], cwd=root, check=True)

	subprocess.run([sys.executable, "-B", str(root / "ci/hygiene.py"), "--repo", str(root)], cwd=root, check=True)
	subprocess.run([sys.executable, "-B", "-m", "unittest", "discover", "-s", str(root / "ci"), "-p", "test_hygiene.py"], cwd=root, check=True)
	subprocess.run([sys.executable, "-B", "-m", "unittest", "discover", "-s", str(root / "ci"),
		"-p", "test_commit_subjects.py"], cwd=root, check=True)
	subprocess.run([sys.executable, "-B", "-m", "unittest", "discover", "-s", str(root / "ci"), "-p", "test_archive_data.py"], cwd=root, check=True)
	subprocess.run([sys.executable, "-B", "-m", "unittest", "discover", "-s", str(root / "ci"), "-p", "test_history_ids.py"], cwd=root, check=True)
	subprocess.run([sys.executable, "-B", "-m", "unittest", "discover", "-s", str(root / "ci"), "-p", "test_disk_space.py"], cwd=root, check=True)
	subprocess.run([sys.executable, "-B", "-m", "unittest", "discover", "-s", str(root / "ci"), "-p", "test_disk_launchers.py"], cwd=root, check=True)

	subjects = [sys.executable, "-B", str(root / "ci/commit_subjects.py"), "--repo", str(root)]
	if args.development or os.environ.get("RNX_FINAL_DEVELOPMENT") == "1":
		subjects.append("--development")
	subprocess.run(subjects, cwd=root, check=True)
	return 0


if __name__ == "__main__":
	sys.exit(main())
