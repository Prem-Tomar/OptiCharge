// SPDX-License-Identifier: GPL-3.0-only
use crate::{
    platform,
    policy::{self, Plan, Sample},
    Result,
};
use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Debug)]
pub struct Battery {
    pub level: i64,
    pub ac: i64,
    pub status: String,
    pub health: String,
    pub limit: i64,
    pub problem: String,
}

impl Default for Battery {
    fn default() -> Self {
        Self {
            level: -1,
            ac: -1,
            status: "Unavailable".into(),
            health: "Unavailable".into(),
            limit: 0,
            problem: "No compatible battery detected.".into(),
        }
    }
}
pub fn health(full: i64, design: i64) -> String {
    if full > 0 && design > 0 {
        format!("{:.1}%", 100.0 * full as f64 / design as f64)
    } else {
        "Unavailable".into()
    }
}
pub fn percent(v: i64) -> String {
    if (0..=100).contains(&v) {
        format!("{v}%")
    } else {
        "—".into()
    }
}
pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

// Dates are calculated in UTC so schedule math is independent of daylight saving.
pub fn date(stamp: i64) -> String {
    let mut days = stamp / 86400;
    let mut year = 1970;
    // Split off complete Gregorian centuries in 400-year cycles.
    year += 400 * (days / 146097);
    days %= 146097;
    loop {
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let n = if leap { 366 } else { 365 };
        if days >= n {
            days -= n;
            year += 1;
            continue;
        }
        for (m, len) in [31, n - 337, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
            .iter()
            .enumerate()
        {
            if days < *len {
                let names = [
                    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov",
                    "Dec",
                ];
                return format!("{} {} {}", days + 1, names[m], year);
            }
            days -= len;
        }
    }
}

#[derive(Clone, Debug)]
pub struct State {
    pub p: Plan,
    pub original: i64,
    pub boot: String,
    pub last: String,
    pub applied: i64,
    pub ac: bool,
}
impl Default for State {
    fn default() -> Self {
        Self {
            p: Plan {
                base: 60,
                auto: true,
                due: 0,
                full: 0,
                boost: 0,
                expiry: 0,
                connected: false,
            },
            original: 0,
            boot: String::new(),
            last: "No automatic checks yet.".into(),
            applied: 0,
            ac: false,
        }
    }
}
impl State {
    pub fn schedule(&self) -> String {
        if !self.p.auto {
            return "Scheduled charges paused".into();
        }
        if self.p.base >= 100 {
            return "Daily limit already at 100%".into();
        }
        let mut text = String::new();
        if self.p.due < self.p.full && self.p.base < 80 {
            text = format!("80%   {}     /     ", date(self.p.due));
        }
        format!("{text}100%   {}", date(self.p.full))
    }
    pub fn encode(&self) -> Value {
        let p = self.p;
        json!({"base":p.base.to_string(),"auto":p.auto,"due":p.due,"full":p.full,
            "boost":if p.boost==0 {String::new()}else{p.boost.to_string()},"end":p.expiry,
            "connected":p.connected,"original":self.original,"boot":self.boot,
            "result":self.last,"applied":self.applied,"ac":self.ac})
    }
    pub fn decode(data: &[u8]) -> Result<Self> {
        let v: Value = serde_json::from_slice(data.strip_prefix(&[239, 187, 191]).unwrap_or(data))?;
        let field =
            |key: &str, old: &str| v.get(key).or_else(|| v.get(old)).unwrap_or(&Value::Null);
        let num = |key: &str, old: &str| {
            let val = field(key, old);
            val.as_i64()
                .or_else(|| val.as_str().and_then(|s| s.parse().ok()))
        };
        let s = Self {
            p: Plan {
                base: num("base", "Base").ok_or("Missing daily limit")?,
                auto: field("auto", "Auto")
                    .as_bool()
                    .ok_or("Missing schedule setting")?,
                due: num("due", "Due80").ok_or("Missing top-up date")?,
                full: num("full", "Due100").ok_or("Missing full charge date")?,
                boost: num("boost", "Boost").unwrap_or(0),
                expiry: num("end", "Expires").unwrap_or(0),
                connected: field("connected", "Connected").as_bool().unwrap_or(false),
            },
            original: num("original", "Original").unwrap_or(0),
            boot: field("boot", "Boot").as_str().unwrap_or("").to_owned(),
            last: field("result", "Last").as_str().unwrap_or("").to_owned(),
            applied: num("applied", "LastWrite").unwrap_or(0),
            ac: field("ac", "LastAC").as_bool().unwrap_or(false),
        };
        let p = s.p;
        if !(40..=100).contains(&p.base)
            || !(1..=32_503_680_000).contains(&p.full)
            || !(1..=p.full).contains(&p.due)
            || !matches!(p.boost, 0 | 80 | 100)
            || !matches!(s.original, 0 | 40..=100)
            || s.applied < 0
        {
            return Err("Invalid saved plan".into());
        }
        Ok(s)
    }
}

pub fn load(path: &Path) -> Result<Option<State>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(State::decode(&bytes)?)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}
pub fn atomic(path: &Path, data: &[u8]) -> Result<()> {
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)?;
    let result = (|| -> Result<()> {
        f.write_all(data)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&temp, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}
pub fn summary(b: &Battery, s: Option<&State>) -> String {
    let plan = s
        .map(|x| {
            format!(
                "Daily limit {}%   •   Target {}%\n{}\n{}",
                x.p.base,
                x.p.target(),
                x.schedule(),
                x.last
            )
        })
        .unwrap_or_else(|| "Preview only. No daily limit saved.".into());
    let report = if b.limit > 0 {
        format!("{}%", b.limit)
    } else {
        "unavailable".into()
    };
    format!(
        "OptiCharge {}\n{}   •   {}\nEstimated health {}\nPlatform setting {report}\n{plan}\n{}",
        env!("CARGO_PKG_VERSION"),
        percent(b.level),
        b.status,
        b.health,
        b.problem
    )
}
pub fn schedule(s: Option<&State>) -> String {
    s.map(State::schedule)
        .unwrap_or_else(|| "80% on day 15–25    /    100% on day 45".into())
}
pub fn note(b: &Battery, s: Option<&State>) -> String {
    if !b.problem.is_empty() {
        return b.problem.clone();
    }
    if let Some(s) = s {
        if b.limit > 0 && b.limit != s.p.target() {
            return format!(
                "Setting differs from the {}% target. Check diagnostics.",
                s.p.target()
            );
        }
        if s.p.boost != 0 {
            return format!(
                "Temporary charge to {}%. Returns to {}% on completion or unplug.",
                s.p.boost, s.p.base
            );
        }
        return "Automatic checks require AC power and 50–70% charge.".into();
    }
    "Preview only. Save a daily limit to start smart charging.".into()
}
pub fn action(command: &str) -> Result<(&str, i64)> {
    match command {
        "pause" | "cancel" => Ok((command, 0)),
        "auto" | "resume" => Ok(("resume", 0)),
        "restore" | "reconcile" | "check" => Ok(("check", 0)),
        "once80" => Ok(("once", 80)),
        "once100" => Ok(("once", 100)),
        "off" => Ok(("off", 0)),
        s => match s.parse::<i64>() {
            Ok(n @ 40..=100) => Ok(("save", n)),
            _ => Err("Use 40–100, once80, once100, cancel, pause, auto or off.".into()),
        },
    }
}

pub trait Device {
    fn battery(&self) -> Battery;
    fn boot(&self) -> String;
    fn set(&self, limit: i64) -> Result<()>;
    fn original(&self, _: &Battery) -> i64 {
        100
    }
    fn reassert(&self, _: &Battery, _: &State, _: i64) -> bool {
        false
    }
}
pub fn change(cmd: &str) -> Result<()> {
    apply(&platform::System, &platform::path(), cmd, now())
}
pub fn apply(dev: &impl Device, path: &Path, cmd: &str, t: i64) -> Result<()> {
    let (method, value) = action(cmd)?;
    let dir = path.parent().ok_or("Missing settings directory")?;
    fs::create_dir_all(dir)?;
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("lock"))?;
    lock.lock()?;
    let old = load(path)?;
    if old.is_none() && matches!(method, "check" | "off") {
        return Ok(());
    }
    if old.is_none() && !matches!(method, "save" | "off") {
        return Err("Save a daily limit first.".into());
    }
    let b = dev.battery();
    if !b.problem.is_empty() {
        return Err(b.problem.into());
    }
    let boot = dev.boot();
    let mut s = old.clone().unwrap_or_default();
    if old.is_none() {
        s.original = dev.original(&b);
    }
    let previous = old.as_ref().map(|p| p.p.target()).unwrap_or(s.original);
    if method == "off" {
        dev.set(if s.original > 0 { s.original } else { 100 })?;
        if old.is_some() {
            fs::remove_file(path)?
        }
        return Ok(());
    }
    let same = !boot.is_empty()
        && (s.boot == boot
            || (cfg!(windows)
                && matches!(
        (boot.parse::<i64>(),s.boot.parse::<i64>()),(Ok(a),Ok(b)) if a.abs_diff(b)<=5)));
    let sample = Sample {
        now: t,
        day: policy::next_day(),
        level: b.level,
        ac: b.ac,
        full: b.status == "Full",
        boot: if boot.is_empty() { -1 } else { same as i64 },
    };
    let event = s.p.step(method, value, sample)?;
    if event != 0 {
        s.last = format!(
            "{} UTC   •   {}% {} at {}",
            date(t),
            event.abs(),
            if event > 0 { "started" } else { "skipped" },
            percent(b.level)
        );
    }
    let target = s.p.target();
    let write = cmd != "check" && cmd != "reconcile"
        || !same
        || target != previous
        || (b.ac == 1 && !s.ac)
        || (b.limit > 0 && b.limit != target)
        || dev.reassert(&b, &s, t);
    if write {
        if let Err(e) = dev.set(target) {
            // A skipped check stays skipped even if reapplying the daily
            // threshold on wake fails. Keep the old boot and write markers
            // so a later check can retry the daily threshold alone.
            if event < 0 {
                atomic(path, &serde_json::to_vec(&s.encode())?)?;
            }
            return Err(e);
        }
        s.applied = t;
    }
    if !same {
        s.boot = boot;
    }
    s.ac = b.ac == 1;
    let data = s.encode();
    if old.as_ref().map(State::encode).as_ref() != Some(&data) {
        if let Err(e) = atomic(path, &serde_json::to_vec(&data)?) {
            if write && (40..=100).contains(&previous) {
                dev.set(previous)?;
            }
            return Err(e);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    struct Mock {
        limit: Cell<i64>,
        level: Cell<i64>,
        reject: Cell<bool>,
    }
    impl Device for Mock {
        fn battery(&self) -> Battery {
            Battery {
                level: self.level.get(),
                ac: 1,
                limit: self.limit.get(),
                problem: String::new(),
                ..Default::default()
            }
        }
        fn boot(&self) -> String {
            "boot".into()
        }
        fn original(&self, b: &Battery) -> i64 {
            b.limit
        }
        fn set(&self, n: i64) -> Result<()> {
            if self.reject.get() {
                return Err("Rejected".into());
            }
            self.limit.set(n);
            Ok(())
        }
    }
    #[test]
    fn sync_and_rollback() -> Result<()> {
        let d = Mock {
            limit: Cell::new(80),
            level: Cell::new(61),
            reject: Cell::new(false),
        };
        let root =
            std::env::temp_dir().join(format!("opticharge-test-{}-{}", now(), std::process::id()));
        fs::create_dir(&root)?;
        let file = root.join("plan");
        for (i, (cmd, expected)) in [
            ("60", 60),
            ("check", 60),
            ("once100", 100),
            ("check", 100),
            ("cancel", 60),
        ]
        .iter()
        .enumerate()
        {
            if *cmd == "check" {
                d.limit.set(80)
            }
            apply(&d, &file, cmd, now() + i as i64)?;
            assert_eq!(d.limit.get(), *expected);
        }
        d.reject.set(true);
        assert!(apply(&d, &file, "70", now()).is_err());
        assert_eq!(load(&file)?.unwrap().p.base, 60);
        d.reject.set(false);
        apply(&d, &file, "off", now())?;
        assert_eq!(d.limit.get(), 80);
        assert!(!file.exists());
        fs::remove_file(root.join("lock"))?;
        fs::remove_dir(root)?;
        Ok(())
    }
    #[test]
    fn skipped_full_check_survives_driver_error() -> Result<()> {
        let d = Mock {
            limit: Cell::new(80),
            level: Cell::new(78),
            reject: Cell::new(false),
        };
        let dir = std::env::temp_dir().join(format!("opticharge-skip-{}", std::process::id()));
        fs::create_dir(&dir)?;
        let file = dir.join("plan");
        apply(&d, &file, "60", now())?;
        let due = load(&file)?.unwrap().p.full;
        d.reject.set(true);
        assert!(apply(&d, &file, "restore", due).is_err());
        d.reject.set(false);
        d.level.set(60);
        apply(&d, &file, "check", due + 60)?;
        let saved = load(&file)?.unwrap();
        assert_eq!(saved.p.target(), 60);
        assert_eq!(saved.p.full, due + 45 * 86400);
        assert!(saved.last.contains("100% skipped"));
        fs::remove_dir_all(dir)?;
        Ok(())
    }
    #[test]
    fn dates() {
        assert_eq!(date(0), "1 Jan 1970");
        assert_eq!(date(1709164800), "29 Feb 2024");
    }
    #[test]
    fn legacy() {
        let src = br#"{"base":"60","due":100,"full":200,"boost":"","auto":true}"#;
        let p = State::decode(src).unwrap();
        assert_eq!(p.p.base, 60);
        let old = br#"{"Base":70,"Due80":100,"Due100":300,"Auto":false,"Original":80}"#;
        assert_eq!(State::decode(old).unwrap().original, 80);
        assert!(State::decode(b"{}").is_err());
    }
}
