# OptiCharge for Ubuntu

An independent desktop utility for ASUS laptops. This build targets the ZenBook Pro Duo UX581GV on Ubuntu 26.04 with GNOME. It uses the Linux battery driver and works offline.

## Getting started

Open OptiCharge from the applications menu. Move the daily limit slider from 40% to 100%, choose **Save daily limit** and authenticate with Ubuntu. The app can then be closed. The driver limit is the current ceiling. The battery percentage is the charge currently stored. ASUS firmware may ignore some custom values, so verify where charging stops.

For desk work, use 60%. For maximum longevity, pause scheduled top-ups and choose 80% or 100% only when you need extra runtime. A higher charge does not restore lost capacity.

## Scheduled and one-time charging

The first saved limit starts a 45-day calendar cycle. OptiCharge schedules one 80% check on a randomly selected day from 15 to 25, and one 100% check on day 45. The display uses local time. These are opportunities to charge, never mandatory maintenance.

At each check, automatic charging requires AC power and a battery level from **50% through 70% inclusive**. A skipped check is consumed even if you plug in or return to the range minutes later. The next full check is 45 days after the actual full check. An 80% check remains independent. A target must exceed the daily limit. Open Diagnostics for the last check.

If Ubuntu is asleep or off when a check is due, it checks on resume or startup. An overdue 100% check replaces any missed 80% check. Unplugging stops a top-up. A laptop cannot charge under software control while Ubuntu is off.

## Top-bar menu

Click the OptiCharge bolt in the Ubuntu top bar, then **Charge to full now**. This one-time request bypasses the automatic date and 50–70% conditions. It requires Ubuntu authentication. The menu also offers 80%, returning to the daily limit and opening the main app. The top-bar icon runs in your GNOME session with Ubuntu AppIndicators. After a fresh installation, sign in again or run `systemctl --user daemon-reload && systemctl --user start opticharge-indicator.service`.

**Pause** suspends the calendar and returns to the daily setting. **Resume** retains the original dates, including overdue events. Use **One-time charge** to request 80% or 100% manually. Saving the slider cancels a top-up without moving its dates. A manual request does not change the calendar.

OptiCharge returns to the daily limit when it detects the target, a full battery, disconnection after plugging in, a restart, or a 12-hour timeout. A manual top-up requested while unplugged waits for AC within that time. Restoring the lower limit does not force discharge. Use the laptop unplugged to bring the actual charge down naturally.

## Install from the package

In a terminal in the folder containing the package, run

    sudo apt install ./opticharge_1.2.0~rc1_$(dpkg --print-architecture).deb
    opticharge status

Installing alone leaves the current limit alone. To select desk mode in a terminal, run

    sudo opticharge 60

Use `opticharge once80` or `opticharge once100` for one charge and `opticharge pause` or `opticharge auto` for the schedule. A numeric argument changes the daily limit. The desktop prompts for administrator authentication. Use sudo with the setting commands over SSH.

## Check the result

A 60% limit does not actively drain a battery that is already above 60%. Use it unplugged until it falls below about 55%, then connect AC and check whether charging stops around 60%. Check the live status with `watch -n 15 opticharge status`. Press Ctrl+C to finish. The driver can report the requested value even when firmware ignores it. The firmware controls when charging resumes.

The estimated health percentage divides reported full capacity by design capacity. It describes capacity, independently of the selected cap. It is an estimate and can change with calibration.

Use just one charge manager. If the setting changes unexpectedly, check Ubuntu's Power panel, TLP, asusctl and any other charging extensions. The Diagnostics button reports the model, kernel, battery, and driver without writing to the battery. Charge controls require a single ASUS system battery exposing a writable charge_control_end_threshold. A missing interface leaves controls disabled.

## What gets installed

The app is in /usr/lib/opticharge with a /usr/bin/opticharge launcher. Changes are authenticated through pkexec or sudo. The helper accepts only validated thresholds from 40 to 100 and never takes a user-supplied hardware path. A systemd oneshot service restores the saved setting on boot. A system sleep hook queues the service after resume. An AC adapter rule and a systemd timer check the schedule on power changes and roughly every two minutes while Ubuntu is running. The timer does not wake a sleeping laptop. Firmware can reset the limit before Ubuntu starts.

The setting is saved in /var/lib/opticharge/limit. The local JSON includes schedule dates and, during a top-up, a boot ID and expiry time. To check startup restoration after restarting, use `opticharge status` and `journalctl -b -u opticharge.service`.

## Remove

Restore normal charging first, then remove the app.

    systemctl --user stop opticharge-indicator.service
    sudo opticharge off
    sudo apt remove opticharge

## Build from source

From the source root with stable Rust, Python 3.10+ and dpkg-deb installed, run

    cargo build --release --locked --offline
    python3 linux/test_control.py
    sh linux/build.sh

The script creates a native architecture package in linux/. Run the install command from that folder. Keep the Rust source, shared Python adapter and GPLv3 license with the distribution. Tests use temporary files. Optional `python3 linux/test_ui.py` requires GTK 4, PyGObject, an active display and compatible hardware. This release candidate uses the new Rust scheduler. Only the earlier 1.1 build has been installed on a physical ZenBook.

## References

- [ASUS Battery Health Charging modes](https://www.asus.com/support/faq/1032726/)
- [TLP documentation for ASUS battery controls](https://linrunner.de/tlp/settings/bc-vendors.html#asus)
