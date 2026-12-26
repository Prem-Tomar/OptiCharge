# OptiCharge

> [!WARNING]
> **Use OptiCharge at your own risk.** As the device owner, you are responsible for checking compatibility and verifying that charging stops at the selected limit. Firmware or another power manager may ignore or override a request. OptiCharge is provided without warranty to the extent permitted by applicable law. See [GPLv3 sections 15–16](LICENSE).

OptiCharge manages a daily charge ceiling and occasional higher charges. A small Rust executable makes the scheduling decisions on Windows, Linux and macOS. Each platform handles the desktop UI, battery readings and hardware requests locally.

**1.2.0-rc.1 · GPL-3.0-only** · This source distribution is a release candidate. Hardware support varies. Always verify the charging behavior of your own device before relying on it.

| Platform | Interface and hardware | Start here |
| --- | --- | --- |
| Windows | WPF and PowerShell tray app for compatible ASUS laptops. Keeps the MyASUS charging preference aligned with the active target. | [Windows guide](windows/README.md) |
| Linux | GTK desktop app and AppIndicator for ASUS laptops exposing a charge threshold. Ubuntu and systemd packaging. | [Linux guide](linux/README.md) |
| macOS | Experimental Python menu bar app for Apple silicon MacBooks. Requires a separate compatible batt CLI and daemon for hardware control. | [Mac guide](macos/README.md) |

## How the policy works

Save a daily limit from 40% to 100%. The suggested desk setting is 60%. The slider is a request to the hardware. Some models support fewer choices.

- Each cycle includes one 80% check on a randomly selected day from 15 through 25 and one full-charge check on day 45.
- Automatic charging requires AC, a battery level from 50% through 70% inclusive, and a target higher than the daily limit. Failed eligibility skips the event.
- Time spent offline counts. On return, an overdue full check supersedes an older 80% check. Each full check starts the next cycle.
- A one-time 80% or 100% charge bypasses the calendar and eligibility band. The daily limit returns at the target, after disconnection, on reboot or after 12 hours, when detected. Existing charge can remain above the limit.
- Pausing cancels a temporary target and preserves calendar dates. For desk use, consider pausing the scheduled top-ups and requesting them only ahead of time away from AC.

## Build and test

Use current stable Rust with Cargo and the platform's linker. The engine uses only the Rust standard library. It receives numeric state and returns a JSON decision. It never opens a battery device. Dates, random interval selection and battery readings are provided by the platform adapters.

    cargo test --locked --offline
    cargo build --release --locked --offline
    python3 linux/test_control.py
    python3 macos/test_macos.py

Run these commands from the extracted source root. Use Python 3.10 or later. The Python tests use temporary data and mocked hardware. On Windows, use `python` and run the following command to build the app and test the MyASUS adapter with simulated firmware.

    powershell.exe -NoProfile -File windows\build.ps1

For the Linux package use `sh linux/build.sh` on Ubuntu. For the Mac menu use `sh macos/run.sh` on macOS. See the guides before enabling control. The platform helpers need different privileges and are not interchangeable.

## Verification scope

The Rust tests, simulated Windows worker, Windows preview and Python adapter tests passed on a Windows development host. The previous Linux version was exercised on a physical ASUS ZenBook. This release still needs live verification of charging behavior on each platform, the native Mac menu and the updated Linux package. The Windows distribution is unsigned.

## License

The original OptiCharge source is available under the [GNU General Public License version 3 only](LICENSE), SPDX identifier `GPL-3.0-only`. This program comes without warranty. Third-party tools including batt, rumps, GTK, PyGObject, Windows PowerShell and ASUS drivers are separate dependencies and retain their own licenses. No third-party firmware or driver is bundled.

See [CONTRIBUTING.md](CONTRIBUTING.md) for development and validation notes.
