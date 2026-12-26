#!/usr/bin/python3 -I
"""OptiCharge desktop app and CLI. Only the installed helper needs privilege."""
import os
from pathlib import Path
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import control

HELPER = "/usr/lib/opticharge/control.py"
CSS = b"""
.duo {background: #f2f5f6; color: #102f39;}
.duo .brand {font-size: 21px; font-weight: 800; letter-spacing: -0.6px;}
.duo .hero {background: #102e37; color: white; border-radius: 18px; padding: 21px 24px;}
.duo .hero .big {font-size: 42px; font-weight: 800; letter-spacing: -1.8px;}
.duo .hero .mint {color: #6fedc9; font-weight: bold;}
.duo .hero .small {color: #d2e1e5; font-size: 13px;}
.duo progressbar trough, .duo progressbar progress {background: #37535c; border: 0; min-height: 9px; border-radius: 9px;}
.duo progressbar progress {background: #6fedc9;}
.duo .title {font-size: 17px; font-weight: bold;}
.duo .hint {font-size: 13px; color: #45626e;}
.duo scale trough {min-height: 8px; background: #d3e2e2; border-radius: 12px;}
.duo scale highlight {background: #006b61; border-radius: 12px;}
.duo .amount {color: #006b61;color: #006b61;}
.duo .amount {font-size: 21px; font-weight: 800;}
.duo .primary {background: #006b61; color: white; border-radius: 10px; padding: 11px 20px; font-weight: bold;}
.duo .primary:hover {background: #00574e;}
.duo .primary:disabled {opacity: 0.55;}
.duo .plain {color: #006b61; font-weight: bold;}
.duo .plain:disabled {color: #72888c;}
.duo .warning {color: #994614;}
"""


def command(action):
    args = [HELPER, action]
    return args if os.geteuid() == 0 else ["/usr/bin/pkexec"] + args


def gtk_modules():
    import gi
    gi.require_version("Gtk", "4.0")
    from gi.repository import Gtk, Gdk, GLib
    return Gtk, Gdk, GLib


class Window:
    def __init__(self, app):
        Gtk, Gdk, GLib = gtk_modules()
        self.Gtk, self.GLib = Gtk, GLib
        self.win = Gtk.ApplicationWindow(application=app, title="OptiCharge",
                                         default_width=488, resizable=False)
        self.win.add_css_class("duo")
        provider = Gtk.CssProvider()
        if hasattr(provider, "load_from_string"):
            provider.load_from_string(CSS.decode())
        else:
            provider.load_from_data(CSS)
        Gtk.StyleContext.add_provider_for_display(Gdk.Display.get_default(), provider, 600)
        self.busy = False
        self.d = {}
        self.selected = ""
        self.flash = ""
        def box(parent=None, gap=8, vertical=False):
            b = Gtk.Box(orientation=Gtk.Orientation.VERTICAL if vertical else Gtk.Orientation.HORIZONTAL,
                        spacing=gap)
            if parent is not None:
                parent.append(b)
            return b
        def label(parent, s, style="", expand=False):
            w = Gtk.Label(label=s, xalign=0, hexpand=expand)
            if style:
                w.add_css_class(style)
            parent.append(w)
            return w
        def button(parent, title, func, primary=False):
            b = Gtk.Button(label=title)
            b.add_css_class("primary" if primary else "plain")
            if not primary:
                b.add_css_class("flat")
            b.connect("clicked", func)
            parent.append(b)
            return b
        body = box(None, 10, True)
        self.win.set_child(body)
        body.set_margin_top(14)
        body.set_margin_bottom(20)
        body.set_margin_start(22)
        body.set_margin_end(22)
        top = box(body)
        top.append(Gtk.Image.new_from_icon_name("opticharge"))
        label(top, "OptiCharge", "brand", True)
        button(top, "Diagnostics", self.details)
        card = box(body, 11, True)
        card.add_css_class("hero")
        charge = box(card)
        self.level = label(charge, "", "big", True)
        self.status = label(charge, "", "mint")
        self.meter = Gtk.ProgressBar()
        card.append(self.meter)
        info = box(card)
        self.limit = label(info, "", "small", True)
        self.health = label(info, "", "small")
        row = box(body)
        label(row, "Daily limit", "title", True)
        self.amount = label(row, "", "amount")
        self.slider = Gtk.Scale.new_with_range(Gtk.Orientation.HORIZONTAL, 40, 100, 1)
        self.slider.set_draw_value(False)
        self.slider.set_round_digits(0)
        for mark in (40, 60, 80, 100):
            self.slider.add_mark(mark, Gtk.PositionType.BOTTOM, str(mark) + "%")
        body.append(self.slider)
        self.slider.connect("value-changed", self.pick)
        line = box(body)
        self.plan_label = label(line, "", "hint", True)
        self.toggle = button(line, "Pause", self.toggle_plan)
        label(body, "Automatic checks require AC power and 50–70% charge.", "hint")
        row = box(body)
        label(row, "One-time charge", "title", True)
        self.once80 = button(row, "80%", lambda b: self.submit("once80"))
        self.once100 = button(row, "100%", lambda b: self.submit("once100"))
        self.note = label(body, "", "hint")
        self.note.set_wrap(True)
        self.note.set_max_width_chars(45)
        self.note.set_size_request(-1, 48)
        bottom = box(body)
        self.cancel = button(bottom, "Return to daily limit", lambda b: self.submit(self.d["pref"]))
        box(bottom).set_hexpand(True)
        self.apply_btn = button(bottom, "Apply limit", lambda b: self.submit(self.selected), True)
        self.win.connect("close-request", lambda w: self.busy)
        self.refresh()
        self.timer = GLib.timeout_add_seconds(6, self.refresh)

    def toggle_plan(self, button):
        self.submit("pause" if self.d["plan"].get("auto") else "auto")

    def pick(self, slider):
        self.selected = str(round(slider.get_value()))
        self.amount.set_text(self.selected + "%")
        self.flash = ""
        self.style()

    def refresh(self):
        d = control.inspect()
        if self.d != d:
            self.flash = ""
        initial = not self.d or self.d["problem"] or self.d["pref"] != d["pref"]
        self.d = d
        self.level.set_text(d["level"] + "%" if d["level"] else "—")
        self.status.set_text(d["status"])
        self.meter.set_fraction(int(d["level"] or "0") / 100)
        self.limit.set_text("Driver limit   " + control.percent(d["limit"]))
        self.health.set_text("Est. health   " + d["health"])
        if initial:
            self.slider.set_value(int(d["pref"] or "60"))
            self.pick(self.slider)
        self.style()
        return True

    def style(self):
        d = self.d
        disabled = self.busy or bool(d["problem"])
        self.slider.set_sensitive(not disabled)
        self.apply_btn.set_sensitive(bool(self.selected) and not disabled)
        self.apply_btn.set_label("Applying…" if self.busy else "Save daily limit")
        self.plan_label.set_text(control.schedule_text(d["plan"]))
        self.toggle.set_label("Pause" if d["plan"].get("auto") else "Resume")
        self.toggle.set_sensitive(bool(d["pref"]) and not disabled)
        self.cancel.set_visible(bool(d["trip"]))
        self.cancel.set_sensitive(not disabled)
        for b, target in ((self.once80, 80), (self.once100, 100)):
            b.set_sensitive(bool(d["pref"]) and not disabled and bool(d["level"])
                            and int(d["pref"]) < target and int(d["level"]) < target)
        mismatch = d["pref"] and d["limit"] != (d["trip"] or d["pref"])
        warning = d["problem"] or mismatch
        if warning:
            self.note.add_css_class("warning")
        else:
            self.note.remove_css_class("warning")
        if d["problem"]:
            text = d["problem"]
        elif mismatch:
            text = "The driver limit differs from your saved setting. Check for another charging utility."
        elif self.flash:
            text = self.flash
        elif d["trip"]:
            text = "Charging to " + d["trip"] + "% once. Returns to " + d["pref"] + "% at the target, on unplug or after restart."
        elif self.selected not in ("40", "60", "80", "100"):
            text = "Some ASUS models ignore custom limits. Check where charging actually stops."
        elif d["pref"] and self.selected == d["pref"]:
            text = "A missed check skips that cycle. One-time charges are available whenever you need extra runtime."
        else:
            text = "Save to use this limit every day. Choose 60% if you mostly work plugged in."
        self.note.set_text(text)

    def message(self, title, text):
        popup = self.Gtk.MessageDialog(transient_for=self.win, modal=True, text=title,
                                       secondary_text=text, buttons=self.Gtk.ButtonsType.CLOSE)
        popup.connect("response", lambda w, response: w.destroy())
        popup.present()

    def details(self, *_):
        self.message("Diagnostics", control.report(control.inspect()) +
                     "\n\nUse one charge manager at a time. Test from below your limit and watch where charging stops.")

    def submit(self, value):
        if self.busy or self.d["problem"] or value not in control.ACTIONS:
            return
        self.busy = True
        self.style()
        try:
            p = subprocess.Popen(command(value), stdout=subprocess.PIPE,
                                 stderr=subprocess.PIPE, text=True, errors="replace")
        except OSError as exc:
            self.busy = False
            self.style()
            self.message("Could not start helper", str(exc))
            return
        def finish():
            if p.poll() is None:
                return True
            out, err = p.communicate()
            self.busy = False
            self.refresh()
            if p.returncode:
                self.message("Limit not confirmed", err.strip() or "Authentication cancelled.")
            else:
                self.flash = "" if self.d["trip"] else out.strip() + "  " + control.schedule_text(self.d["plan"])
                self.style()
            return False
        self.GLib.timeout_add(150, finish)


def main(args):
    if args == ["status"]:
        print(control.report(control.inspect()))
        return 0
    if len(args) == 1 and args[0] in control.ACTIONS:
        return subprocess.call(command(args[0]))
    if args:
        print("Usage: opticharge [status | 40..100 | once80 | once100 | pause | auto | off]")
        return 0 if args in (["-h"], ["--help"]) else 2
    Gtk, _, _ = gtk_modules()
    app = Gtk.Application(application_id="io.local.OptiCharge")
    def activate(application):
        win = application.get_active_window()
        if win is None:
            win = Window(application).win
        win.present()
    app.connect("activate", activate)
    return app.run([sys.argv[0]])


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
