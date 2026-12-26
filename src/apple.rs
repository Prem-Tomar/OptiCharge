// SPDX-License-Identifier: GPL-3.0-only
use crate::{
    engine::{health, Battery},
    Result,
};
pub fn parse(s: &str) -> Result<Battery> {
    fn field<'a>(s: &'a str, key: &str) -> Option<&'a str> {
        let rest = s.split_once(&format!("<key>{key}</key>"))?.1.trim_start();
        rest.split_once('<')?.1.split_once('<').map(|x| x.0.trim())
    }
    let number = |key| {
        field(s, key)
            .and_then(|v| v.strip_prefix("integer>")?.parse::<i64>().ok())
            .unwrap_or(-1)
    };
    let bit = |key| match field(s, key) {
        Some("true/>") => 1,
        Some("false/>") => 0,
        _ => -1,
    };
    let current = number("CurrentCapacity");
    let max = number("MaxCapacity");
    if max <= 0 || current < 0 || current > max {
        return Err("No valid Apple battery reading.".into());
    }
    let ac = bit("ExternalConnected");
    let status = if bit("FullyCharged") == 1 {
        "Full"
    } else if bit("IsCharging") == 1 {
        "Charging"
    } else if ac == 1 {
        "Plugged in"
    } else {
        "On battery"
    };
    Ok(Battery {
        level: (100.0 * current as f64 / max as f64).round() as i64,
        ac,
        status: status.into(),
        health: health(number("AppleRawMaxCapacity"), number("DesignCapacity")),
        limit: 0,
        problem: String::new(),
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ioreg_data() {
        let xml="<dict><key>MaxCapacity</key><integer>100</integer><key>CurrentCapacity</key><integer>61</integer><key>ExternalConnected</key><true/><key>AppleRawMaxCapacity</key><integer>4100</integer><key>DesignCapacity</key><integer>5000</integer></dict>";
        let b = parse(xml).unwrap();
        assert_eq!((b.level, b.ac), (61, 1));
        assert_eq!(b.health, "82.0%");
        assert!(parse("").is_err());
    }
}
