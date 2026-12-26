"""Construct the UI without presenting it or calling the privileged helper."""
from unittest.mock import patch
import opticharge

Gtk, Gdk, GLib = opticharge.gtk_modules()
assert Gdk.Display.get_default(), "A running display is required"
app = Gtk.Application(application_id="io.local.OptiChargeTest")
app.register(None)
with patch("opticharge.subprocess.Popen", side_effect=AssertionError("Unexpected helper call")):
    view = opticharge.Window(app)
    assert not view.d["problem"], view.d["problem"]
    print(view.level.get_text(), view.limit.get_text(), view.health.get_text())
    for choice in ("40", "60", "71", "80", "100"):
        view.slider.set_value(int(choice))
        assert view.selected == choice
        assert view.apply_btn.get_sensitive()
    unsupported = dict(view.d, problem="No battery available")
    with patch("opticharge.control.inspect", return_value=unsupported):
        view.refresh()
        assert not view.apply_btn.get_sensitive()
    view.refresh()
    assert view.apply_btn.get_sensitive()
    GLib.source_remove(view.timer)
    view.win.destroy()
    print("GTK checks passed")
