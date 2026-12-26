# OptiCharge for macOS

This experimental menu-bar client targets Apple silicon MacBooks. It runs as the logged-in user. The Rust scheduler is shared with the other platforms. The separate [batt project](https://github.com/charlie0129/batt) handles charging because Apple's [built-in charge limits](https://support.apple.com/102338) do not provide a 60% choice on macOS Tahoe.

## Preview

Use macOS 15 or newer, native arm64 Python 3.10 or newer and a stable Rust toolchain with the Xcode command line tools. From the source root, run

    sh macos/run.sh

The script builds the Rust program and installs the pinned rumps menu library into a local virtual environment. Internet access is needed for the Python packages. The menu reads the internal battery via ioreg. A clean profile starts in preview mode. For a read-only console check, use `python3 macos/opticharge.py --status`.

## Opt in to control

1. Follow the [batt CLI setup and compatibility instructions](https://github.com/charlie0129/batt#installing-the-cli). Install the tool and its daemon separately. Nothing in this distribution installs a privileged Mac helper. Check that `batt status` works as your normal user. Charging requires permission for your user to run `batt limit` without an interactive password prompt.
2. OptiCharge looks for the CLI at /opt/homebrew/bin/batt or /usr/local/bin/batt. Review the backend's power management and charging settings. Avoid competing controllers.
3. Choose a daily limit in the OC menu and save. This calls `batt limit N`. A setting of 100 removes the upper limit. If the backend rejects the request, the plan is not saved.
4. To start the menu at the next login, run `python3 macos/login.py enable`. Leave the source folder in place. The menu evaluates the plan every minute while open. Checks resume at next launch. A temporary target may persist if the app is interrupted until it runs again. Quit from the menu to return to the daily ceiling.

A backend can enforce its own charging rules, including macOS maintenance behavior. The health estimate uses the reported raw capacity when available. The interface has been exercised with simulated I/O only. Native menu, permissions, and charging require verification on a Mac.

## Remove

Quit the app. Run `python3 macos/login.py disable`. Choose your previous ceiling through batt or use `batt limit 100` to remove the cap. Remove the OptiCharge folder under ~/Library/Application Support if you no longer want the plan. Uninstall batt separately if desired.
