#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Apple silicon menu-bar adapter. Hardware operations go through a separate batt installation."""
import json
import os
from pathlib import Path
import platform
import plistlib
import subprocess
import sys
import tempfile
import time

HERE = Path(__file__).resolve().parent
if HERE.name == "macos":
    sys.path.insert(0, str(HERE.parent / "shared"))
from policy import decide, LIMITS

STATE = Path.home() / "Library/Application Support/OptiCharge/plan.json"
TOOLS = (Path("/opt/homebrew/bin/batt"), Path("/usr/local/bin/batt"))


def run(*args):
    p = subprocess.run(list(args), capture_output=True, timeout=8)
    if p.returncode:
        raise RuntimeError(p.stderr.decode(errors="replace").strip()[:220] or "Command failed.")
    return p.stdout


def parse_battery(raw):
    items = plistlib.loads(raw)
    if len(items) != 1:
        raise ValueError("Expected one internal MacBook battery.")
    b = items[0]
    level, maximum = int(b["CurrentCapacity"]), int(b["MaxCapacity"])
    if maximum <= 0 or not 0 <= level <= maximum:
        raise ValueError("Invalid battery capacity.")
    full, design = b.get("AppleRawMaxCapacity"), b.get("DesignCapacity")
    health = f"{100 * full / design:.1f}%" if full and design else "unavailable"
    state = "Full" if b.get("FullyCharged") else "Charging" if b.get("IsCharging") else "Idle"
    return round(100 * level / maximum), b.get("ExternalConnected"), state, health


def battery():
    return parse_battery(run("/usr/sbin/ioreg", "-a", "-r", "-c", "AppleSmartBattery"))


def set_limit(value):
    if value not in LIMITS:
        raise ValueError("Invalid charging limit.")
    if sys.platform != "darwin" or platform.machine() != "arm64":
        raise RuntimeError("Charging requires a compatible Apple silicon MacBook.")
    tool = next((p for p in TOOLS if p.is_file() and os.access(p, os.X_OK)), None)
    if not tool:
        raise RuntimeError("Install and configure the batt CLI to enable charging controls.")
    run(str(tool), "limit", value)


def save(plan):
    STATE.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(mode="w", dir=STATE.parent, delete=False) as f:
        json.dump(plan, f)
        temp = Path(f.name)
    try:
        temp.replace(STATE)
    finally:
        temp.unlink(missing_ok=True)


def load():
    if not STATE.is_file():
        return {}
    plan = json.loads(STATE.read_text())
    if not isinstance(plan, dict) or plan.get("base") not in LIMITS:
        raise ValueError("Invalid OptiCharge plan.")
    return plan


def update(action, old, reading, now, boot):
    if not old and action == "reconcile":
        return {}
    level, ac, status, _ = reading
    new, target = decide(old, action, now, boot, ac, level, status)
    if action != "reconcile" or target != old.get("requested") or old.get("session") != boot:
        set_limit(target)
    new.update(requested=target, session=boot)
    if new != old:
        save(new)
    return new


def menu_app():
    import rumps

    class Menu(rumps.App):
        def __init__(self):
            super().__init__("OptiCharge", title="OptiCharge", quit_button=None)
            self.plan = load()
            self.boot = run("/usr/sbin/sysctl", "-n", "kern.bootsessionuuid").decode().strip()
            self.info = rumps.MenuItem("Battery")
            self.next_check = rumps.MenuItem("Upcoming checks")
            self.message = rumps.MenuItem("Preview")
            self.slider = rumps.SliderMenuItem(value=int(self.plan.get("base", 60)),
                                               min_value=40, max_value=100,
                                               dimensions=(260, 22), callback=self.slide)
            self.apply = rumps.MenuItem("Save daily limit", callback=self.commit)
            self.pause = rumps.MenuItem("Pause automatic top-ups", callback=self.toggle)
            self.menu = [self.info, self.next_check, self.message, None, self.slider, self.apply,
                         self.pause, None,
                         rumps.MenuItem("Charge to full now", callback=lambda _: self.change("once100")),
                         rumps.MenuItem("Charge to 80% once", callback=lambda _: self.change("once80")),
                         rumps.MenuItem("Return to daily limit", callback=lambda _: self.change("cancel")),
                         None, rumps.MenuItem("Quit OptiCharge", callback=self.quit_app)]
            self.slide(self.slider)
            self.change("reconcile")
            self.timer = rumps.Timer(lambda _: self.change("reconcile"), 60)
            self.timer.start()

        def slide(self, slider):
            self.apply.title = f"Save daily limit at {round(slider.value)}%"

        def commit(self, _):
            self.change(str(round(self.slider.value)))

        def toggle(self, _):
            self.change("pause" if self.plan.get("auto", True) else "auto")

        def change(self, action):
            try:
                data = battery()
                level, ac, status, health = data
                self.title = f"OC {level}%"
                self.info.title = ("AC" if ac else "Battery") + f"  ·  {status}  ·  Health {health}"
                self.plan = update(action, self.plan, data, int(time.time()), self.boot)
                s = self.plan
                if not s:
                    self.next_check.title = "Preview only"
                    self.message.title = "Save a limit to begin"
                    return
                self.message.title = f"Daily {s['base']}%  ·  Requested {s['requested']}%"
                self.pause.title = "Pause automatic top-ups" if s["auto"] else "Resume automatic top-ups"
                def date(t):
                    return time.strftime("%d %b", time.localtime(t))
                first = f"80% {date(s['due'])}   ·   " if s["due"] < s["full"] else ""
                self.next_check.title = first + f"100% {date(s['full'])}" if s["auto"] else "Paused"
            except Exception as exc:
                self.message.title = str(exc)[:70]
                if action != "reconcile":
                    rumps.alert("OptiCharge", str(exc))

        def quit_app(self, _):
            if self.plan.get("boost"):
                self.change("cancel")
                if self.plan.get("boost"):
                    return
            rumps.quit_application()

    Menu().run()


if __name__ == "__main__":
    if sys.platform != "darwin":
        sys.exit("This interface requires macOS.")
    if sys.argv[1:] == ["--status"]:
        print(battery(), load())
    else:
        import fcntl
        STATE.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
        with (STATE.parent / "menu.lock").open("a") as lock:
            try:
                fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            except BlockingIOError:
                sys.exit("OptiCharge is already running.")
            menu_app()
