# OptiCharge for macOS

**Use OptiCharge at your own risk.** The device owner should check compatibility and verify actual charging. This experimental AppKit menu has been type-checked for Apple silicon and Intel. It has not been run on a Mac. Charge control requires Apple silicon and a separate [batt installation](https://github.com/charlie0129/batt#installing-the-cli).

## Build and preview

With stable Rust and the Xcode command line tools, run these from the project root.

    cargo build --locked --release
    target/release/opticharge status
    target/release/opticharge

The status command only reads data. On a fresh profile, the **OC** menu opens in preview. If a previous plan exists, the menu resumes it at launch. Quit the legacy client before starting this version.

## Control

Set up batt and its daemon separately. Verify that your user can run batt without an interactive password prompt. OptiCharge looks for /opt/homebrew/bin/batt or /usr/local/bin/batt and calls `batt limit N`. Choose a daily limit with the menu slider and save. A rejected request leaves the previous plan in place.

The menu checks the schedule once per minute. A temporary setting may persist if the menu is interrupted. Quit from the menu to cancel an active top-up. To enable automatic launch at the next login, keep the executable in place and run `target/release/opticharge login-on`. This replaces the per-user io.opticharge.menu launch agent, including the legacy version.

## Remove

Choose **Disable control and request 100%** while batt is still available. Quit the menu, run `target/release/opticharge login-off` and remove the app. The plan is stored under ~/Library/Application Support/OptiCharge. Restore any previous batt preference manually. Uninstall batt separately if desired.
