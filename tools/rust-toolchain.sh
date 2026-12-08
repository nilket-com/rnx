#!/bin/sh
# Print only the exact stable channel. A caller may supply a Git blob on stdin.
exec /usr/bin/python3 -I -B -S -c '
import re
import sys
import tomllib
with open(sys.argv[1], "rb") as pin:
    channel = tomllib.load(pin)["toolchain"]["channel"]
if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", channel):
    raise SystemExit("expected an exact stable Rust channel")
print(channel)
' "${1:-/dev/stdin}"
