// SPDX-License-Identifier: GPL-3.0-only
use crate::{
    apple,
    engine::{self, Battery, Device},
    Result,
};
use objc2::{
    class, msg_send,
    runtime::{AnyObject, Bool, ClassBuilder, Sel},
    sel,
};
use std::{
    cell::Cell,
    ffi::CString,
    fs,
    path::{Path, PathBuf},
    process::Command,
    ptr::null_mut,
};

pub struct System;
fn library() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").expect("Missing home folder")).join("Library")
}
pub fn path() -> PathBuf {
    library().join("Application Support/OptiCharge/plan.json")
}
fn output(cmd: &str, args: &[&str]) -> Result<String> {
    let out = Command::new(cmd).args(args).output()?;
    if !out.status.success() {
        return Err(format!(
            "{cmd} failed. {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )
        .into());
    }
    Ok(String::from_utf8(out.stdout)?)
}
impl Device for System {
    fn battery(&self) -> Battery {
        output("/usr/sbin/ioreg", &["-a", "-r", "-c", "AppleSmartBattery"])
            .and_then(|s| apple::parse(&s))
            .unwrap_or_else(|e| Battery {
                problem: e.to_string(),
                ..Default::default()
            })
    }
    fn boot(&self) -> String {
        output("/usr/sbin/sysctl", &["-n", "kern.bootsessionuuid"])
            .unwrap_or_default()
            .trim()
            .into()
    }
    fn set(&self, n: i64) -> Result<()> {
        if !cfg!(target_arch = "aarch64") || !(40..=100).contains(&n) {
            return Err("Charging requires an Apple silicon MacBook and a 40–100% limit.".into());
        }
        let tool = ["/opt/homebrew/bin/batt", "/usr/local/bin/batt"]
            .into_iter()
            .find(|p| Path::new(p).is_file())
            .ok_or("Install and configure batt before enabling controls.")?;
        output(tool, &["limit", &n.to_string()])?;
        Ok(())
    }
}
fn login(enable: bool) -> Result<()> {
    let dir = library().join("LaunchAgents");
    let f = dir.join("io.opticharge.menu.plist");
    if !enable {
        if f.exists() {
            fs::remove_file(f)?;
        }
        return Ok(());
    }
    fs::create_dir_all(dir)?;
    let exe = std::env::current_exe()?
        .to_string_lossy()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    engine::atomic(&f,format!(r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict><key>Label</key><string>io.opticharge.menu</string>
<key>RunAtLoad</key><true/><key>ProgramArguments</key><array><string>{exe}</string><string>tray</string></array>
</dict></plist>"#).as_bytes())
}
pub fn entry(cmd: &str) -> Result<()> {
    match cmd {
        "login-on" | "login-off" => login(cmd == "login-on"),
        "" | "tray" => {
            let dir = path().parent().unwrap().to_owned();
            fs::create_dir_all(&dir)?;
            let lock = fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(false)
                .open(dir.join("menu.lock"))?;
            lock.try_lock()
                .map_err(|_| "OptiCharge is already running.")?;
            objc2::rc::autoreleasepool(|_| unsafe { menu() })
        }
        _ => engine::change(cmd),
    }
}

#[link(name = "AppKit", kind = "framework")]
extern "C" {}
type Obj = *mut AnyObject;
thread_local! {
    static MENU:Cell<Obj>=const{Cell::new(null_mut())};
    static SLIDER:Cell<Obj>=const{Cell::new(null_mut())};
}
unsafe fn ns(s: &str) -> Obj {
    let bytes = CString::new(s.replace('\0', " ")).unwrap();
    msg_send![class!(NSString),stringWithUTF8String:bytes.as_ptr()]
}
unsafe fn title(idx: isize, s: &str) {
    let item: Obj = msg_send![MENU.get(),itemAtIndex:idx];
    let _: () = msg_send![item,setTitle:ns(s)];
}
unsafe fn slider() -> i64 {
    let value: f64 = msg_send![SLIDER.get(), doubleValue];
    value.round() as i64
}
unsafe fn refresh(err: Option<String>) {
    let b = System.battery();
    let plan = engine::load(&path());
    let state = plan.as_ref().ok().and_then(|s| s.as_ref());
    title(
        0,
        &format!(
            "{}  ·  {}  ·  Health {}",
            engine::percent(b.level),
            b.status,
            b.health
        ),
    );
    title(
        1,
        &format!("Next checks (UTC)   {}", engine::schedule(state)),
    );
    let note = err.unwrap_or_else(|| match &plan {
        Ok(_) => engine::note(&b, state),
        Err(e) => e.to_string(),
    });
    title(2, &note);
    title(
        3,
        &format!(
            "Daily limit   {}%   ·   Saved   {}",
            slider(),
            state.map_or("—".into(), |s| engine::percent(s.p.base))
        ),
    );
    title(
        9,
        if state.is_some_and(|x| !x.p.auto) {
            "Resume schedule"
        } else {
            "Pause schedule"
        },
    );
}
extern "C-unwind" fn tick(_: &AnyObject, _: Sel, _: Obj) {
    unsafe {
        refresh(if path().is_file() {
            engine::change("check").err().map(|e| e.to_string())
        } else {
            None
        })
    }
}
extern "C-unwind" fn action(_: &AnyObject, _: Sel, sender: Obj) {
    unsafe {
        if sender == SLIDER.get() {
            title(3, &format!("Daily limit   {}%", slider()));
            return;
        }
        let tag: isize = msg_send![sender, tag];
        let saved = engine::load(&path()).unwrap_or_default();
        let limit = slider().to_string();
        let command = match tag {
            5 => &limit,
            6 => "once100",
            7 => "once80",
            8 => "cancel",
            9 => {
                if saved.is_some_and(|s| !s.p.auto) {
                    "auto"
                } else {
                    "pause"
                }
            }
            10 => "off",
            11 => {
                if saved.is_some_and(|s| s.p.boost != 0) {
                    if let Err(e) = engine::change("cancel") {
                        refresh(Some(e.to_string()));
                        return;
                    }
                }
                let app: Obj = msg_send![class!(NSApplication), sharedApplication];
                let _: () = msg_send![app,terminate:sender];
                return;
            }
            _ => return,
        };
        refresh(engine::change(command).err().map(|e| e.to_string()));
    }
}
// AppKit retains the menu and the menu retains its items and slider. The
// status item and callback target stay alive throughout the main run loop.
unsafe fn menu() -> Result<()> {
    let app: Obj = msg_send![class!(NSApplication), sharedApplication];
    let _: Bool = msg_send![app,setActivationPolicy:1isize];
    let mut builder =
        ClassBuilder::new(c"OptiChargeActions", class!(NSObject)).ok_or("Menu creation failed.")?;
    builder.add_method(sel!(activate:), action as extern "C-unwind" fn(_, _, _));
    builder.add_method(sel!(tick:), tick as extern "C-unwind" fn(_, _, _));
    let handler: Obj = msg_send![builder.register(), new];
    let bar: Obj = msg_send![class!(NSStatusBar), systemStatusBar];
    let status: Obj = msg_send![bar,statusItemWithLength:-1.0f64];
    let _: Obj = msg_send![status, retain];
    let button: Obj = msg_send![status, button];
    let _: () = msg_send![button,setTitle:ns("OC")];
    let menu: Obj = msg_send![class!(NSMenu), new];
    MENU.set(menu);
    let _: () = msg_send![menu,setAutoenablesItems:Bool::NO];
    let initial = engine::load(&path())
        .unwrap_or_default()
        .map_or(60, |s| s.p.base);
    let slider: Obj = msg_send![class!(NSSlider),sliderWithValue:initial as f64,minValue:40f64,maxValue:100f64,target:handler,action:sel!(activate:)];
    SLIDER.set(slider);
    let _: () = msg_send![slider,setContinuous:Bool::YES];
    let _: () = msg_send![slider,setFrameSize:Size{width:280.,height:30.}];
    for (i, label) in [
        "Battery",
        "Schedule",
        "Status",
        "Daily limit",
        "Slider",
        "Save daily limit",
        "Charge to full now",
        "Charge to 80% once",
        "Return to daily limit",
        "Pause schedule",
        "Disable control and request 100%",
        "Quit OptiCharge",
        "Use at your own risk. Verify where charging stops.",
    ]
    .iter()
    .enumerate()
    {
        let item: Obj =
            msg_send![menu,addItemWithTitle:ns(label),action:sel!(activate:),keyEquivalent:ns("")];
        let _: () = msg_send![item,setTag:i as isize];
        let _: () = msg_send![item,setTarget:handler];
        if i == 4 {
            let _: () = msg_send![item,setView:slider];
        } else if !(5..=11).contains(&i) {
            let _: () = msg_send![item,setEnabled:Bool::NO];
        }
    }
    let _: () = msg_send![status,setMenu:menu];
    let _: Obj = msg_send![class!(NSTimer),scheduledTimerWithTimeInterval:60f64,target:handler,selector:sel!(tick:),userInfo:null_mut::<AnyObject>(),repeats:Bool::YES];
    refresh(if path().is_file() {
        engine::change("restore").err().map(|e| e.to_string())
    } else {
        None
    });
    let _: () = msg_send![app, run];
    Ok(())
}
#[repr(C)]
struct Size {
    width: f64,
    height: f64,
}
// Both supported 64-bit architectures use doubles for CGFloat.
unsafe impl objc2::encode::Encode for Size {
    const ENCODING: objc2::encode::Encoding = objc2::encode::Encoding::Struct(
        "CGSize",
        &[
            objc2::encode::Encoding::Double,
            objc2::encode::Encoding::Double,
        ],
    );
}
