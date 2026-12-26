// SPDX-License-Identifier: GPL-3.0-only
use crate::{
    engine::{health, Battery},
    Result,
};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};
const LIMIT: &str = "charge_control_end_threshold";
fn text(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default().trim().into()
}
fn number(path: &Path) -> i64 {
    text(path).parse().unwrap_or(-1)
}
pub struct Sysfs<'a> {
    pub power: &'a Path,
    pub vendor: &'a Path,
}
impl Sysfs<'_> {
    pub fn inspect(&self) -> Result<(Battery, PathBuf)> {
        let mut bats = vec![];
        let mut ac = -1;
        for entry in fs::read_dir(self.power)? {
            let p = entry?.path();
            match text(&p.join("type")).as_str() {
                "Mains" => {
                    let v = number(&p.join("online"));
                    if matches!(v, 0 | 1) {
                        ac = ac.max(v)
                    }
                }
                "Battery"
                    if p.file_name()
                        .is_some_and(|n| n.to_string_lossy().starts_with("BAT"))
                        && text(&p.join("present")) != "0"
                        && text(&p.join("scope")) != "Device" =>
                {
                    bats.push(p)
                }
                _ => (),
            }
        }
        if bats.len() != 1 {
            return Err("Expected a single internal battery.".into());
        }
        let p = &bats[0];
        let mut estimate = "Unavailable".to_string();
        for key in ["energy", "charge"] {
            let full = number(&p.join(format!("{key}_full")));
            let design = number(&p.join(format!("{key}_full_design")));
            if full > 0 && design > 0 {
                estimate = health(full, design);
                break;
            }
        }
        let path = p.join(LIMIT);
        let limit = number(&path);
        let level = number(&p.join("capacity"));
        let problem = if !text(self.vendor).to_uppercase().starts_with("ASUS") {
            "ASUS charging controls are unavailable."
        } else if !path.is_file() || !(0..=100).contains(&limit) {
            "No readable battery charge threshold."
        } else if !(0..=100).contains(&level) {
            "No valid charge level."
        } else {
            ""
        };
        Ok((
            Battery {
                level,
                ac,
                limit,
                health: estimate,
                status: text(&p.join("status")),
                problem: problem.into(),
            },
            path,
        ))
    }
    pub fn set(&self, n: i64) -> Result<()> {
        let (b, path) = self.inspect()?;
        if !b.problem.is_empty() || !(40..=100).contains(&n) || path.is_symlink() {
            return Err("Unsupported charge setting.".into());
        }
        let mut file = fs::OpenOptions::new()
            .write(true)
            .truncate(true)
            .open(&path)?;
        file.write_all(format!("{n}\n").as_bytes())?;
        if number(&path) != n {
            return Err("Kernel did not confirm the requested threshold.".into());
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn kernel_fixture() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("opticharge-sysfs-{}", std::process::id()));
        fs::create_dir(&dir)?;
        let battery = dir.join("BAT0");
        fs::create_dir(&battery)?;
        let vendor = dir.join("vendor");
        fs::write(&vendor, "ASUSTeK")?;
        for (k, v) in [
            ("type", "Battery"),
            ("capacity", "60"),
            ("energy_full", "46995"),
            ("energy_full_design", "71008"),
            (LIMIT, "100"),
        ] {
            fs::write(battery.join(k), v)?
        }
        let sys = Sysfs {
            power: &dir,
            vendor: &vendor,
        };
        sys.set(60)?;
        let (b, _) = sys.inspect()?;
        assert_eq!(b.health, "66.2%");
        assert_eq!(b.limit, 60);
        fs::write(&vendor, "other")?;
        assert!(sys.set(80).is_err());
        fs::remove_file(battery.join(LIMIT))?;
        assert!(sys.set(80).is_err());
        fs::remove_dir_all(dir)?;
        Ok(())
    }
}
