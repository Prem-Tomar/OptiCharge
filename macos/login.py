# SPDX-License-Identifier: GPL-3.0-only
"""Opt in to starting the menu at login, or remove its per-user login entry."""
import plistlib
import sys
from pathlib import Path

if sys.platform != "darwin" or sys.argv[1:] not in (["enable"], ["disable"]):
    sys.exit("On macOS run python3 macos/login.py enable or disable.")
base = Path(__file__).resolve().parent
label = "io.opticharge.menu"
entry = Path.home() / "Library/LaunchAgents" / (label + ".plist")
if sys.argv[1] == "disable":
    entry.unlink(missing_ok=True)
    print("Disabled for the next login. Quit the current menu separately.")
else:
    python = base / ".venv/bin/python"
    if not python.is_file() or not (base.parent / "target/release/opticharge-core").is_file():
        sys.exit("Run sh macos/run.sh first.")
    entry.parent.mkdir(parents=True, exist_ok=True)
    entry.write_bytes(plistlib.dumps({"Label": label, "RunAtLoad": True,
                                       "ProgramArguments": [str(python), str(base / "opticharge.py")]}))
    print("OptiCharge will open at the next login. Keep the source directory in place.")
