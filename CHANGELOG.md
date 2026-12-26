# Changes

## 2.0.0-alpha.1

- Moved the desktop clients, platform adapters, state management and tests to Rust.
- Added native Win32, GTK 3 and AppKit controls with a device-owner warning.
- Kept the calendar and one-time charging rules and added a regression test for skipped checks on driver failure.
- Replaced the Windows installer scripts with native setup and removal. Linux retains distribution packaging and system integration hooks.

## 1.2.0-rc.1

- Shared Rust charging policy for Windows, Linux and macOS.
- Windows MyASUS preference synchronization, conflict detection and rollback.
- Updated Ubuntu package with an architecture-specific Rust helper.
- Experimental Apple silicon menu with an optional batt adapter.
- GPLv3-only licensing and simulated platform tests.

## 1.1.0

- Ubuntu desktop charging utility, systemd checks, diagnostics, daily slider and top-bar menu.
