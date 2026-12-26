// SPDX-License-Identifier: GPL-3.0-only
use super::*;
use std::{env, os::windows::process::CommandExt, process::Command};
use windows_sys::Win32::{Foundation::CloseHandle, System::Threading::*};
const TASK: &str = "OptiCharge Battery Check";
fn exe() -> PathBuf {
    base().join("OptiCharge.exe")
}
pub fn installed_binary() -> bool {
    matches!((env::current_exe().and_then(|p|p.canonicalize()),exe().canonicalize()),(Ok(a),Ok(b)) if a==b)
}
fn confirm(s: &str) -> bool {
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(s).as_ptr(),
            w!("OptiCharge"),
            MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
        ) == IDYES
    }
}
pub fn request(cmd: &str) -> Result<()> {
    let installed = exe().is_file();
    if cmd == "uninstall" {
        if !installed || !confirm("Restore the previous limit (100% if unknown), remove the monitor and uninstall OptiCharge?"){return Ok(())}
    } else {
        let (method, n) = engine::action(cmd)?;
        if !installed && method != "save" {
            return Err("Save a daily limit first.".into());
        }
        if !path().exists() && method=="save" && !confirm(&format!("Use OptiCharge at your own risk. As the device owner, verify that charging stops at your limit.\n\nEnable a {n}% daily limit and scheduled charges? This installs a system task and sign-in tray, and keeps the MyASUS charging preference synchronized.")){return Ok(())}
    }
    let file = if installed {
        exe()
    } else {
        env::current_exe()?
    };
    let file = wide(&file.to_string_lossy());
    let arg = wide(cmd);
    let mut run = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: w!("runas"),
        lpFile: file.as_ptr(),
        lpParameters: arg.as_ptr(),
        nShow: SW_HIDE,
        ..Default::default()
    };
    // The elevated process reports its own errors. Wait so the UI can refresh immediately.
    unsafe {
        if ShellExecuteExW(&mut run) == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        WaitForSingleObject(run.hProcess, INFINITE);
        CloseHandle(run.hProcess);
    }
    Ok(())
}
fn utility(tool: &str, args: &[&str]) -> Result<()> {
    let status = Command::new(folder(CSIDL_SYSTEM).join(tool))
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{tool} {} failed ({status}).", args[0]).into())
    }
}
pub fn start_monitor() -> Result<()> {
    task("/Run")
}
fn task(op: &str) -> Result<()> {
    utility("schtasks.exe", &[op, "/TN", TASK])
}
fn delete_task() -> Result<()> {
    utility("schtasks.exe", &["/Delete", "/TN", TASK, "/F"])
}
const RUN: &str = r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Run";
fn remove_startup() -> Result<()> {
    utility("reg.exe", &["delete", RUN, "/v", "OptiCharge", "/f"])
}
fn definition(file: &str) -> String {
    let file = file.replace('&', "&amp;").replace('<', "&lt;");
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
<Triggers><BootTrigger/><TimeTrigger><Repetition><Interval>PT2M</Interval></Repetition><StartBoundary>2020-01-01T00:00:00</StartBoundary></TimeTrigger></Triggers>
<Principals><Principal id="System"><UserId>S-1-5-18</UserId><RunLevel>HighestAvailable</RunLevel></Principal></Principals>
<Settings><MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy><DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>false</StopIfGoingOnBatteries><StartWhenAvailable>true</StartWhenAvailable><ExecutionTimeLimit>PT0S</ExecutionTimeLimit></Settings>
<Actions Context="System"><Exec><Command>{file}</Command><Arguments>monitor</Arguments></Exec></Actions></Task>"#
    )
}
pub fn install(n: i64) -> Result<()> {
    if task("/Query").is_ok() || utility("reg.exe", &["query", RUN, "/v", "OptiCharge"]).is_ok() {
        return Err("Remove the previous OptiCharge startup entries first.".into());
    }
    wmi::Controller::open()?;
    let dir = base();
    fs::create_dir(&dir)
        .map_err(|e| format!("Cannot create a fresh OptiCharge installation. {e}"))?;
    let xml = dir.join("task.xml");
    let mut registered = false;
    let mut startup = false;
    let result = (|| -> Result<()> {
        fs::copy(env::current_exe()?, exe())?;
        let doc = definition(&exe().to_string_lossy());
        let data: Vec<u8> = std::iter::once(0xfeff)
            .chain(doc.encode_utf16())
            .flat_map(u16::to_le_bytes)
            .collect();
        fs::write(&xml, data)?;
        utility(
            "schtasks.exe",
            &["/Create", "/TN", TASK, "/XML", &xml.to_string_lossy()],
        )?;
        registered = true;
        utility(
            "reg.exe",
            &[
                "add",
                RUN,
                "/v",
                "OptiCharge",
                "/t",
                "REG_SZ",
                "/d",
                &format!("\"{}\" tray", exe().display()),
            ],
        )?;
        startup = true;
        engine::change(&n.to_string())
    })();
    let _ = fs::remove_file(xml);
    if let Err(e) = result {
        if startup {
            let _ = remove_startup();
        }
        if registered {
            delete_task()?;
        }
        let _ = fs::remove_file(dir.join("lock"));
        let _ = fs::remove_file(exe());
        let _ = fs::remove_dir(dir);
        return Err(e);
    }
    task("/Run")
}
pub fn uninstall() -> Result<()> {
    if !exe().is_file() {
        return Err("No native installation found.".into());
    }
    if path().exists() {
        engine::change("off")?;
    }
    let _ = task("/End");
    if task("/Query").is_ok() {
        delete_task()?;
    }
    if utility("reg.exe", &["query", RUN, "/v", "OptiCharge"]).is_ok() {
        remove_startup()?;
    }
    for name in ["last-error.txt", "lock"] {
        let _ = fs::remove_file(base().join(name));
    }
    if fs::remove_file(exe()).is_err() {
        for f in [exe(), base()] {
            if unsafe {
                MoveFileExW(
                    wide(&f.to_string_lossy()).as_ptr(),
                    null(),
                    MOVEFILE_DELAY_UNTIL_REBOOT,
                )
            } == 0
            {
                return Err(std::io::Error::last_os_error().into());
            }
        }
    } else {
        fs::remove_dir(base())?
    }
    Ok(())
}
