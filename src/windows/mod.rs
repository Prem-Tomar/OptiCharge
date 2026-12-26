// SPDX-License-Identifier: GPL-3.0-only
mod setup;
mod ui;
mod wmi;
use crate::{
    engine::{self, Battery, Device, State},
    preference, Result,
};
use std::{
    fs,
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    ptr::{null, null_mut},
};
use windows_sys::{
    core::w,
    Win32::{
        Storage::FileSystem::*,
        System::{Power::*, Registry::*, SystemInformation::GetTickCount64},
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};

pub struct System;
pub fn init() {
    unsafe {
        use windows::Win32::System::Com::*;
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        if std::env::args().nth(1).is_some_and(|s| {
            matches!(
                s.as_str(),
                "probe" | "status" | "--status" | "help" | "-h" | "--help" | "--version"
            )
        }) {
            use windows_sys::Win32::System::Console::*;
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn folder(id: u32) -> PathBuf {
    unsafe {
        let mut buf = [0u16; 260];
        assert_eq!(
            SHGetFolderPathW(null_mut(), id as i32, null_mut(), 0, buf.as_mut_ptr()),
            0
        );
        PathBuf::from(String::from_utf16_lossy(
            &buf[..buf.iter().position(|&c| c == 0).unwrap()],
        ))
    }
}
fn base() -> PathBuf {
    folder(CSIDL_PROGRAM_FILES).join("OptiCharge")
}
pub fn path() -> PathBuf {
    base().join("plan.json")
}
fn vendor() -> PathBuf {
    folder(CSIDL_COMMON_APPDATA)
        .join(r"ASUS\ASUS System Control Interface\AsusOptimization\customization.ini")
}
pub fn error(s: &str) {
    unsafe {
        MessageBoxW(null_mut(), wide(s).as_ptr(), w!("OptiCharge"), MB_ICONERROR);
    }
}
fn asus() -> bool {
    let mut data = [0u16; 128];
    let mut len = 256;
    unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("HARDWARE\\DESCRIPTION\\System\\BIOS"),
            w!("SystemManufacturer"),
            RRF_RT_REG_SZ,
            null_mut(),
            data.as_mut_ptr().cast(),
            &mut len,
        ) == 0
            && String::from_utf16_lossy(&data)
                .to_ascii_uppercase()
                .starts_with("ASUS")
    }
}
fn capacities() -> windows::core::Result<String> {
    let b = windows::Devices::Power::Battery::AggregateBattery()?.GetReport()?;
    Ok(engine::health(
        b.FullChargeCapacityInMilliwattHours()?.Value()? as i64,
        b.DesignCapacityInMilliwattHours()?.Value()? as i64,
    ))
}
fn config(path: &Path) -> Result<Vec<u8>> {
    for parent in path.ancestors() {
        let info = fs::symlink_metadata(parent)?;
        if info.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err("Redirected MyASUS path.".into());
        }
        if parent == path && (!info.is_file() || info.len() > 1_048_576) {
            return Err("Unexpected MyASUS file.".into());
        }
    }
    Ok(fs::read(path)?)
}
fn replace(file: &Path, expected: &[u8], bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    let guard = fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE)
        .open(file)?;
    if config(file)? != expected {
        return Err("MyASUS settings changed during update.".into());
    }
    let temp = file.with_extension(format!("opticharge-{}.tmp", std::process::id()));
    let mut output = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)?;
    let res = (|| -> Result<()> {
        output.write_all(bytes)?;
        output.sync_all()?;
        drop(output);
        let dest = wide(&file.to_string_lossy());
        let src = wide(&temp.to_string_lossy());
        if unsafe { ReplaceFileW(dest.as_ptr(), src.as_ptr(), null(), 0, null(), null()) } == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        Ok(())
    })();
    drop(guard);
    if res.is_err() {
        let _ = fs::remove_file(temp);
    }
    res
}
impl Device for System {
    fn battery(&self) -> Battery {
        let mut p = SYSTEM_POWER_STATUS::default();
        if unsafe { GetSystemPowerStatus(&mut p) } == 0
            || p.BatteryLifePercent > 100
            || p.BatteryFlag & 128 != 0
        {
            return Battery::default();
        }
        let ac = match p.ACLineStatus {
            0 => 0,
            1 => 1,
            _ => -1,
        };
        let level = p.BatteryLifePercent as i64;
        let status = if ac == 0 {
            "On battery"
        } else if p.BatteryFlag & 8 != 0 {
            "Charging"
        } else if level == 100 {
            "Full"
        } else if ac == 1 {
            "Plugged in"
        } else {
            "Unknown"
        };
        let limit = fs::read(vendor())
            .ok()
            .and_then(|d| preference::Preference::parse(&d).ok())
            .map(|p| p.value)
            .unwrap_or(0);
        Battery {
            level,
            ac,
            status: status.into(),
            limit,
            health: capacities().unwrap_or_else(|_| "Unavailable".into()),
            problem: if asus() {
                String::new()
            } else {
                "Monitoring only. ASUS system support required.".into()
            },
        }
    }
    fn boot(&self) -> String {
        (engine::now() - unsafe { GetTickCount64() as i64 } / 1000).to_string()
    }
    fn set(&self, n: i64) -> Result<()> {
        if !asus() {
            return Err("ASUS system required.".into());
        }
        let ctl = wmi::Controller::open()?;
        let f = vendor();
        if !f.try_exists()? {
            return ctl.set(n);
        }
        preference::sync(
            config(&f)?,
            n,
            |old, new| replace(&f, old, new),
            || ctl.set(n),
        )
    }
    fn original(&self, b: &Battery) -> i64 {
        b.limit
    }
    fn reassert(&self, b: &Battery, s: &State, t: i64) -> bool {
        b.ac == 1 && t.saturating_sub(s.applied) >= 600
    }
}
fn monitor() -> Result<()> {
    use std::{thread, time::Duration};
    let mut wait = true;
    while path().exists() {
        match engine::change(if wait { "restore" } else { "check" }) {
            Ok(()) => {
                let _ = fs::remove_file(base().join("last-error.txt"));
            }
            Err(e) => {
                let _ = engine::atomic(&base().join("last-error.txt"), e.to_string().as_bytes());
            }
        }
        wait = false;
        let mark = || fs::metadata(vendor()).and_then(|f| f.modified()).ok();
        let last = mark();
        for _ in 0..12 {
            thread::sleep(Duration::from_secs(5));
            if last != mark() {
                break;
            }
        }
    }
    Ok(())
}
pub fn entry(cmd: &str) -> Result<()> {
    match cmd {
        "" | "tray" | "--tray" | "--ui-test" => ui::run(cmd),
        "probe" => {
            wmi::Controller::open()?;
            println!("ASUS charge control advertised. No limit was written.");
            Ok(())
        }
        "monitor" if setup::installed_binary() => monitor(),
        "uninstall" if unsafe { IsUserAnAdmin() } != 0 => setup::uninstall(),
        "uninstall" => setup::request("uninstall"),
        _ => {
            let (a, n) = engine::action(cmd)?;
            if unsafe { IsUserAnAdmin() } == 0 {
                return setup::request(cmd);
            }
            if !setup::installed_binary() && a == "save" {
                return setup::install(n);
            }
            if !setup::installed_binary() {
                return Err("Use the installed OptiCharge app to manage the existing plan.".into());
            }
            engine::change(cmd)?;
            if a == "save" {
                setup::start_monitor()?
            }
            Ok(())
        }
    }
}
