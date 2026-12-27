# OptiCharge

> [!WARNING]
> **Use OptiCharge at your own risk.** As the device owner, you are responsible for checking compatibility and verifying that charging stops at the selected limit. Firmware or another power manager may ignore or override a request. OptiCharge is provided without warranty to the extent permitted by applicable law. See [GPLv3 sections 15–16](LICENSE).

**2.0.0-alpha.1 · GPL-3.0-only · [Download the prerelease](https://github.com/Prem-Tomar/OptiCharge/releases/tag/v2.0.0-alpha.1)**

OptiCharge sets a daily charging limit and offers temporary top-ups. The scheduler, hardware adapters and desktop interfaces are written in Rust. Each platform builds one executable. No Python, PowerShell runtime, embedded browser or cloud service is needed.

| Platform | Interface | Charging support |
| --- | --- | --- |
| [Windows x64](windows/README.md) | Win32 window and tray | Compatible ASUS WMI driver with synchronization of recognized MyASUS preferences |
| [Linux](linux/README.md) | GTK 3 and Ayatana AppIndicator | Single ASUS system battery with a writable charge_control_end_threshold |
| [macOS](macos/README.md) | Native AppKit menu bar | Experimental Apple silicon support via a separately configured [batt](https://github.com/charlie0129/batt) installation |

## Getting started

The prerelease includes an unsigned Windows x64 ZIP, a Debian/Ubuntu amd64 package and the full source. macOS requires a local build. Hardware enforcement and charging while powered off still need verification on each device.

Run `opticharge status` for a read-only report. A fresh profile opens in preview with a suggested **60%** daily limit. Move the slider between 40% and 100% and save only when ready to enable control. Avoid using multiple charge managers at once. A saved setting is a request to the platform. Check actual charging behavior.

**Estimated health** is the reported full-charge capacity divided by the battery's design capacity. It can exceed 100% and is independent of the current charge level.

## Schedule

- The first save starts a 45-day cycle. One 80% check occurs on a randomly chosen day from 15 through 25. A 100% check occurs on day 45, starting the next cycle. Dates are shown in UTC.
- Automatic checks require AC power, a charge between **50% and 70% inclusive**, and a target above the daily limit. A skipped event stays skipped. Returning to the range does not trigger a retry.
- Time off or asleep counts. The next available check handles an overdue event. A due full check supersedes a missed 80% check.
- While the computer is off, firmware controls charging. A temporary 80% or 100% limit may stay active until the system starts again. Choose **Return to daily limit** before shutdown if you want to end a top-up early.
- Choose **Charge to full now** or **Charge to 80% once** to bypass the calendar and eligibility window. The target must exceed both current charge and the daily limit.
- The daily limit returns on detection of the target, unplugging after connection, a reboot, a 12-hour timeout or cancellation. A lower limit does not force the battery to discharge. Checks require a running monitor or menu. A brief unplug between checks may go unnoticed.
- Pausing cancels a top-up. Resuming preserves the calendar. Manual top-ups and changes to the daily limit leave the existing schedule in place.

## Build and test

Use stable Rust 1.89 or later and the native development libraries in the platform guides. The first build may download crates.

    cargo test --locked
    cargo build --release --locked
    cargo fmt --check
    cargo clippy --locked --all-targets -- -D warnings

Tests exercise simulated hardware, scheduling, saved settings, MyASUS editing and recovery. They do not change a real charge limit. See [contributing](CONTRIBUTING.md) for hardware validation. This alpha has no hardware enforcement guarantee. Distribute matching source and [license](LICENSE) with binaries.
