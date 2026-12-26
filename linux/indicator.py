#!/usr/bin/python3 -I
"""Unprivileged Ubuntu top-bar menu. Charge changes are handled through pkexec."""
from pathlib import Path
import subprocess
import sys
import gi
gi.require_version("Gtk", "3.0")
gi.require_version("AyatanaAppIndicator3", "0.1")
from gi.repository import AyatanaAppIndicator3 as AppIndicator, GLib, Gtk
sys.path.insert(0, str(Path(__file__).resolve().parent))
import control


class Indicator:
    def __init__(self):
        self.pending = False
        self.icon = AppIndicator.Indicator.new("opticharge", "opticharge",
                    AppIndicator.IndicatorCategory.HARDWARE)
        self.menu = Gtk.Menu()
        def item(title, action=None):
            button = Gtk.MenuItem.new_with_label(title)
            if action:
                button.connect("activate", action)
            else:
                button.set_sensitive(False)
            self.menu.append(button)
            return button
        self.status = item("OptiCharge")
        self.next = item("Schedule")
        self.menu.append(Gtk.SeparatorMenuItem())
        self.full = item("Charge to full now", lambda *_: self.run("once100"))
        self.eighty = item("Charge to 80% once", lambda *_: self.run("once80"))
        self.normal = item("Return to daily limit", lambda *_: self.run(self.base))
        self.menu.append(Gtk.SeparatorMenuItem())
        item("Open OptiCharge", lambda *_: subprocess.Popen(["/usr/bin/opticharge"]))
        self.menu.show_all()
        self.icon.set_menu(self.menu)
        self.icon.set_status(AppIndicator.IndicatorStatus.ACTIVE)
        self.refresh()
        GLib.timeout_add_seconds(15, self.refresh)

    def refresh(self):
        d = control.inspect()
        self.base = d["pref"]
        self.status.set_label("OptiCharge   ·   " + (d["level"] or "—") + "%   ·   Limit " +
                              control.percent(d["limit"]))
        self.next.set_label(control.schedule_text(d["plan"]))
        ready = bool(self.base and d["level"] and not d["problem"] and not self.pending)
        for b, target in ((self.full, 100), (self.eighty, 80)):
            b.set_sensitive(ready and int(self.base) < target and int(d["level"]) < target
                            and d["trip"] != str(target))
        self.normal.set_sensitive(ready and bool(d["trip"]))
        return True

    def run(self, action):
        if self.pending or not action:
            return
        self.pending = True
        self.refresh()
        p = subprocess.Popen(["/usr/bin/opticharge", action], stdout=subprocess.PIPE,
                             stderr=subprocess.PIPE, text=True, errors="replace")
        def done():
            if p.poll() is None:
                return True
            out, err = p.communicate()
            self.pending = False
            self.refresh()
            if p.returncode:
                popup = Gtk.MessageDialog(buttons=Gtk.ButtonsType.CLOSE, text="OptiCharge",
                                          secondary_text=err.strip() or "Authentication cancelled.")
                popup.connect("response", lambda w, response: w.destroy())
                popup.show_all()
            return False
        GLib.timeout_add(200, done)


if __name__ == "__main__":
    app = Indicator()
    Gtk.main()
