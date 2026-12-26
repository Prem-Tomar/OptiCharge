// SPDX-License-Identifier: GPL-3.0-only
//! Only the decimal digits in the single BatteryHealthCharging value may change.
use crate::Result;
use std::ops::Range;
#[derive(Debug)]
pub struct Preference {
    pub value: i64,
    range: Range<usize>,
    encoding: Option<bool>,
}
fn ascii_units(raw: &[u8], enc: Option<bool>) -> Vec<u8> {
    if let Some(big) = enc {
        raw.chunks_exact(2)
            .map(|pair| {
                if pair[big as usize ^ 1] == 0 {
                    pair[big as usize]
                } else {
                    b'?'
                }
            })
            .collect()
    } else {
        raw.to_vec()
    }
}
impl Preference {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let (start, enc) = if bytes.starts_with(&[255, 254]) {
            (2, Some(false))
        } else if bytes.starts_with(&[254, 255]) {
            (2, Some(true))
        } else if bytes.starts_with(&[239, 187, 191]) {
            (3, None)
        } else {
            (0, None)
        };
        let scale = if enc.is_some() { 2 } else { 1 };
        if bytes.len() > 1024 * 1024 || !(bytes.len() - start).is_multiple_of(scale) {
            return Err("Unsupported MyASUS configuration size.".into());
        }
        let buf = ascii_units(&bytes[start..], enc);
        if buf.contains(&0) {
            return Err("Unsupported MyASUS encoding.".into());
        }
        let mut pos = 0;
        let (mut active, mut seen, mut out) = (false, false, None);
        for line in buf.split_inclusive(|&c| c == b'\n') {
            let l = line.trim_ascii();
            if l.starts_with(b"[") {
                active = l.eq_ignore_ascii_case(b"[BatteryHealthCharging]");
                if active && seen {
                    return Err("Duplicate MyASUS section.".into());
                }
                seen |= active;
            } else if active {
                if let Some(eq) = line.iter().position(|&c| c == b'=') {
                    if line[..eq].trim_ascii().eq_ignore_ascii_case(b"value") {
                        if out.is_some() {
                            return Err("Ambiguous MyASUS setting.".into());
                        }
                        let text = line[eq + 1..].trim_ascii_start();
                        let digits = text.iter().take_while(|v| v.is_ascii_digit()).count();
                        let rest = text[digits..].trim_ascii();
                        if digits == 0
                            || digits > 3
                            || !matches!(rest.first(), None | Some(b'#' | b';'))
                        {
                            return Err("Invalid MyASUS value.".into());
                        }
                        let value = std::str::from_utf8(&text[..digits])?.parse::<i64>()?;
                        if !(40..=100).contains(&value) {
                            return Err("Unknown MyASUS limit format.".into());
                        }
                        let offset = start + scale * (pos + line.len() - text.len());
                        out = Some(Self {
                            value,
                            range: offset..offset + digits * scale,
                            encoding: enc,
                        });
                    }
                }
            }
            pos += line.len();
        }
        out.ok_or_else(|| "No recognized MyASUS charge preference.".into())
    }
    pub fn replace(self, mut data: Vec<u8>, target: i64) -> Result<Vec<u8>> {
        if !(40..=100).contains(&target) {
            return Err("Invalid target.".into());
        }
        let digits = target.to_string();
        let bytes = match self.encoding {
            None => digits.into_bytes(),
            Some(big) => digits
                .bytes()
                .flat_map(|c| if big { [0, c] } else { [c, 0] })
                .collect(),
        };
        data.splice(self.range, bytes);
        Ok(data)
    }
}
pub fn sync<F>(
    data: Vec<u8>,
    target: i64,
    mut save: F,
    firmware: impl FnOnce() -> Result<()>,
) -> Result<()>
where
    F: FnMut(&[u8], &[u8]) -> Result<()>,
{
    let pref = Preference::parse(&data)?;
    if pref.value == target {
        return firmware();
    }
    let changed = pref.replace(data.clone(), target)?;
    save(&data, &changed)?;
    if let Err(e) = firmware() {
        save(&changed, &data)
            .map_err(|_| format!("{e}. MyASUS rollback failed. Check the current limit."))?;
        return Err(e);
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    const FILE:&str="[Keyboard]\r\nvalue=17\r\n[BatteryHealthCharging]\r\nversion=3\r\nvalue=80 ; keep\r\n[Other]\r\nvalue=5";
    #[test]
    fn round_trip() -> Result<()> {
        for bom in [&[255u8, 254][..], &[254, 255], &[239, 187, 191], &[]] {
            let mut data = bom.to_vec();
            for b in FILE.bytes() {
                match bom {
                    [255, 254] => data.extend([b, 0]),
                    [254, 255] => data.extend([0, b]),
                    _ => data.push(b),
                }
            }
            let orig = data.clone();
            for n in [60, 100, 80] {
                data = Preference::parse(&data)?.replace(data, n)?;
                assert_eq!(Preference::parse(&data)?.value, n);
            }
            assert_eq!(data, orig);
        }
        assert!(Preference::parse(FILE.repeat(2).as_bytes()).is_err());
        assert!(Preference::parse(b"").is_err());
        Ok(())
    }
    #[test]
    fn refuses_and_restores() {
        let mut data = FILE.as_bytes().to_vec();
        let result = sync(
            data.clone(),
            60,
            |old, new| {
                assert_eq!(old, data);
                data = new.to_vec();
                Ok(())
            },
            || Err("refused".into()),
        );
        assert!(result.is_err());
        assert_eq!(data, FILE.as_bytes())
    }
}
