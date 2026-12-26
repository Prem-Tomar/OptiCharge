// SPDX-License-Identifier: GPL-3.0-only
//! Stateless policy engine. No hardware or filesystem access.
#![forbid(unsafe_code)]
use std::{env, process::ExitCode};
const DAY: i64 = 86_400;
const TIMEOUT: i64 = 12 * 3600;
const HELP: &str = "opticharge-core ACTION VALUE NOW DAY LEVEL AC FULL BOOT BASE AUTO DUE80 DUE100 BOOST EXPIRY CONNECTED\n\
Action: save, once, cancel, pause, resume, check. Times are UTC seconds.\n\
DAY is the next random day (15-25). LEVEL and AC accept -1 for unknown.\n\
BOOT: -1 unavailable, 0 new boot, 1 same boot. Pass zero deadlines for a new plan.";

#[derive(Debug, Clone, Copy)]
struct Plan {
    base: i64,
    auto: bool,
    due: i64,
    full: i64,
    boost: i64,
    expiry: i64,
    connected: bool,
}
#[derive(Clone, Copy)]
struct Sample {
    now: i64,
    day: i64,
    level: i64,
    ac: i64,
    full: bool,
    boot: i64,
}
impl Plan {
    fn start_cycle(&mut self, r: Sample) {
        self.due = r.now + r.day * DAY;
        self.full = r.now + 45 * DAY;
    }
    fn begin(&mut self, goal: i64, r: Sample) {
        self.boost = goal;
        self.expiry = r.now + TIMEOUT;
        self.connected = r.ac == 1;
    }
    fn target(&self) -> i64 {
        self.base.max(self.boost)
    }

    // Positive event numbers are successful automatic checks, negative ones skips.
    fn step(&mut self, action: &str, value: i64, r: Sample) -> Result<i64, &'static str> {
        let mut event = 0;
        let valid = (0..=32_503_680_000).contains(&r.now)
            && (15..=25).contains(&r.day)
            && (-1..=100).contains(&r.level)
            && (-1..=1).contains(&r.ac)
            && (-1..=1).contains(&r.boot)
            && (40..=100).contains(&self.base)
            && matches!(self.boost, 0 | 80 | 100)
            && (self.boost == 0 || self.boost > self.base)
            && self.expiry >= 0
            && self.due >= 0
            && self.due <= self.full;
        if !valid {
            return Err("Invalid charge plan or sample.");
        }
        if self.due == 0 {
            if action != "save" || self.full != 0 {
                return Err("Save a daily limit first.");
            }
            self.start_cycle(r);
        }
        match action {
            "save" if (40..=100).contains(&value) => {
                self.base = value;
                self.boost = 0;
            }
            "cancel" => self.boost = 0,
            "pause" | "resume" => {
                self.auto = action == "resume";
                self.boost = 0;
            }
            "once" => {
                if !matches!(value, 80 | 100) || value <= self.base {
                    return Err("Choose a higher one-time limit.");
                }
                if r.ac < 0 || r.boot < 0 || r.level < 0 {
                    return Err("Power status unavailable.");
                }
                if r.level >= value {
                    return Err("Already at or above target.");
                }
                self.begin(value, r);
            }
            "check" if self.boost > 0 => {
                if r.boot != 1
                    || r.now >= self.expiry
                    || r.ac < 0
                    || (self.connected && r.ac == 0)
                    || r.level < 0
                    || r.level >= self.boost
                    || r.full
                {
                    self.boost = 0;
                } else if r.ac == 1 {
                    self.connected = true;
                }
            }
            "check" if self.auto && r.now >= self.due => {
                // Consume the event even when unplugged or outside the eligibility band.
                // One overdue full check supersedes any older intermediate check.
                let goal = if r.now >= self.full {
                    self.start_cycle(r);
                    100
                } else {
                    self.due = self.full;
                    80
                };
                if r.boot >= 0
                    && r.ac == 1
                    && (50..=70).contains(&r.level)
                    && goal > self.base
                    && !r.full
                {
                    self.begin(goal, r);
                    event = goal;
                } else {
                    event = -goal;
                }
            }
            "check" => (),
            _ => return Err("Unsupported charging request."),
        }
        if self.boost == 0 {
            self.expiry = 0;
            self.connected = false;
        }
        Ok(event)
    }
}

fn execute(args: &[String]) -> Result<(), &'static str> {
    if args.len() != 15 {
        return Err(HELP);
    }
    let mut n = [0i64; 14];
    for (slot, raw) in n.iter_mut().zip(&args[1..]) {
        *slot = raw.parse().map_err(|_| "Expected integers.")?;
    }
    let [value, now, day, level, ac, is_full, boot, base, auto, due, full, boost, expiry, connected] =
        n;
    if [auto, is_full, connected].iter().any(|&v| v != 0 && v != 1) {
        return Err("Expected 0 or 1.");
    }
    let mut p = Plan {
        base,
        auto: auto == 1,
        due,
        full,
        boost,
        expiry,
        connected: connected == 1,
    };
    let event = p.step(
        &args[0],
        value,
        Sample {
            now,
            day,
            level,
            ac,
            full: is_full == 1,
            boot,
        },
    )?;
    println!(
        r#"{{"base":{},"auto":{},"due":{},"full":{},"boost":{},"expiry":{},"connected":{},"target":{},"event":{}}}"#,
        p.base,
        p.auto,
        p.due,
        p.full,
        p.boost,
        p.expiry,
        p.connected,
        p.target(),
        event
    );
    Ok(())
}
fn main() -> ExitCode {
    let args: Vec<_> = env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--help") {
        println!("{HELP}");
        return ExitCode::SUCCESS;
    }
    match execute(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("{msg}");
            ExitCode::from(2)
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    const SAMPLE: Sample = Sample {
        now: 1_800_000_000,
        day: 15,
        level: 60,
        ac: 1,
        full: false,
        boot: 1,
    };
    fn init() -> Plan {
        let mut p = Plan {
            base: 60,
            auto: true,
            due: 0,
            full: 0,
            boost: 0,
            expiry: 0,
            connected: false,
        };
        p.step("save", 60, SAMPLE).unwrap();
        p
    }
    #[test]
    fn eligibility_and_skip() {
        for day in 15..=25 {
            for level in -1..=100 {
                for ac in -1..=1 {
                    for goal in [80, 100] {
                        let mut p = init();
                        let now = if goal == 80 { p.due } else { p.full };
                        let s = Sample {
                            now,
                            day,
                            level,
                            ac,
                            ..SAMPLE
                        };
                        let ok = ac == 1 && (50..=70).contains(&level);
                        assert_eq!(p.step("check", 0, s), Ok(if ok { goal } else { -goal }));
                        assert_eq!(p.target(), if ok { goal } else { 60 });
                        assert_eq!(
                            p.step(
                                "check",
                                0,
                                Sample {
                                    now: now + 1,
                                    ..SAMPLE
                                }
                            ),
                            Ok(0)
                        );
                        assert_eq!(p.target(), if ok { goal } else { 60 });
                        if goal == 100 {
                            assert_eq!(p.due, now + day * DAY);
                            assert_eq!(p.full, now + 45 * DAY);
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn manual_and_restore() {
        let mut plan = init();
        plan.step(
            "once",
            100,
            Sample {
                level: 97,
                ..SAMPLE
            },
        )
        .unwrap();
        assert_eq!(plan.target(), 100);
        for r in [
            Sample { ac: 0, ..SAMPLE },
            Sample { boot: 0, ..SAMPLE },
            Sample {
                now: SAMPLE.now + TIMEOUT,
                ..SAMPLE
            },
            Sample {
                level: 100,
                ..SAMPLE
            },
        ] {
            let mut copy = plan;
            copy.step("check", 0, r).unwrap();
            assert_eq!(copy.target(), 60);
        }
    }
    #[test]
    fn reject_bad_limits() {
        for bad in [0, 39, 101, i64::MAX] {
            assert!(init().step("save", bad, SAMPLE).is_err());
        }
        assert!(init().step("once", 60, SAMPLE).is_err());
    }
    #[test]
    fn paused_then_overdue() {
        let mut p = init();
        p.step("pause", 0, SAMPLE).unwrap();
        let late = Sample {
            now: p.full + 60 * DAY,
            ..SAMPLE
        };
        assert_eq!(p.step("check", 0, late), Ok(0));
        p.step("resume", 0, late).unwrap();
        assert_eq!(p.step("check", 0, late), Ok(100));
        assert_eq!(p.full, late.now + 45 * DAY);
    }
}
