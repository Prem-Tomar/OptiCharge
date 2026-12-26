# Contributing

Keep scheduling rules in core/main.rs. Add a Rust regression test for boundary values and cover platform conversions with simulated readings. The command-line interface is documented by `opticharge-core --help`. A signed event of +80 or +100 means an automatic top-up started. Negative values record skipped checks. Zero means no check was consumed.

Use the test commands from README.md. Before a release run `cargo fmt --check` and `cargo clippy --all-targets --locked --offline -- -D warnings`. Run desktop integration tests on the intended operating systems and record the model family and OS version. Do not include serial numbers, personal paths, real vendor configuration files or account details.

Hardware tests require a separate, informed decision by the device owner. Verify the existing ceiling, apply one supported limit, observe charge from below the threshold, then test restart, AC reconnection, cancellation and removal. Restore the original preference. Treat a driver acknowledgement as a request until physical charging behavior is observed.

Original contributions use GPL-3.0-only. Keep external tools behind documented interfaces and avoid copying vendor implementation details or secrets.
