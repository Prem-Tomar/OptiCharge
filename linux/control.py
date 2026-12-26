#!/usr/bin/python3 -I
"""OptiCharge hardware discovery and restricted administrative commands."""
import os
import random
import json
from pathlib import Path
import platform
import sys
import tempfile
import time

POWER = Path("/sys/class/power_supply")
DMI = Path("/sys/class/dmi/id")
STATE = Path("/var/lib/opticharge/limit")
BOOT = Path("/proc/sys/kernel/random/boot_id")
ATTRIBUTE = "charge_control_end_threshold"
LIMITS = tuple(str(n) for n in range(40, 101))
ACTIONS = (*LIMITS, "once80", "once100", "off", "pause", "auto")
DAY = 86400


def read(path):
    try:
        return path.read_text(encoding="utf-8", errors="replace").strip()
    except OSError:
        return ""


def percent(value):
    if value == "0":
        return "Off"
    return value + "%" if value else "Unknown"


def valid(value):
    return value.isascii() and value.isdigit() and len(value) <= 3 and int(value) <= 100


def saved():
    try:
        s = json.loads(read(STATE))
        if (isinstance(s, dict) and s["base"] in LIMITS and type(s["due"]) is int
                and type(s["full"]) is int and 0 < s["due"] <= s["full"] < 32503680000
                and s["boost"] in ("", "80", "100")
                and type(s["end"]) is int and isinstance(s["boot"], str)
                and type(s["auto"]) is bool and type(s["connected"]) is bool):
            return s
    except (ValueError, KeyError, TypeError):
        pass
    return {}


HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "shared" if HERE.name == "linux" else HERE))
from policy import decide, new_plan


def schedule_text(s):
    if not s:
        return "Choose a daily limit to start smart charging."
    if not s["auto"]:
        return "Automatic top-ups paused"
    if int(s["base"]) == 100:
        return "Daily limit is already 100%."
    def date(stamp):
        return time.strftime("%d %b %Y", time.localtime(stamp))
    if s["due"] < s["full"] and int(s["base"]) < 80 and time.time() < s["full"]:
        return "80%   " + date(s["due"]) + "     ·     100%   " + date(s["full"])
    return "100%   " + date(s["full"])


def mains():
    values = [read(p / "online") for p in POWER.glob("*") if read(p / "type") == "Mains"]
    if "1" in values:
        return True
    if values and all(v == "0" for v in values):
        return False
    return None


def inspect():
    vendor = read(DMI / "sys_vendor")
    model = read(DMI / "product_name")
    batteries = [p for p in sorted(POWER.glob("BAT*"))
                 if read(p / "type") == "Battery" and read(p / "present") != "0"
                 and read(p / "scope") != "Device"]
    battery = batteries[0] if len(batteries) == 1 else None
    def field(key):
        return read(battery / key) if battery else ""
    level = field("capacity")
    limit = field(ATTRIBUTE)
    problem = ""
    if not vendor.upper().startswith("ASUS"):
        problem = "This utility requires an ASUS laptop running Linux directly."
    elif not batteries:
        problem = "No internal battery found. Check again after Ubuntu starts."
    elif battery is None:
        problem = "Multiple batteries detected. Automatic selection is disabled."
    elif not (battery / ATTRIBUTE).is_file():
        problem = "No charge limit exposed. Check the ASUS driver and Ubuntu kernel."
    elif not valid(limit):
        problem = "Ubuntu could not read a valid charging limit."
    else:
        try:
            if not ((battery / ATTRIBUTE).stat().st_mode & 0o200):
                problem = "The kernel exposes a read-only charge limit."
        except OSError:
            problem = "Battery unavailable. Check again in a moment."
    health = ""
    for unit in ("energy", "charge"):
        full = field(unit + "_full")
        design = field(unit + "_full_design")
        if full.isdecimal() and design.isdecimal() and int(design) and int(full):
            health = str(round(100 * int(full) / int(design))) + "%"
            break
    plan = saved()
    return dict(model=model or "Unknown model", vendor=vendor, battery=battery,
                level=level if valid(level) else "", status=field("status") or "Unknown",
                health=health or "Unknown", limit=limit if valid(limit) else "",
                pref=plan.get("base", ""), trip=plan.get("boost", ""), plan=plan, problem=problem)


def report(d):
    return "\n".join([
        "OptiCharge 1.2  /  Compatibility report",
        "Model: " + d["model"], "Kernel: " + platform.release(),
        "asus_wmi: " + ("detected" if Path("/sys/module/asus_wmi").exists() else "not detected"),
        "Battery: " + (str(d["battery"]) if d["battery"] else "unavailable"),
        "Charge: " + (d["level"] + "%" if d["level"] else "Unknown") + " (" + d["status"] + ")",
        "Estimated health: " + d["health"],
        "Kernel limit: " + percent(d["limit"]),
        "Daily limit: " + (percent(d["pref"]) if d["pref"] else "No saved limit"),
        "One-time charge: " + (percent(d["trip"]) if d["trip"] else "none"),
        schedule_text(d["plan"]),
        "Automatic check: plugged in at 50–70% only. A missed check skips that cycle.",
        "Last automatic check: " + str(d["plan"].get("result", "none")),
        "Result: " + (d["problem"] or "Charge limit available. Test charging to confirm firmware support."),
    ])


def save(value):
    if not value:
        STATE.unlink(missing_ok=True)
        return
    with tempfile.NamedTemporaryFile(dir=STATE.parent, mode="w", delete=False) as f:
        tmp = Path(f.name)
        f.write(json.dumps(value, sort_keys=True) + "\n")
    try:
        tmp.chmod(0o644)
        tmp.replace(STATE)
    finally:
        tmp.unlink(missing_ok=True)


def apply(action):
    if action not in (*ACTIONS, "restore", "reconcile"):
        raise ValueError("Invalid charging command.")
    old = saved()
    if action in ("restore", "reconcile") and not old:
        return "No saved limit."
    d = inspect()
    if d["problem"]:
        raise ValueError(d["problem"])
    state, target = decide(old, action, int(time.time()), read(BOOT), mains(),
                           int(d["level"]) if d["level"] else None, d["status"])
    path = d["battery"] / ATTRIBUTE
    if action != "reconcile" or d["limit"] != target:
        write_limit(path, target)
    if old != state or action == "off":
        try:
            save(state)
        except OSError as exc:
            raise OSError("The driver limit changed but saving failed. " + str(exc)) from exc
    return "Driver reports " + target + "%."


def write_limit(path, target):
    # No O_CREAT. Only write an existing kernel attribute, never a supplied path.
    data = (target + "\n").encode("ascii")
    fd = os.open(path, os.O_WRONLY | os.O_TRUNC | getattr(os, "O_NOFOLLOW", 0))
    try:
        if os.write(fd, data) != len(data):
            raise OSError("Incomplete limit write.")
    finally:
        os.close(fd)
    if read(path) != target:
        raise ValueError("The driver did not confirm the limit. The saved preference was left unchanged.")


def main(args):
    if args == ["status"]:
        print(report(inspect()))
        return 0
    if len(args) != 1 or args[0] not in (*ACTIONS, "restore", "reconcile"):
        print("Usage: opticharge [status | 40..100 | once80 | once100 | pause | auto | off]", file=sys.stderr)
        return 2
    if os.geteuid() != 0:
        print("Administrator authentication is required.", file=sys.stderr)
        return 1
    import fcntl
    STATE.parent.mkdir(mode=0o755, exist_ok=True)
    with (STATE.parent / "lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        attempts = 15 if args[0] == "restore" else 1
        for n in range(attempts):
            try:
                result = apply(args[0])
                print(result)
                return 0
            except (OSError, ValueError):
                if n == attempts - 1:
                    raise
                time.sleep(1)


if __name__ == "__main__":
    try:
        sys.exit(main(sys.argv[1:]))
    except (ValueError, OSError) as error:
        print(error, file=sys.stderr)
        sys.exit(1)
