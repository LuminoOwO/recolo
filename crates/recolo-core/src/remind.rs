//! Reminders and alarms on pins.
//!
//! Times are wall-clock times ("2027-01-31T08:00"), the way people mean them: 8 o'clock is 8 o'clock
//! wherever the device is. The app and the phone work out when that is (this crate knows no time zones).

use crate::{err, Result};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Repeat {
    Daily,
    /// Monday to Friday.
    Weekdays,
    Weekly,
    Monthly,
    Yearly,
    /// Once (also for kinds this version doesn't know).
    #[default]
    #[serde(other)]
    Once,
}

impl Repeat {
    pub fn is_once(&self) -> bool {
        *self == Repeat::Once
    }

    pub fn parse(s: &str) -> Result<Repeat> {
        Ok(match s.trim().to_lowercase().as_str() {
            "" | "once" | "none" => Repeat::Once,
            "daily" => Repeat::Daily,
            "weekdays" => Repeat::Weekdays,
            "weekly" => Repeat::Weekly,
            "monthly" => Repeat::Monthly,
            "yearly" => Repeat::Yearly,
            _ => return err(format!("unknown repeat '{s}' (use once, daily, weekdays, weekly, monthly or yearly)")),
        })
    }
}

/// When a pin reminds, and how far that got.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Remind {
    /// The (first) time.
    pub at: String,
    #[serde(default, skip_serializing_if = "Repeat::is_once")]
    pub repeat: Repeat,
    /// Rings like an alarm clock until someone reacts, instead of a notification.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub loud: bool,
    /// The pin is an alarm clock of its own: it shows the time in big digits, and stays when it's done.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub clock: bool,
    /// Switched off, but kept.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub off: bool,
    /// The last time someone saw to, so it doesn't come up again on the other devices.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seen: Option<String>,
    /// Put off until then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snooze: Option<String>,
}

/// Checks a time and writes it the one way it's stored: "2027-1-31 8:00" → "2027-01-31T08:00".
pub fn wall_time(s: &str) -> Result<String> {
    let bad = || crate::Error(format!("'{s}' isn't a date and time (write it like 2027-01-31 08:00)"));
    let (d, t) = s.trim().split_once(['T', ' ']).ok_or_else(bad)?;
    let nums = |s: &str, sep: char| -> Option<Vec<u32>> { s.trim().split(sep).map(|n| (n.len() <= 4 && n.bytes().all(|b| b.is_ascii_digit())).then(|| n.parse().ok()).flatten()).collect() };
    let (d, t) = (nums(d, '-').ok_or_else(bad)?, nums(t, ':').ok_or_else(bad)?);
    let (&[y, m, day], [h, min, ..]) = (d.as_slice(), t.as_slice()) else { return Err(bad()) };
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let days = match m {
        2 => 28 + u32::from(leap),
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return Err(bad()),
    };
    if !(1970..=9999).contains(&y) || day == 0 || day > days || *h > 23 || *min > 59 || t.len() > 3 {
        return Err(bad());
    }
    Ok(format!("{y:04}-{m:02}-{day:02}T{h:02}:{min:02}"))
}

impl Remind {
    pub fn checked(mut self) -> Result<Remind> {
        self.at = wall_time(&self.at)?;
        self.seen = self.seen.map(|t| wall_time(&t)).transpose()?;
        self.snooze = self.snooze.map(|t| wall_time(&t)).transpose()?;
        Ok(self)
    }

    /// "2027-01-31 08:00, daily" for lists.
    pub fn describe(&self) -> String {
        let mut s = self.at.replace('T', " ");
        if !self.repeat.is_once() {
            s += &format!(", {}", serde_json::to_value(self.repeat).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default());
        }
        if self.off {
            s += ", off";
        } else if self.repeat.is_once() && self.seen.as_deref().is_some_and(|t| t >= self.at.as_str()) && self.snooze.is_none() {
            s += ", done";
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_checked_and_written_one_way() {
        assert_eq!(wall_time("2027-1-31 8:00").unwrap(), "2027-01-31T08:00");
        assert_eq!(wall_time("2028-02-29T23:59:10").unwrap(), "2028-02-29T23:59");
        for bad in ["", "8:00", "2027-02-29 08:00", "2027-13-01 08:00", "2027-01-31 24:00", "2027-01-31T08", "+027-01-31 08:00", "2027-01-31 08:00:00:00", "2027-01-31T08:00Z"] {
            assert!(wall_time(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn unknown_repeats_ring_once() {
        let r: Remind = serde_json::from_str(r#"{"at":"2027-01-31T08:00","repeat":"every other full moon"}"#).unwrap();
        assert_eq!(r.repeat, Repeat::Once);
        assert_eq!(serde_json::to_string(&r).unwrap(), r#"{"at":"2027-01-31T08:00"}"#);
    }
}
