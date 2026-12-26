# SPDX-License-Identifier: GPL-3.0-only
"""Adapt the numeric Rust policy protocol to the original OptiCharge state file."""
import json
import os
from pathlib import Path
import random
import subprocess
import time

HERE = Path(__file__).resolve().parent
ENGINE = "opticharge-core.exe" if os.name == "nt" else "opticharge-core"
CORE = (HERE.parent / "target" / "release" / ENGINE if HERE.name == "shared"
        else HERE / ENGINE)
LIMITS = tuple(str(n) for n in range(40, 101))


def decide(old, action, now, boot, online, level, status):
    if action == "off":
        return {}, "100"
    if not old and action not in LIMITS:
        raise ValueError("Save a daily limit first.")
    s = old.copy() if old else dict(base="60", due=0, full=0, boost="", end=0,
                                    boot="", auto=True, connected=False)
    if action in LIMITS:
        name, value = "save", int(action)
    elif action in ("once80", "once100"):
        name, value = "once", int(action[4:])
    else:
        name = {"auto": "resume", "pause": "pause", "restore": "check",
                "reconcile": "check", "cancel": "cancel"}[action]
        value = 0
    args = [name, value, now, random.randint(15, 25), -1 if level is None else level,
            -1 if online is None else int(online), int(status == "Full"),
            int(boot == s["boot"]) if boot else -1, s["base"], int(s["auto"]),
            s["due"], s["full"], s["boost"] or 0, s["end"], int(s["connected"])]
    result = subprocess.run([str(CORE), *map(str, args)], text=True, capture_output=True,
                            timeout=10, creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
    if result.returncode:
        raise ValueError(result.stderr.strip() or "Charging decision failed.")
    data = json.loads(result.stdout)
    target = str(data["target"])
    if target not in LIMITS:
        raise ValueError("Invalid target.")
    s.update(base=str(data["base"]), auto=data["auto"], due=data["due"], full=data["full"],
             boost=str(data["boost"] or ""), end=data["expiry"], connected=data["connected"],
             boot=boot if data["boost"] else "")
    if data["event"]:
        goal = abs(data["event"])
        word = "started" if data["event"] > 0 else "skipped"
        reading = str(level)+"%" if level is not None else "unknown level"
        s["result"] = (time.strftime("%d %b %Y", time.localtime(now)) +
                       f"  {goal}% {word} at {reading}" + (" on AC" if online else " without AC"))
    return s, target


def new_plan(now, base):
    return decide({}, base, now, "", None, None, "Unknown")[0]
