// SPDX-License-Identifier: GPL-3.0-only
//! The repeats the editor offers and builds (Models.kt Repeat, RepeatRule.kt).

use crate::cal::rrule::parts;
use crate::cal::time::{weekday_name, Date, LocalDT, Zone};

pub const MAX_INTERVAL: u32 = 99;
pub const MAX_COUNT: u32 = 999;

/// The simple repeats; anything else is kept as it is ("Custom").
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Repeat {
    Never,
    Daily,
    Weekly,
    Monthly,
    Yearly,
    Custom,
}

impl Repeat {
    pub fn of(rrule: Option<&str>) -> Repeat {
        let Some(r) = rrule.filter(|r| !r.trim().is_empty()) else { return Repeat::Never };
        let p = parts(r);
        let freq = p.get("FREQ").map(String::as_str).unwrap_or("");
        let simple = p.iter().all(|(k, v)| match k.as_str() {
            "FREQ" | "WKST" => true,
            "INTERVAL" => v == "1",
            "BYDAY" => freq == "WEEKLY" && crate::cal::time::weekday_code(v).is_some(),
            "BYMONTHDAY" => freq == "MONTHLY" && v.len() <= 2 && v.chars().all(|c| c.is_ascii_digit()),
            _ => false,
        });
        if !simple {
            return Repeat::Custom;
        }
        match freq {
            "DAILY" => Repeat::Daily,
            "WEEKLY" => Repeat::Weekly,
            "MONTHLY" => Repeat::Monthly,
            "YEARLY" => Repeat::Yearly,
            _ => Repeat::Custom,
        }
    }

    /// The RRULE for a simple repeat, tied to the start day (weekday, day of the month).
    pub fn rule(self, start: Date, custom: Option<&str>) -> Option<String> {
        match self {
            Repeat::Never => None,
            Repeat::Daily => Some("FREQ=DAILY".into()),
            Repeat::Weekly => Some(format!("FREQ=WEEKLY;BYDAY={}", weekday_name(start.weekday()))),
            Repeat::Monthly => Some(format!("FREQ=MONTHLY;BYMONTHDAY={}", start.d)),
            Repeat::Yearly => Some("FREQ=YEARLY".into()),
            Repeat::Custom => custom.map(str::to_string),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Freq {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

impl Freq {
    pub fn name(self) -> &'static str {
        match self {
            Freq::Daily => "DAILY",
            Freq::Weekly => "WEEKLY",
            Freq::Monthly => "MONTHLY",
            Freq::Yearly => "YEARLY",
        }
    }
}

/// Every [interval] days/weeks/months/years from the start day, ending never, on [until] (the last
/// day, inclusive) or after [count] times.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RepeatRule {
    pub freq: Freq,
    pub interval: u32,
    pub until: Option<Date>,
    pub count: Option<u32>,
}

impl RepeatRule {
    pub fn new(freq: Freq) -> RepeatRule {
        RepeatRule { freq, interval: 1, until: None, count: None }
    }

    /// [rrule] when the custom sheet can show and build it again; None for anything else.
    pub fn parse(rrule: Option<&str>, zone: &Zone) -> Option<RepeatRule> {
        let r = rrule.filter(|r| !r.trim().is_empty())?;
        let p = parts(r);
        let freq = match p.get("FREQ")?.as_str() {
            "DAILY" => Freq::Daily,
            "WEEKLY" => Freq::Weekly,
            "MONTHLY" => Freq::Monthly,
            "YEARLY" => Freq::Yearly,
            _ => return None,
        };
        let allowed = ["FREQ", "INTERVAL", "UNTIL", "COUNT", "WKST", "BYDAY", "BYMONTHDAY"];
        if !p.keys().all(|k| allowed.contains(&k.as_str())) {
            return None;
        }
        if let Some(d) = p.get("BYDAY") {
            if !(freq == Freq::Weekly && crate::cal::time::weekday_code(d).is_some()) {
                return None;
            }
        }
        if let Some(d) = p.get("BYMONTHDAY") {
            if !(freq == Freq::Monthly && d.len() <= 2 && d.chars().all(|c| c.is_ascii_digit())) {
                return None;
            }
        }
        let interval = match p.get("INTERVAL") {
            Some(i) => i.parse::<u32>().ok()?,
            None => 1,
        };
        if !(1..=MAX_INTERVAL).contains(&interval) {
            return None;
        }
        let count = match p.get("COUNT") {
            Some(c) => Some(c.parse::<u32>().ok().filter(|c| (1..=MAX_COUNT).contains(c))?),
            None => None,
        };
        let until = match p.get("UNTIL") {
            Some(u) => {
                let t = LocalDT::parse_ical(u)?;
                Some(if u.len() == 8 {
                    t.date
                } else if u.ends_with('Z') {
                    zone.local_at(t.naive_ms()).date
                } else {
                    t.date
                })
            }
            None => None,
        };
        if until.is_some() && count.is_some() {
            return None;
        }
        Some(RepeatRule { freq, interval, until, count })
    }

    /// The RRULE for this repeat on an event starting on [start]. All-day events get a date UNTIL;
    /// timed ones the last moment of the until day in [zone], in UTC.
    pub fn build(&self, start: Date, all_day: bool, zone: &Zone) -> String {
        let mut s = format!("FREQ={}", self.freq.name());
        if self.interval > 1 {
            s.push_str(&format!(";INTERVAL={}", self.interval));
        }
        match self.freq {
            Freq::Weekly => s.push_str(&format!(";BYDAY={}", weekday_name(start.weekday()))),
            Freq::Monthly => s.push_str(&format!(";BYMONTHDAY={}", start.d)),
            _ => {}
        }
        if let Some(c) = self.count {
            s.push_str(&format!(";COUNT={c}"));
        }
        if let Some(u) = self.until {
            if all_day {
                s.push_str(&format!(";UNTIL={}", u.ical()));
            } else {
                let last = zone.to_ms(LocalDT::new(u, 23, 59, 59));
                s.push_str(&format!(";UNTIL={}Z", LocalDT::from_naive_ms(last).ical()));
            }
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeats() {
        assert_eq!(Repeat::of(Some("FREQ=WEEKLY;BYDAY=MO")), Repeat::Weekly);
        assert_eq!(Repeat::of(Some("FREQ=WEEKLY;BYDAY=MO,TU")), Repeat::Custom);
        assert_eq!(Repeat::of(None), Repeat::Never);
        let z = Zone::named("Europe/Brussels").unwrap();
        let start = Date::new(2026, 11, 2).unwrap();
        let r = RepeatRule { freq: Freq::Weekly, interval: 2, until: Date::new(2027, 1, 5), count: None };
        let s = r.build(start, false, &z);
        assert_eq!(s, "FREQ=WEEKLY;INTERVAL=2;BYDAY=MO;UNTIL=20270105T225959Z");
        assert_eq!(RepeatRule::parse(Some(&s), &z), Some(r));
        assert_eq!(RepeatRule::parse(Some("FREQ=WEEKLY;BYDAY=MO,TU"), &z), None);
        assert_eq!(RepeatRule::parse(Some("FREQ=DAILY;COUNT=10"), &z).unwrap().count, Some(10));
    }
}
