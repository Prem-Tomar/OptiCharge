// SPDX-License-Identifier: GPL-3.0-only
#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]
#[cfg(any(target_os = "macos", test))]
mod apple;
mod engine;
#[cfg(windows)]
#[path = "windows/mod.rs"]
mod platform;
#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod platform;
#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod platform;
mod policy;
#[cfg(any(windows, test))]
mod preference;
#[cfg(any(target_os = "linux", test))]
mod sysfs;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
use engine::Device;
fn run(command: &str) -> Result<()> {
    match command {
        "--help" | "help" | "-h" => {
            println!("opticharge [status|40..100|once80|once100|cancel|pause|auto|off|tray]")
        }
        "--version" => println!("OptiCharge {}", env!("CARGO_PKG_VERSION")),
        "status" | "--status" => println!(
            "{}",
            engine::summary(
                &platform::System.battery(),
                engine::load(&platform::path())?.as_ref()
            )
        ),
        _ => return platform::entry(command),
    }
    Ok(())
}
fn main() -> std::process::ExitCode {
    #[cfg(windows)]
    platform::init();
    let command = std::env::args().nth(1).unwrap_or_default();
    match run(&command) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("OptiCharge: {e}");
            #[cfg(windows)]
            if !matches!(
                command.as_str(),
                "monitor" | "probe" | "--ui-test" | "status" | "--status" | "check" | "restore"
            ) {
                platform::error(&e.to_string())
            }
            std::process::ExitCode::FAILURE
        }
    }
}
