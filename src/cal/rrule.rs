// SPDX-License-Identifier: GPL-3.0-only
//! Repeating events (RFC 5545 RRULE): every occurrence of a rule from its DTSTART, in the event's
//! own wall-clock time. On Android the calendar storage worked these out (Instances); here DateCtrl
//! does, for the rules calendars use: DAILY to YEARLY (and HOURLY/MINUTELY) with INTERVAL, COUNT,
//! UNTIL, BYMONTH, BYWEEKNO, BYYEARDAY, BYMONTHDAY, BYDAY (with ordinals), BYHOUR, BYMINUTE,
//! BYSECOND, BYSETPOS and WKST.

use std::collections::BTreeMap;

use crate::cal::time::{month_len, nth_weekday, weekday_code, Date, LocalDT};

/// The parts of a rule, upper case: "FREQ=WEEKLY;BYDAY=MO" → {FREQ: WEEKLY, BYDAY: MO}.
pub fn parts(rule: &str) -> BTreeMap<String, String> {
    let rule = rule.trim();
    let rule = rule.strip_prefix("RRULE:").unwrap_or(rule);
    rule.to_uppercase()
        .split(';')
        .filter_map(|p| {
            let (k, v) = p.split_once('=')?;
            Some((k.trim().to_string(), v.trim().to_string()))
        })
        .collect()
}

/// "2MO" → (Some(2), 1), "-1SU" → (Some(-1), 7), "WE" → (None, 3).
pub fn split_byday(s: &str) -> Option<(Option<i32>, u32)> {
    let s = s.trim();
    if s.len() < 2 {
        return None;
    }
    let (num, day) = s.split_at(s.len() - 2);
    let wd = weekday_code(day)?;
    if num.is_empty() || num == "+" {
        return Some((None, wd));
    }
    let n: i32 = num.parse().ok()?;
    if n == 0 || n.abs() > 53 {
        return None;
    }
    Some((Some(n), wd))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Freq {
    Secondly,
    Minutely,
    Hourly,
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Until {
    /// A date: the last day an occurrence may fall on.
    Date(Date),
    /// A UTC time (milliseconds).
    Utc(i64),
    /// A floating time, in the event's own zone.
    Local(LocalDT),
}

#[derive(Clone, Debug)]
pub struct Rule {
    pub freq: Freq,
    pub interval: i64,
    pub count: Option<u32>,
    pub until: Option<Until>,
    pub by_month: Vec<u32>,
    pub by_week_no: Vec<i32>,
    pub by_year_day: Vec<i32>,
    pub by_month_day: Vec<i32>,
    pub by_day: Vec<(Option<i32>, u32)>,
    pub by_hour: Vec<u32>,
    pub by_minute: Vec<u32>,
    pub by_second: Vec<u32>,
    pub by_set_pos: Vec<i32>,
    pub wkst: u32,
}

fn nums<T: std::str::FromStr>(v: Option<&String>) -> Vec<T> {
    v.map(|v| v.split(',').take(400).filter_map(|x| x.trim().parse().ok()).collect()).unwrap_or_default()
}

impl Rule {
    pub fn parse(rule: &str) -> Option<Rule> {
        let p = parts(rule);
        let freq = match p.get("FREQ")?.as_str() {
            "SECONDLY" => Freq::Secondly,
            "MINUTELY" => Freq::Minutely,
            "HOURLY" => Freq::Hourly,
            "DAILY" => Freq::Daily,
            "WEEKLY" => Freq::Weekly,
            "MONTHLY" => Freq::Monthly,
            "YEARLY" => Freq::Yearly,
            _ => return None,
        };
        let until = p.get("UNTIL").and_then(|u| {
            let t = LocalDT::parse_ical(u)?;
            Some(if u.len() == 8 {
                Until::Date(t.date)
            } else if u.ends_with('Z') {
                Until::Utc(t.naive_ms())
            } else {
                Until::Local(t)
            })
        });
        let interval = p.get("INTERVAL").and_then(|i| i.parse::<i64>().ok()).filter(|i| *i >= 1).unwrap_or(1).min(10_000);
        Some(Rule {
            freq,
            interval,
            count: p.get("COUNT").and_then(|c| c.parse().ok()),
            until,
            by_month: nums::<u32>(p.get("BYMONTH")).into_iter().filter(|m| (1..=12).contains(m)).collect(),
            by_week_no: nums::<i32>(p.get("BYWEEKNO")).into_iter().filter(|w| *w != 0 && w.abs() <= 53).collect(),
            by_year_day: nums::<i32>(p.get("BYYEARDAY")).into_iter().filter(|d| *d != 0 && d.abs() <= 366).collect(),
            by_month_day: nums::<i32>(p.get("BYMONTHDAY")).into_iter().filter(|d| *d != 0 && d.abs() <= 31).collect(),
            by_day: p.get("BYDAY").map(|v| v.split(',').take(60).filter_map(split_byday).collect()).unwrap_or_default(),
            by_hour: nums::<u32>(p.get("BYHOUR")).into_iter().filter(|h| *h < 24).collect(),
            by_minute: nums::<u32>(p.get("BYMINUTE")).into_iter().filter(|m| *m < 60).collect(),
            by_second: nums::<u32>(p.get("BYSECOND")).into_iter().filter(|s| *s < 60).collect(),
            by_set_pos: nums::<i32>(p.get("BYSETPOS")).into_iter().filter(|s| *s != 0 && s.abs() <= 366).collect(),
            wkst: p.get("WKST").and_then(|w| weekday_code(w)).unwrap_or(1),
        })
    }

    /// The days of a month the BYMONTHDAY / BYDAY parts pick (BYDAY ordinals count in the month).
    fn month_days(&self, y: i32, m: u32) -> Vec<Date> {
        let len = month_len(y, m) as i32;
        let md: Option<Vec<u32>> = (!self.by_month_day.is_empty()).then(|| self.by_month_day.iter().map(|&d| if d < 0 { len + d + 1 } else { d }).filter(|d| *d >= 1 && *d <= len).map(|d| d as u32).collect());
        let bd: Option<Vec<u32>> = (!self.by_day.is_empty()).then(|| {
            let mut v = vec![];
            for &(n, wd) in &self.by_day {
                match n {
                    Some(n) => {
                        if let Some(d) = nth_weekday(y, m, n, wd) {
                            v.push(d.d);
                        }
                    }
                    None => {
                        let mut d = Date { y, m, d: 1 }.next_weekday(wd, false);
                        while d.m == m {
                            v.push(d.d);
                            d = d.add_days(7);
                        }
                    }
                }
            }
            v
        });
        let mut days: Vec<u32> = match (md, bd) {
            (Some(a), Some(b)) => a.into_iter().filter(|d| b.contains(d)).collect(),
            (Some(a), None) => a,
            (None, Some(b)) => b,
            (None, None) => vec![],
        };
        days.sort();
        days.dedup();
        days.into_iter().map(|d| Date { y, m, d }).collect()
    }

    /// The days of a year that BYDAY picks with ordinals counting in the year ("20MO").
    fn year_days_by_day(&self, y: i32) -> Vec<Date> {
        let first = Date { y, m: 1, d: 1 };
        let last = Date { y, m: 12, d: 31 };
        let mut v = vec![];
        for &(n, wd) in &self.by_day {
            match n {
                Some(n) if n > 0 => {
                    let d = first.next_weekday(wd, false).add_days((n as i64 - 1) * 7);
                    if d.y == y {
                        v.push(d);
                    }
                }
                Some(n) => {
                    let back = (last.weekday() as i64 - wd as i64).rem_euclid(7);
                    let d = last.add_days(-back - ((-n) as i64 - 1) * 7);
                    if d.y == y {
                        v.push(d);
                    }
                }
                None => {
                    let mut d = first.next_weekday(wd, false);
                    while d.y == y {
                        v.push(d);
                        d = d.add_days(7);
                    }
                }
            }
        }
        v
    }

    fn weekday_ok(&self, d: Date) -> bool {
        self.by_day.is_empty() || self.by_day.iter().any(|(_, wd)| *wd == d.weekday())
    }

    fn month_ok(&self, d: Date) -> bool {
        self.by_month.is_empty() || self.by_month.contains(&d.m)
    }

    fn month_day_ok(&self, d: Date) -> bool {
        let len = month_len(d.y, d.m) as i32;
        self.by_month_day.is_empty() || self.by_month_day.iter().any(|&x| (if x < 0 { len + x + 1 } else { x }) == d.d as i32)
    }

    fn year_day_ok(&self, d: Date) -> bool {
        let len = if crate::cal::time::is_leap(d.y) { 366 } else { 365 };
        let yd = d.day_of_year() as i32;
        self.by_year_day.is_empty() || self.by_year_day.iter().any(|&x| (if x < 0 { len + x + 1 } else { x }) == yd)
    }

    /// The candidate days of the period starting at [p] (a year, month, week or day).
    fn period_days(&self, p: Date, start: LocalDT) -> Vec<Date> {
        let mut out: Vec<Date> = match self.freq {
            Freq::Yearly => {
                let y = p.y;
                if !self.by_year_day.is_empty() {
                    let len = if crate::cal::time::is_leap(y) { 366 } else { 365 };
                    self.by_year_day.iter().map(|&x| if x < 0 { len + x + 1 } else { x }).filter(|x| *x >= 1 && *x <= len).map(|x| Date { y, m: 1, d: 1 }.add_days(x as i64 - 1)).filter(|d| self.month_ok(*d) && self.month_day_ok(*d) && self.weekday_ok(*d)).collect()
                } else if !self.by_week_no.is_empty() {
                    // ISO-style weeks starting on WKST; the days BYDAY names, or DTSTART's weekday.
                    let jan4 = Date { y, m: 1, d: 4 };
                    let week1 = jan4.add_days(-((jan4.weekday() as i64 - self.wkst as i64).rem_euclid(7)));
                    let next_week1 = {
                        let j = Date { y: y + 1, m: 1, d: 4 };
                        j.add_days(-((j.weekday() as i64 - self.wkst as i64).rem_euclid(7)))
                    };
                    let weeks = (next_week1.days() - week1.days()) / 7;
                    let mut v = vec![];
                    for &w in &self.by_week_no {
                        let w = if w < 0 { weeks + w as i64 + 1 } else { w as i64 };
                        if w < 1 || w > weeks {
                            continue;
                        }
                        for i in 0..7 {
                            let d = week1.add_days((w - 1) * 7 + i);
                            let wd_ok = if self.by_day.is_empty() { d.weekday() == start.date.weekday() } else { self.weekday_ok(d) };
                            if wd_ok && self.month_ok(d) {
                                v.push(d);
                            }
                        }
                    }
                    v
                } else if self.by_day.is_empty() && self.by_month_day.is_empty() {
                    let months = if self.by_month.is_empty() { vec![start.date.m] } else { self.by_month.clone() };
                    months.into_iter().filter_map(|m| Date::new(y, m, start.date.d)).collect()
                } else if self.by_month.is_empty() && self.by_month_day.is_empty() {
                    self.year_days_by_day(y)
                } else {
                    let months = if self.by_month.is_empty() { (1..=12).collect() } else { self.by_month.clone() };
                    months.into_iter().flat_map(|m| self.month_days(y, m)).collect()
                }
            }
            Freq::Monthly => {
                if !self.month_ok(p) {
                    vec![]
                } else if self.by_day.is_empty() && self.by_month_day.is_empty() {
                    Date::new(p.y, p.m, start.date.d).into_iter().collect()
                } else {
                    self.month_days(p.y, p.m)
                }
            }
            Freq::Weekly => (0..7)
                .map(|i| p.add_days(i))
                .filter(|d| if self.by_day.is_empty() { d.weekday() == start.date.weekday() } else { self.weekday_ok(*d) })
                .filter(|d| self.month_ok(*d))
                .collect(),
            _ => {
                let d = p;
                if self.month_ok(d) && self.month_day_ok(d) && self.weekday_ok(d) && self.year_day_ok(d) { vec![d] } else { vec![] }
            }
        };
        out.sort();
        out.dedup();
        out
    }

    fn times(&self, start: LocalDT) -> Vec<u32> {
        let hs = if self.by_hour.is_empty() { vec![start.hour()] } else { self.by_hour.clone() };
        let ms = if self.by_minute.is_empty() { vec![start.minute()] } else { self.by_minute.clone() };
        let ss = if self.by_second.is_empty() { vec![start.second()] } else { self.by_second.clone() };
        let mut v = vec![];
        for h in &hs {
            for m in &ms {
                for s in &ss {
                    v.push(h * 3600 + m * 60 + s);
                }
            }
        }
        v.sort();
        v.dedup();
        v
    }

    /// The start of period number [k] (k = 0 holds DTSTART).
    fn period(&self, start: LocalDT, k: i64) -> Date {
        let d = start.date;
        match self.freq {
            Freq::Yearly => Date { y: d.y + (k * self.interval) as i32, m: 1, d: 1 },
            Freq::Monthly => Date { y: d.y, m: d.m, d: 1 }.add_months(k * self.interval),
            Freq::Weekly => {
                let ws = d.add_days(-((d.weekday() as i64 - self.wkst as i64).rem_euclid(7)));
                ws.add_days(7 * k * self.interval)
            }
            _ => d.add_days(k * self.interval),
        }
    }

    /// How many periods lie before [day] (to jump close to a window without counting through).
    fn periods_before(&self, start: LocalDT, day: Date) -> i64 {
        let d = start.date;
        let n = match self.freq {
            Freq::Yearly => (day.y - d.y) as i64,
            Freq::Monthly => (day.y - d.y) as i64 * 12 + day.m as i64 - d.m as i64,
            Freq::Weekly => (day.days() - d.days()) / 7,
            _ => day.days() - d.days(),
        };
        (n / self.interval - 1).max(0)
    }

    /// Calls [f] with every occurrence from DTSTART on, in order, until [f] returns false, the rule
    /// ends, or an occurrence lies after [end] (milliseconds). DTSTART itself always counts as the
    /// first occurrence. [to_ms] turns a wall-clock time into an instant (for UNTIL and [end]).
    /// Without COUNT, the periods before [from] are skipped.
    pub fn expand(&self, start: LocalDT, from: Option<Date>, end: i64, to_ms: &dyn Fn(LocalDT) -> i64, mut f: impl FnMut(LocalDT) -> bool) {
        let until_ok = |t: LocalDT| -> bool {
            match self.until {
                None => true,
                Some(Until::Date(d)) => t.date <= d,
                Some(Until::Utc(u)) => to_ms(t) <= u,
                Some(Until::Local(l)) => t <= l,
            }
        };
        if !until_ok(start) || to_ms(start) > end {
            return;
        }
        if !f(start) {
            return;
        }
        let mut count = 1u32;
        if self.count.is_some_and(|c| c <= 1) {
            return;
        }
        if matches!(self.freq, Freq::Hourly | Freq::Minutely | Freq::Secondly) {
            let unit: i64 = match self.freq {
                Freq::Hourly => 3_600_000,
                Freq::Minutely => 60_000,
                _ => 1000,
            } * self.interval;
            let mut k: i64 = 1;
            if self.count.is_none() {
                if let Some(fd) = from {
                    k = ((fd.utc_ms() - start.naive_ms()) / unit - 1).max(1);
                }
            }
            let mut misses = 0;
            for _ in 0..500_000 {
                let t = LocalDT::from_naive_ms(start.naive_ms() + k * unit);
                k += 1;
                let d = t.date;
                let ok = self.month_ok(d) && self.month_day_ok(d) && self.weekday_ok(d) && self.year_day_ok(d) && (self.by_hour.is_empty() || self.by_hour.contains(&t.hour())) && (self.by_minute.is_empty() || self.by_minute.contains(&t.minute()));
                if !until_ok(t) || to_ms(t) > end {
                    return;
                }
                if !ok {
                    misses += 1;
                    if misses > 100_000 {
                        return;
                    }
                    continue;
                }
                misses = 0;
                if !f(t) {
                    return;
                }
                count += 1;
                if self.count.is_some_and(|c| count >= c) {
                    return;
                }
            }
            return;
        }
        let times = self.times(start);
        let mut k = 0;
        if self.count.is_none() {
            if let Some(fd) = from {
                k = self.periods_before(start, fd);
            }
        }
        let mut empty = 0;
        for _ in 0..200_000 {
            let p = self.period(start, k);
            k += 1;
            let mut set: Vec<LocalDT> = vec![];
            for d in self.period_days(p, start) {
                for &s in &times {
                    set.push(LocalDT { date: d, secs: s });
                }
            }
            if !self.by_set_pos.is_empty() && !set.is_empty() {
                let n = set.len() as i32;
                let mut picked: Vec<LocalDT> = self.by_set_pos.iter().filter_map(|&pos| {
                    let i = if pos > 0 { pos - 1 } else { n + pos };
                    (0..n).contains(&i).then(|| set[i as usize])
                }).collect();
                picked.sort();
                picked.dedup();
                set = picked;
            }
            if set.is_empty() {
                empty += 1;
                // A rule that never matches (31 February) mustn't loop for ever.
                if empty > 3000 {
                    return;
                }
                // Past the window already: nothing later can be in it.
                if p.utc_ms() > end.saturating_add(2 * crate::cal::time::DAY_MS) {
                    return;
                }
                continue;
            }
            empty = 0;
            for t in set {
                if t <= start {
                    continue;
                }
                if !until_ok(t) || to_ms(t) > end {
                    return;
                }
                if !f(t) {
                    return;
                }
                count += 1;
                if self.count.is_some_and(|c| count >= c) {
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn occ(rule: &str, start: LocalDT, n: usize) -> Vec<String> {
        let r = Rule::parse(rule).unwrap();
        let mut v = vec![];
        r.expand(start, None, i64::MAX, &|t| t.naive_ms(), |t| {
            v.push(t.ical());
            v.len() < n
        });
        v
    }

    fn at(y: i32, m: u32, d: u32, h: u32) -> LocalDT {
        Date::new(y, m, d).unwrap().at(h, 0)
    }

    #[test]
    fn simple() {
        assert_eq!(occ("FREQ=DAILY;COUNT=3", at(2026, 1, 30, 9), 10), ["20260130T090000", "20260131T090000", "20260201T090000"]);
        assert_eq!(occ("FREQ=WEEKLY;BYDAY=MO,WE", at(2026, 11, 2, 9), 4), ["20261102T090000", "20261104T090000", "20261109T090000", "20261111T090000"]);
        assert_eq!(occ("FREQ=MONTHLY", at(2026, 1, 31, 9), 3), ["20260131T090000", "20260331T090000", "20260531T090000"]);
        assert_eq!(occ("FREQ=YEARLY", at(2024, 2, 29, 9), 2), ["20240229T090000", "20280229T090000"]);
        assert_eq!(occ("FREQ=MONTHLY;BYDAY=-1FR", at(2026, 1, 30, 9), 3), ["20260130T090000", "20260227T090000", "20260327T090000"]);
        assert_eq!(occ("FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1", at(2026, 1, 30, 9), 3), ["20260130T090000", "20260227T090000", "20260331T090000"]);
        assert_eq!(occ("FREQ=WEEKLY;INTERVAL=2;UNTIL=20261120", at(2026, 11, 2, 9), 10), ["20261102T090000", "20261116T090000"]);
        assert_eq!(occ("FREQ=YEARLY;BYMONTH=3;BYDAY=-1SU", at(2026, 3, 29, 2), 2), ["20260329T020000", "20270328T020000"]);
        assert_eq!(occ("FREQ=DAILY;UNTIL=20260131T080000Z", at(2026, 1, 30, 9), 10), ["20260130T090000"]);
        // Thanksgiving: the fourth Thursday of November.
        assert_eq!(occ("FREQ=YEARLY;BYMONTH=11;BYDAY=4TH", at(2026, 11, 26, 12), 3), ["20261126T120000", "20271125T120000", "20281123T120000"]);
        // The last day of every month.
        assert_eq!(occ("FREQ=MONTHLY;BYMONTHDAY=-1", at(2026, 1, 31, 8), 3), ["20260131T080000", "20260228T080000", "20260331T080000"]);
        // Every other Tuesday and Thursday, weeks starting on Sunday.
        assert_eq!(occ("FREQ=WEEKLY;INTERVAL=2;BYDAY=TU,TH;WKST=SU;COUNT=4", at(2026, 12, 1, 9), 10), ["20261201T090000", "20261203T090000", "20261215T090000", "20261217T090000"]);
        // A rule that never matches stops.
        assert_eq!(occ("FREQ=YEARLY;BYMONTH=2;BYMONTHDAY=30", at(2026, 1, 1, 9), 3), ["20260101T090000"]);
    }

    #[test]
    fn skip_ahead() {
        let r = Rule::parse("FREQ=DAILY").unwrap();
        let mut first = None;
        r.expand(at(2000, 1, 1, 9), Some(Date::new(2026, 6, 1).unwrap()), i64::MAX, &|t| t.naive_ms(), |t| {
            if t.date.y == 2026 {
                first = Some(t);
                return false;
            }
            true
        });
        assert!(first.unwrap().date <= Date::new(2026, 6, 1).unwrap());
    }
}
