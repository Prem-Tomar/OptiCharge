// SPDX-License-Identifier: GPL-3.0-only
use crate::{
    engine::{self, Battery, Device},
    sysfs::Sysfs,
    Result,
};
use std::{
    ffi::{c_char, c_void, CString},
    fs,
    path::{Path, PathBuf},
    process::Command,
    ptr::null_mut,
};
pub struct System;
pub fn path() -> PathBuf {
    "/var/lib/opticharge/limit".into()
}
fn power() -> Sysfs<'static> {
    Sysfs {
        power: Path::new("/sys/class/power_supply"),
        vendor: Path::new("/sys/class/dmi/id/sys_vendor"),
    }
}
impl Device for System {
    fn battery(&self) -> Battery {
        match power().inspect() {
            Ok((b, _)) => b,
            Err(e) => Battery {
                problem: e.to_string(),
                ..Default::default()
            },
        }
    }
    fn set(&self, n: i64) -> Result<()> {
        power().set(n)
    }
    fn boot(&self) -> String {
        fs::read_to_string("/proc/sys/kernel/random/boot_id")
            .unwrap_or_default()
            .trim()
            .into()
    }
}
pub fn entry(cmd: &str) -> Result<()> {
    match cmd {
        "" | "tray" => unsafe { desktop(cmd == "tray") },
        _ => {
            engine::action(cmd)?;
            if unsafe { geteuid() } == 0 {
                return engine::change(cmd);
            }
            let p = Command::new("/usr/bin/pkexec")
                .args(["/usr/bin/opticharge", cmd])
                .output()?;
            if !p.status.success() {
                return Err(format!(
                    "Could not apply setting. {}",
                    String::from_utf8_lossy(&p.stderr).trim()
                )
                .into());
            }
            Ok(())
        }
    }
}
// Opaque GTK objects stay owned by the widget tree until gtk_main returns.
// Callbacks are synchronous on that same thread. User data is never retained
// past the main loop and child controls are accessed only while the tree lives.
type Widget = *mut c_void;
type Text = *const c_char;
type Handler = unsafe extern "C" fn(Widget, Widget);
extern "C" {
    fn geteuid() -> u32;
}
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_init_check(argc: Widget, argv: Widget) -> i32;
    fn gtk_main();
    fn gtk_main_quit();
    fn gtk_window_new(kind: i32) -> Widget;
    fn gtk_window_set_title(w: Widget, title: Text);
    fn gtk_window_set_icon_name(w: Widget, name: Text);
    fn gtk_container_set_border_width(w: Widget, width: u32);
    fn gtk_container_add(w: Widget, child: Widget);
    fn gtk_box_new(orientation: i32, spacing: i32) -> Widget;
    fn gtk_label_new(label: Text) -> Widget;
    fn gtk_label_set_text(w: Widget, text: Text);
    fn gtk_label_set_line_wrap(w: Widget, on: i32);
    fn gtk_label_set_max_width_chars(w: Widget, n: i32);
    fn gtk_label_set_xalign(w: Widget, x: f32);
    fn gtk_scale_new_with_range(orientation: i32, min: f64, max: f64, step: f64) -> Widget;
    fn gtk_range_get_value(w: Widget) -> f64;
    fn gtk_range_set_value(w: Widget, value: f64);
    fn gtk_button_new_with_label(label: Text) -> Widget;
    fn gtk_menu_new() -> Widget;
    fn gtk_menu_item_new_with_label(label: Text) -> Widget;
    fn gtk_menu_shell_append(w: Widget, c: Widget);
    fn gtk_widget_set_name(w: Widget, name: Text);
    fn gtk_widget_get_name(w: Widget) -> Text;
    fn gtk_widget_show_all(w: Widget);
    fn gtk_widget_set_sensitive(w: Widget, sensitive: i32);
}
#[link(name = "gobject-2.0")]
extern "C" {
    fn g_signal_connect_data(
        w: Widget,
        name: Text,
        cb: Handler,
        data: Widget,
        destroy: Widget,
        flags: u32,
    ) -> u64;
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_timeout_add_seconds(
        seconds: u32,
        cb: unsafe extern "C" fn(Widget) -> i32,
        data: Widget,
    ) -> u32;
}
#[link(name = "ayatana-appindicator3")]
extern "C" {
    fn app_indicator_new(id: Text, icon: Text, category: i32) -> Widget;
    fn app_indicator_set_status(w: Widget, status: i32);
    fn app_indicator_set_menu(w: Widget, menu: Widget);
}
fn text(s: &str) -> CString {
    CString::new(s.replace('\0', " ")).unwrap()
}
struct Ui {
    info: Widget,
    note: Widget,
    slider: Widget,
    actions: Vec<(Widget, &'static str)>,
}
unsafe extern "C" fn refresh(data: Widget) -> i32 {
    let ui = &*data.cast::<Ui>();
    let b = System.battery();
    let plan = engine::load(&path());
    let state = plan.as_ref().ok().and_then(|x| x.as_ref());
    if !ui.info.is_null() {
        let details=format!("{}   ·   {}      Estimated health {}\nKernel limit {}    ·    Daily limit {}\nNext checks (UTC)   {}\n{}",engine::percent(b.level),b.status,b.health,engine::percent(b.limit),state.map_or("—".into(),|s|engine::percent(s.p.base)),engine::schedule(state),state.map_or("",|s|&s.last));
        gtk_label_set_text(ui.info, text(&details).as_ptr());
        let note = match &plan {
            Ok(_) => engine::note(&b, state),
            Err(e) => e.to_string(),
        };
        gtk_label_set_text(ui.note, text(&note).as_ptr());
    }
    for &(w, cmd) in &ui.actions {
        let can = match cmd {
            "open" | "exit" => true,
            _ if !b.problem.is_empty() || plan.is_err() => false,
            "save" => true,
            _ => state.is_some_and(|s| match cmd {
                "auto" => !s.p.auto,
                "pause" => s.p.auto,
                "cancel" => s.p.boost > 0,
                "once80" => b.level < 80 && s.p.base < 80,
                "once100" => b.level < 100 && s.p.base < 100,
                _ => true,
            }),
        };
        gtk_widget_set_sensitive(w, can as i32);
    }
    1
}
unsafe extern "C" fn invoke(w: Widget, data: Widget) {
    let ui = &*data.cast::<Ui>();
    let cmd = std::ffi::CStr::from_ptr(gtk_widget_get_name(w)).to_string_lossy();
    let limit;
    let action = match cmd.as_ref() {
        "exit" => return gtk_main_quit(),
        "open" => {
            let _ = Command::new("/usr/bin/opticharge").spawn();
            return;
        }
        "save" => {
            limit = (gtk_range_get_value(ui.slider).round() as i64).to_string();
            &limit
        }
        other => other,
    };
    let result = entry(action);
    refresh(data);
    if let Err(e) = result {
        if !ui.note.is_null() {
            gtk_label_set_text(ui.note, text(&e.to_string()).as_ptr());
        } else {
            eprintln!("{e}");
            let _ = Command::new("/usr/bin/opticharge").spawn();
        }
    }
}
unsafe extern "C" fn quit(_: Widget, _: Widget) {
    gtk_main_quit()
}
unsafe fn desktop(tray: bool) -> Result<()> {
    if gtk_init_check(null_mut(), null_mut()) == 0 {
        return Err("No graphical display.".into());
    }
    let mut ui = Ui {
        info: null_mut(),
        note: null_mut(),
        slider: null_mut(),
        actions: Vec::new(),
    };
    let data = (&raw mut ui).cast::<c_void>();
    let root = if tray {
        gtk_menu_new()
    } else {
        gtk_window_new(0)
    };
    let container = if tray {
        root
    } else {
        gtk_window_set_title(root, c"OptiCharge".as_ptr());
        gtk_window_set_icon_name(root, c"opticharge".as_ptr());
        gtk_container_set_border_width(root, 24);
        g_signal_connect_data(root, c"destroy".as_ptr(), quit, data, null_mut(), 0);
        let group = gtk_box_new(1, 12);
        gtk_container_add(root, group);
        let label = |s: &str| {
            let l = gtk_label_new(text(s).as_ptr());
            gtk_label_set_line_wrap(l, 1);
            gtk_label_set_max_width_chars(l, 54);
            gtk_label_set_xalign(l, 0.0);
            gtk_container_add(group, l);
            l
        };
        ui.info = label("");
        label("Daily limit (%)");
        ui.slider = gtk_scale_new_with_range(0, 40., 100., 1.);
        let saved = engine::load(&path()).unwrap_or_default();
        gtk_range_set_value(ui.slider, saved.map_or(60, |s| s.p.base) as f64);
        gtk_container_add(group, ui.slider);
        ui.note = label("");
        label("Use OptiCharge at your own risk. As the device owner, verify compatibility and check where charging stops.");
        group
    };
    for (cmd, label) in [
        ("open", "Open OptiCharge"),
        ("save", "Save daily limit"),
        ("once100", "Charge to full now"),
        ("once80", "Charge to 80% once"),
        ("cancel", "Return to daily limit"),
        ("pause", "Pause schedule"),
        ("auto", "Resume schedule"),
        ("off", "Disable control and request 100%"),
        ("exit", "Exit indicator"),
    ] {
        if (tray && matches!(cmd, "save" | "off")) || (!tray && matches!(cmd, "open" | "exit")) {
            continue;
        }
        let label = text(label);
        let (w, event) = if tray {
            let w = gtk_menu_item_new_with_label(label.as_ptr());
            gtk_menu_shell_append(container, w);
            (w, c"activate")
        } else {
            let w = gtk_button_new_with_label(label.as_ptr());
            gtk_container_add(container, w);
            (w, c"clicked")
        };
        gtk_widget_set_name(w, text(cmd).as_ptr());
        ui.actions.push((w, cmd));
        g_signal_connect_data(w, event.as_ptr(), invoke, data, null_mut(), 0);
    }
    if tray {
        let icon = app_indicator_new(c"opticharge".as_ptr(), c"opticharge".as_ptr(), 3);
        app_indicator_set_menu(icon, root);
        app_indicator_set_status(icon, 1);
    }
    refresh(data);
    gtk_widget_show_all(root);
    g_timeout_add_seconds(30, refresh, data);
    gtk_main();
    Ok(())
}
