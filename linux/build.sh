#!/bin/sh
set -eu
cd "$(dirname "$0")"
pkg=$(mktemp -d)
chmod 0755 "$pkg"
trap 'rm -rf -- "$pkg"' EXIT
cargo build --release --locked --manifest-path ../Cargo.toml
arch=$(dpkg --print-architecture)
mkdir -p "$pkg/DEBIAN"
sed "s/^Architecture: .*/Architecture: $arch/" control > "$pkg/DEBIAN/control"
install -Dm755 ../target/release/opticharge "$pkg/usr/bin/opticharge"
install -Dm644 ../LICENSE "$pkg/usr/share/doc/opticharge/copyright"
install -Dm755 postrm "$pkg/DEBIAN/postrm"
install -Dm755 postinst "$pkg/DEBIAN/postinst"
install -Dm644 90-opticharge.rules "$pkg/usr/lib/udev/rules.d/90-opticharge.rules"
install -Dm644 opticharge-ac.service "$pkg/usr/lib/systemd/system/opticharge-ac.service"
install -Dm644 opticharge-ac.timer "$pkg/usr/lib/systemd/system/opticharge-ac.timer"
install -d "$pkg/usr/lib/systemd/system/timers.target.wants"
ln -s ../opticharge-ac.timer "$pkg/usr/lib/systemd/system/timers.target.wants/opticharge-ac.timer"
install -Dm644 opticharge-indicator.service "$pkg/usr/lib/systemd/user/opticharge-indicator.service"
install -d "$pkg/usr/lib/systemd/user/graphical-session.target.wants"
ln -s ../opticharge-indicator.service "$pkg/usr/lib/systemd/user/graphical-session.target.wants/opticharge-indicator.service"
install -Dm644 opticharge.desktop "$pkg/usr/share/applications/io.local.OptiCharge.desktop"
install -Dm644 opticharge.svg "$pkg/usr/share/icons/hicolor/scalable/apps/opticharge.svg"
install -Dm644 README.md "$pkg/usr/share/doc/opticharge/README.md"
install -Dm644 opticharge.service "$pkg/usr/lib/systemd/system/opticharge.service"
install -d "$pkg/usr/lib/systemd/system/multi-user.target.wants"
ln -s ../opticharge.service "$pkg/usr/lib/systemd/system/multi-user.target.wants/opticharge.service"
install -Dm755 resume "$pkg/usr/lib/systemd/system-sleep/opticharge"
dpkg-deb --root-owner-group --build "$pkg" "opticharge_2.0.0~alpha1_${arch}.deb"
