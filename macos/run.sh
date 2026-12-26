#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-only
set -eu
cd "$(dirname "$0")/.."
[ "$(uname)" = Darwin ] || { echo "Run this on macOS." >&2; exit 1; }
cargo build --release --locked --offline
python3 -m venv macos/.venv
macos/.venv/bin/python -m pip install -r macos/requirements.txt
exec macos/.venv/bin/python macos/opticharge.py
