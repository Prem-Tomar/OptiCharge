# OptiCharge for Windows

OptiCharge is an independent battery utility for ASUS laptops. The portable package uses a Rust policy engine, Windows PowerShell 5.1, WPF and the ASUS System Control Interface. For the source distribution, install stable Rust with the MSVC build tools and run `powershell.exe -NoProfile -File .\windows\build.ps1` from the repository root. The script compiles the engine, runs simulated tests and creates a Windows ZIP in outputs. Extract the Windows ZIP before launching.

## Preview without changes

1. Extract the entire ZIP to a local folder.
2. Double-click **OptiCharge.cmd**. The window shows live charge, power state, estimated health and the saved MyASUS setting when available.
3. Try the 40–100% slider and open Diagnostics. Moving the slider does not write a charging limit. Close the window to quit preview mode.

The initial 60% slider position is a suggestion. It does not indicate that the computer has changed to 60%. Preview is available without administrator access. The tray menu’s charging actions become available after activation.

If a security policy prevents unsigned local scripts from running, use your organization’s normal code review and signing process. Do not disable Windows security features. For startup error details, run `powershell.exe -NoProfile -STA -File .\OptiCharge.ps1` in the extracted folder.

## Optional activation

Select **Install and save** only if you want OptiCharge to manage this PC. Confirm the details and approve Windows administrator access. OptiCharge watches MyASUS for changes and keeps its saved battery value aligned with the active daily or temporary target. It saves the previous setting for removal. Other ASUS functions remain active.

The monitor reacts to changes in the existing BatteryHealthCharging section of ASUS Optimization's customization.ini, polls once a minute and renews the request every ten minutes on AC. It never creates a missing vendor file. If another app replaces the setting, a brief mismatch is possible. An unrecognized setting is left intact. Diagnostics shows MyASUS's stored preference. The driver does not reliably report the actual ceiling, and a firmware policy or another utility may still take precedence.

The installer checks the ASUS battery interface. If the driver does not advertise this function, installation stops. The driver may accept a setting that firmware does not enforce. Verify the result by starting below the chosen ceiling, connecting AC, and watching where charging stops. Some newer systems may only support a subset of slider positions. The dashboard labels the software request separately from the battery level.

The optional installation adds a Start menu shortcut, a sign-in tray shortcut for all users and the **OptiCharge Battery Check** scheduled task. It runs the monitor as SYSTEM at startup using files in the protected Program Files folder. A two-minute task trigger restarts the monitor if it exits. It does not wake the computer. Administrator confirmation is required to change settings. Exiting the tray does not disable the task. Reopen the window by double-clicking the tray icon or using the Start menu.

## Charging rules

- **Daily limit** starts at 60%. Saving changes it and cancels a temporary charge. The scheduled dates stay unchanged.
- **80%** gets one check on a randomly chosen day from 15 to 25 of the cycle. **100%** gets a check on day 45. Each full check begins a new 45-day cycle.
- Only a plugged-in battery between **50% and 70% inclusive** qualifies. The target must exceed the daily limit. A missed check is skipped. Returning to the range later does not retry that event.
- Calendar time counts while Windows is off or asleep. The first available check handles an overdue event. A missed full check takes priority over an overdue 80% check. A powered-off computer cannot run the utility.
- **Pause** stops scheduled top-ups and returns to the daily setting. **Resume** keeps existing dates. The next check may handle an overdue event.
- **Charge to full now** and **Charge to 80% once** bypass the schedule and automatic eligibility range. The requested target must exceed both current charge and daily limit. A request can wait for AC. A one-time charge does not reset the calendar.
- OptiCharge restores the daily limit on detecting the target, unplugging after charging, a reboot, a 12-hour timeout, or **Return to daily limit**. Brief unplugging between checks may go undetected. Restoring a lower limit does not drain a battery that is above it.

## Battery health

Estimated health equals reported full-charge capacity divided by design capacity. A result above 100% is possible. This is a capacity estimate, separate from current charge. For mostly plugged-in use, a 60% daily limit and occasional manual top-ups can reduce time spent near full. Periodic top-ups are a convenience feature.

## Remove

Exit the tray menu and run **Remove OptiCharge.cmd** from the extracted folder. It requests the original MyASUS limit if known, otherwise 100%, and removes the task, shortcuts and installed files. If you only opened preview, there is nothing to uninstall.

## Verification and references

The live battery readings and preview window were checked on Windows with an ASUS laptop. The included scheduling tests are simulations. Administrator installation, real limit changes and firmware enforcement were not tested on the laptop. The software is unsigned.

The package includes Rust, PowerShell and XAML source. Run `powershell.exe -NoProfile -File .\tests\Schedule.Tests.ps1` to test the calendar with simulated data. Run `powershell.exe -NoProfile -File .\tests\Sync.Tests.ps1` for simulated MyASUS edits and rollback. Neither test contacts the real charging driver. The original code is licensed under GPL-3.0-only. See LICENSE.

- [ASUS battery charging modes](https://www.asus.com/support/faq/1032726/)
- [ASUS device settings and model differences](https://www.asus.com/support/faq/1045651/)
- [Microsoft Windows battery care](https://support.microsoft.com/en-us/windows/experience/power-battery/caring-for-your-battery-in-windows)
- [ASUS battery control interface reference](https://github.com/seerge/g-helper/blob/main/app/AsusACPI.cs)
