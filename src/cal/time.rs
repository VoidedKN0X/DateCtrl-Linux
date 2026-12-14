// SPDX-License-Identifier: GPL-3.0-only
//! Dates, clock times and time zones (java.time on Android). Instants are milliseconds since the
//! epoch (UTC), as in Android's calendar storage; all-day events sit at UTC midnight with an
//! exclusive end. Time zones come from the phone's tz database through GLib (GTimeZone), or from a
//! VTIMEZONE's own rules when a TZID is no zone the phone knows.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

pub const DAY_MS: i64 = 86_400_000;
pub const HOUR_MS: i64 = 3_600_000;
pub const MINUTE_MS: i64 = 60_000;

/// A calendar date (proleptic Gregorian).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Date {
    pub y: i32,
    pub m: u32,
    pub d: u32,
}

/// Days from 1970-01-01 (Howard Hinnant's civil algorithms).
fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y as i64 - 1 } else { y as i64 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    ((if m <= 2 { y + 1 } else { y }) as i32, m, d)
}

pub fn is_leap(y: i32) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

pub fn month_len(y: i32, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if is_leap(y) => 29,
        _ => 28,
    }
}

impl Date {
    /// A valid date, or None ("31 February").
    pub fn new(y: i32, m: u32, d: u32) -> Option<Date> {
        if !(1..=12).contains(&m) || d == 0 || d > month_len(y, m) || !(1..=9999).contains(&y) {
            return None;
        }
        Some(Date { y, m, d })
    }
    pub fn from_days(days: i64) -> Date {
        let (y, m, d) = civil_from_days(days);
        Date { y, m, d }
    }
    pub fn days(self) -> i64 {
        days_from_civil(self.y, self.m, self.d)
    }
    pub fn add_days(self, n: i64) -> Date {
        Date::from_days(self.days() + n)
    }
    /// Monday = 1 … Sunday = 7 (ISO).
    pub fn weekday(self) -> u32 {
        ((self.days() + 3).rem_euclid(7) + 1) as u32
    }
    /// The same day [n] months later, clamped to the month's last day (java.time's plusMonths).
    pub fn add_months(self, n: i64) -> Date {
        let total = self.y as i64 * 12 + (self.m as i64 - 1) + n;
        let y = total.div_euclid(12) as i32;
        let m = (total.rem_euclid(12) + 1) as u32;
        Date { y, m, d: self.d.min(month_len(y, m)) }
    }
    pub fn first_of_month(self) -> Date {
        Date { d: 1, ..self }
    }
    pub fn day_of_year(self) -> u32 {
        (self.days() - Date { y: self.y, m: 1, d: 1 }.days()) as u32 + 1
    }
    /// ISO week number.
    pub fn iso_week(self) -> u32 {
        let thursday = self.add_days(4 - self.weekday() as i64);
        (thursday.day_of_year() - 1) / 7 + 1
    }
    /// The next [weekday] on or after this day (nextOrSame), or strictly after ([strict]).
    pub fn next_weekday(self, weekday: u32, strict: bool) -> Date {
        let mut diff = (weekday as i64 - self.weekday() as i64).rem_euclid(7);
        if strict && diff == 0 {
            diff = 7;
        }
        self.add_days(diff)
    }
    /// "20261113"
    pub fn ical(self) -> String {
        format!("{:04}{:02}{:02}", self.y, self.m, self.d)
    }
    /// "2026-11-13"
    pub fn iso(self) -> String {
        format!("{:04}-{:02}-{:02}", self.y, self.m, self.d)
    }
    pub fn parse_iso(s: &str) -> Option<Date> {
        let p: Vec<&str> = s.trim().split('-').collect();
        if p.len() != 3 {
            return None;
        }
        Date::new(p[0].parse().ok()?, p[1].parse().ok()?, p[2].parse().ok()?)
    }
    /// UTC midnight of this day (how all-day events are stored).
    pub fn utc_ms(self) -> i64 {
        self.days() * DAY_MS
    }
    pub fn from_utc_ms(ms: i64) -> Date {
        Date::from_days(ms.div_euclid(DAY_MS))
    }
    pub fn at(self, h: u32, mi: u32) -> LocalDT {
        LocalDT { date: self, secs: h * 3600 + mi * 60 }
    }
    pub fn start(self) -> LocalDT {
        LocalDT { date: self, secs: 0 }
    }
}

/// A wall-clock date and time without a zone.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct LocalDT {
    pub date: Date,
    /// Seconds into the day (0..86400).
    pub secs: u32,
}

impl LocalDT {
    pub fn new(date: Date, h: u32, mi: u32, s: u32) -> LocalDT {
        LocalDT { date, secs: (h * 3600 + mi * 60 + s).min(86_399) }
    }
    pub fn hour(self) -> u32 {
        self.secs / 3600
    }
    pub fn minute(self) -> u32 {
        self.secs / 60 % 60
    }
    pub fn second(self) -> u32 {
        self.secs % 60
    }
    /// As if it were UTC, in milliseconds (for arithmetic on wall-clock times).
    pub fn naive_ms(self) -> i64 {
        self.date.utc_ms() + self.secs as i64 * 1000
    }
    pub fn from_naive_ms(ms: i64) -> LocalDT {
        LocalDT { date: Date::from_utc_ms(ms), secs: (ms.rem_euclid(DAY_MS) / 1000) as u32 }
    }
    /// "20261113T090000"
    pub fn ical(self) -> String {
        format!("{}T{:02}{:02}{:02}", self.date.ical(), self.hour(), self.minute(), self.second())
    }
    /// "20261113", "20261113T0900", "20261113T090000" (a Z at the end is ignored).
    pub fn parse_ical(s: &str) -> Option<LocalDT> {
        let s = s.trim().trim_end_matches(['Z', 'z']);
        let b = s.as_bytes();
        if b.len() < 8 || !b[..8].iter().all(u8::is_ascii_digit) {
            return None;
        }
        let num = |a: usize, n: usize| -> Option<u32> { s.get(a..a + n)?.parse().ok() };
        let date = Date::new(num(0, 4)? as i32, num(4, 2)?, num(6, 2)?)?;
        if b.len() == 8 {
            return Some(date.start());
        }
        if b[8] != b'T' && b[8] != b't' {
            return None;
        }
        let rest = &s[9..];
        if !rest.bytes().all(|c| c.is_ascii_digit()) || !(rest.len() == 4 || rest.len() == 6) {
            return None;
        }
        let h = num(9, 2)?;
        let mi = num(11, 2)?;
        let sec = if rest.len() == 6 { num(13, 2)? } else { 0 };
        if h > 23 || mi > 59 || sec > 60 {
            return None;
        }
        Some(LocalDT::new(date, h, mi, sec.min(59)))
    }
}

// ---------- Time zones ----------

/// A time zone: UTC, a zone the phone knows (by IANA name), or a VTIMEZONE's own rules.
#[derive(Clone)]
pub enum Zone {
    Utc,
    Tz(String, gtk::glib::TimeZone),
    Custom(String, std::sync::Arc<VTimezone>),
}

impl std::fmt::Debug for Zone {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Zone({})", self.id())
    }
}

impl PartialEq for Zone {
    fn eq(&self, o: &Zone) -> bool {
        self.id() == o.id()
    }
}

static ZONES: OnceLock<Mutex<HashMap<String, Option<Zone>>>> = OnceLock::new();

fn tz_dir() -> std::path::PathBuf {
    std::env::var_os("TZDIR").map(Into::into).unwrap_or_else(|| "/usr/share/zoneinfo".into())
}

impl Zone {
    pub fn id(&self) -> &str {
        match self {
            Zone::Utc => "UTC",
            Zone::Tz(n, _) | Zone::Custom(n, _) => n,
        }
    }

    /// A zone the phone's tz database has ("Europe/Brussels", "UTC"); None for anything else.
    pub fn named(id: &str) -> Option<Zone> {
        let id = id.trim();
        if id.is_empty() {
            return None;
        }
        if ["UTC", "Z", "GMT", "Etc/UTC", "Etc/GMT", "Etc/Zulu", "Zulu"].iter().any(|u| u.eq_ignore_ascii_case(id)) {
            return Some(Zone::Utc);
        }
        // Only region names with a file in the tz database (no "EST" or "+01:00").
        if !id.contains('/') || id.contains("..") || id.starts_with('/') {
            return None;
        }
        let cache = ZONES.get_or_init(|| Mutex::new(HashMap::new()));
        if let Some(z) = cache.lock().unwrap().get(id) {
            return z.clone();
        }
        let z = if tz_dir().join(id).is_file() { gtk::glib::TimeZone::from_identifier(Some(id)).map(|tz| Zone::Tz(id.to_string(), tz)) } else { None };
        cache.lock().unwrap().insert(id.to_string(), z.clone());
        z
    }

    /// The phone's own time zone.
    pub fn local() -> Zone {
        if let Ok(id) = std::env::var("TZ") {
            if let Some(z) = Zone::named(id.trim_start_matches(':')) {
                return z;
            }
        }
        if let Some(z) = local_id().and_then(|id| Zone::named(&id)) {
            return z;
        }
        Zone::Utc
    }

    /// UTC offset in seconds at the instant [ms].
    pub fn offset_at(&self, ms: i64) -> i32 {
        match self {
            Zone::Utc => 0,
            Zone::Tz(_, tz) => {
                let secs = ms.div_euclid(1000);
                let i = tz.find_interval(gtk::glib::TimeType::Universal, secs);
                if i < 0 { 0 } else { tz.offset(i) }
            }
            Zone::Custom(_, vt) => {
                // The offset that holds at this instant: try the offsets of the moments around it.
                let guess = vt.offset_at(LocalDT::from_naive_ms(ms));
                vt.offset_at(LocalDT::from_naive_ms(ms + guess as i64 * 1000))
            }
        }
    }

    /// The wall-clock time at the instant [ms].
    pub fn local_at(&self, ms: i64) -> LocalDT {
        LocalDT::from_naive_ms(ms + self.offset_at(ms) as i64 * 1000)
    }

    /// The instant of the wall-clock time [t] here. A time skipped by a clock change moves forward
    /// by the change; a time that happens twice is the first one (as java.time's ofLocal).
    pub fn to_ms(&self, t: LocalDT) -> i64 {
        let naive = t.naive_ms();
        if let Zone::Utc = self {
            return naive;
        }
        // The two offsets in use around this time; a reading is valid when the zone agrees.
        let before = self.offset_at(naive - 14 * HOUR_MS) as i64 * 1000;
        let after = self.offset_at(naive + 14 * HOUR_MS) as i64 * 1000;
        let mut best: Option<i64> = None;
        for o in [before, after] {
            let ms = naive - o;
            if self.offset_at(ms) as i64 * 1000 == o {
                best = Some(best.map_or(ms, |b| b.min(ms)));
            }
        }
        // A time skipped by the change: later by the length of the gap.
        best.unwrap_or(naive - before)
    }

    /// Today's date here.
    pub fn today(&self) -> Date {
        self.local_at(now_ms()).date
    }
}

/// The IANA name of the phone's zone, from /etc/localtime (or /etc/timezone).
pub fn local_id() -> Option<String> {
    if let Ok(t) = std::fs::read_link("/etc/localtime") {
        let s = t.to_string_lossy().to_string();
        if let Some(i) = s.find("zoneinfo/") {
            return Some(s[i + 9..].to_string());
        }
    }
    std::fs::read_to_string("/etc/timezone").ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// Every region zone in the phone's tz database, sorted ("Africa/Abidjan" … ), for the zone picker.
pub fn all_zone_ids() -> Vec<String> {
    let mut out = vec![];
    if let Ok(s) = std::fs::read_to_string(tz_dir().join("tzdata.zi")) {
        for l in s.lines() {
            let mut w = l.split_whitespace();
            match w.next() {
                Some("Z") => {
                    if let Some(n) = w.next() {
                        out.push(n.to_string());
                    }
                }
                Some("L") => {
                    let _ = w.next();
                    if let Some(n) = w.next() {
                        out.push(n.to_string());
                    }
                }
                _ => {}
            }
        }
    }
    if out.is_empty() {
        for area in ["Africa", "America", "Antarctica", "Arctic", "Asia", "Atlantic", "Australia", "Europe", "Indian", "Pacific"] {
            walk(&tz_dir().join(area), area, &mut out);
        }
    }
    out.retain(|z| z.contains('/') && !z.starts_with("Etc/") && !z.starts_with("SystemV/") && !z.starts_with("posix") && !z.starts_with("right"));
    out.sort();
    out.dedup();
    out
}

fn walk(dir: &std::path::Path, prefix: &str, out: &mut Vec<String>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let name = format!("{prefix}/{}", e.file_name().to_string_lossy());
        if e.path().is_dir() {
            walk(&e.path(), &name, out);
        } else {
            out.push(name);
        }
    }
}

// ---------- VTIMEZONE ----------

/// A VTIMEZONE's STANDARD and DAYLIGHT blocks: enough to know the UTC offset at any local time
/// (IcsZones.kt). Yearly rules by month with a weekday or a day of the month, and fixed RDATEs.
#[derive(Clone, Debug, Default)]
pub struct VTimezone {
    pub tzid: String,
    pub location: Option<String>,
    pub observances: Vec<Observance>,
}

#[derive(Clone, Debug)]
pub struct Observance {
    pub start: LocalDT,
    pub offset_from: i32,
    pub offset_to: i32,
    pub by_month: Option<u32>,
    /// (n, weekday): n = 1..5 or -1 for "last"; 0 = the weekday among [by_month_days].
    pub by_day: Option<(i32, u32)>,
    pub by_month_day: Option<i32>,
    pub by_month_days: Vec<i32>,
    pub until: Option<LocalDT>,
    pub yearly: bool,
    pub rdates: Vec<LocalDT>,
}

/// "+0100", "-0530", "+013000" in seconds.
pub fn parse_offset(s: &str) -> Option<i32> {
    let s = s.trim();
    let sign = match s.as_bytes().first()? {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let d = &s[1..];
    if !(d.len() == 4 || d.len() == 6) || !d.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let h: i32 = d[0..2].parse().ok()?;
    let m: i32 = d[2..4].parse().ok()?;
    let sec: i32 = if d.len() == 6 { d[4..6].parse().ok()? } else { 0 };
    if h > 18 || m > 59 || sec > 59 {
        return None;
    }
    Some(sign * (h * 3600 + m * 60 + sec))
}

pub fn weekday_code(s: &str) -> Option<u32> {
    Some(match s {
        "MO" => 1,
        "TU" => 2,
        "WE" => 3,
        "TH" => 4,
        "FR" => 5,
        "SA" => 6,
        "SU" => 7,
        _ => return None,
    })
}

pub fn weekday_name(d: u32) -> &'static str {
    ["MO", "TU", "WE", "TH", "FR", "SA", "SU"][(d.clamp(1, 7) - 1) as usize]
}

/// The [n]th [weekday] of a month (n = -1: the last), or None.
pub fn nth_weekday(y: i32, m: u32, n: i32, weekday: u32) -> Option<Date> {
    let len = month_len(y, m);
    if n > 0 {
        let first = Date { y, m, d: 1 }.next_weekday(weekday, false);
        let d = first.d + (n as u32 - 1) * 7;
        (d <= len).then_some(Date { y, m, d })
    } else if n < 0 {
        let last = Date { y, m, d: len };
        let back = (last.weekday() as i64 - weekday as i64).rem_euclid(7);
        let d = last.d as i64 - back - (((-n) as i64 - 1) * 7);
        (d >= 1).then_some(Date { y, m, d: d as u32 })
    } else {
        None
    }
}

impl Observance {
    fn onset_in(&self, year: i32) -> Option<LocalDT> {
        if !self.yearly || year < self.start.date.y {
            return None;
        }
        let month = self.by_month.unwrap_or(self.start.date.m);
        let len = month_len(year, month);
        let day = if let Some((n, wd)) = self.by_day {
            if n == 0 {
                let mut days: Vec<u32> = self.by_month_days.iter().map(|&d| if d < 0 { (len as i32 + d + 1) as u32 } else { d as u32 }).filter(|d| (1..=len).contains(d)).collect();
                days.sort();
                days.into_iter().map(|d| Date { y: year, m: month, d }).find(|d| d.weekday() == wd)?
            } else {
                nth_weekday(year, month, n.clamp(-5, 5), wd)?
            }
        } else if let Some(md) = self.by_month_day {
            let d = if md < 0 { len as i32 + md + 1 } else { md };
            if d < 1 || d as u32 > len {
                return None;
            }
            Date { y: year, m: month, d: d as u32 }
        } else {
            Date::new(year, month, self.start.date.d)?
        };
        let at = LocalDT { date: day, secs: self.start.secs };
        if at < self.start || self.until.is_some_and(|u| at > u) {
            return None;
        }
        Some(at)
    }

    fn last_onset_before(&self, t: LocalDT) -> Option<LocalDT> {
        let mut best = (self.start <= t).then_some(self.start);
        for r in &self.rdates {
            if *r <= t && best.is_none_or(|b| *r > b) {
                best = Some(*r);
            }
        }
        for y in [t.date.y, t.date.y - 1] {
            if let Some(o) = self.onset_in(y) {
                if o <= t && best.is_none_or(|b| o > b) {
                    best = Some(o);
                }
            }
        }
        best
    }
}

impl VTimezone {
    pub fn offset_at(&self, t: LocalDT) -> i32 {
        let mut best: Option<(&Observance, LocalDT)> = None;
        for o in &self.observances {
            if let Some(at) = o.last_onset_before(t) {
                if best.is_none_or(|(_, b)| at > b) {
                    best = Some((o, at));
                }
            }
        }
        match best {
            Some((o, _)) => o.offset_to,
            None => self.observances.iter().min_by_key(|o| o.start).map(|o| o.offset_from).unwrap_or(0),
        }
    }

    /// From a parsed VTIMEZONE component.
    pub fn from_component(c: &crate::cal::ics::Component) -> Option<VTimezone> {
        let tzid = c.value("TZID")?.trim().to_string();
        let mut obs = vec![];
        for o in c.children.iter().filter(|o| o.name == "STANDARD" || o.name == "DAYLIGHT").take(60) {
            if let Some(x) = observance(o) {
                obs.push(x);
            }
        }
        Some(VTimezone { tzid, location: c.value("X-LIC-LOCATION").map(|s| s.trim().to_string()), observances: obs })
    }
}

fn observance(c: &crate::cal::ics::Component) -> Option<Observance> {
    let start = LocalDT::parse_ical(c.value("DTSTART")?)?;
    let to = parse_offset(c.value("TZOFFSETTO")?)?;
    let from = c.value("TZOFFSETFROM").and_then(parse_offset).unwrap_or(to);
    let rdates: Vec<LocalDT> = c.all("RDATE").flat_map(|p| p.value.split(',')).take(100).filter_map(LocalDT::parse_ical).collect();
    let mut o = Observance { start, offset_from: from, offset_to: to, by_month: None, by_day: None, by_month_day: None, by_month_days: vec![], until: None, yearly: false, rdates };
    let Some(rule) = c.value("RRULE") else { return Some(o) };
    let parts = crate::cal::rrule::parts(rule);
    if parts.get("FREQ").map(String::as_str) != Some("YEARLY") {
        return Some(o);
    }
    let month_days: Vec<i32> = parts.get("BYMONTHDAY").map(|v| v.split(',').take(31).filter_map(|d| d.trim().parse::<i32>().ok()).filter(|d| *d != 0 && (-31..=31).contains(d)).collect()).unwrap_or_default();
    o.by_day = parts.get("BYDAY").and_then(|v| v.split(',').next()).and_then(|d| {
        let (n, wd) = crate::cal::rrule::split_byday(d)?;
        Some((n.unwrap_or(if month_days.is_empty() { 1 } else { 0 }), wd))
    });
    o.by_month = parts.get("BYMONTH").and_then(|v| v.split(',').next()).and_then(|m| m.trim().parse().ok()).filter(|m| (1..=12).contains(m));
    o.by_month_day = if o.by_day.is_none() { month_days.first().copied() } else { None };
    o.by_month_days = month_days;
    o.until = parts.get("UNTIL").and_then(|u| LocalDT::parse_ical(u));
    o.yearly = true;
    Some(o)
}

/// Windows names Outlook and Exchange use most (IcsZones.kt).
const WINDOWS: &[(&str, &str)] = &[
    ("utc", "UTC"),
    ("gmt standard time", "Europe/London"),
    ("greenwich standard time", "Atlantic/Reykjavik"),
    ("w. europe standard time", "Europe/Berlin"),
    ("romance standard time", "Europe/Paris"),
    ("central europe standard time", "Europe/Budapest"),
    ("central european standard time", "Europe/Warsaw"),
    ("e. europe standard time", "Europe/Chisinau"),
    ("fle standard time", "Europe/Kiev"),
    ("gtb standard time", "Europe/Bucharest"),
    ("russian standard time", "Europe/Moscow"),
    ("turkey standard time", "Europe/Istanbul"),
    ("israel standard time", "Asia/Jerusalem"),
    ("south africa standard time", "Africa/Johannesburg"),
    ("arabian standard time", "Asia/Dubai"),
    ("india standard time", "Asia/Kolkata"),
    ("china standard time", "Asia/Shanghai"),
    ("singapore standard time", "Asia/Singapore"),
    ("tokyo standard time", "Asia/Tokyo"),
    ("korea standard time", "Asia/Seoul"),
    ("aus eastern standard time", "Australia/Sydney"),
    ("new zealand standard time", "Pacific/Auckland"),
    ("eastern standard time", "America/New_York"),
    ("central standard time", "America/Chicago"),
    ("mountain standard time", "America/Denver"),
    ("us mountain standard time", "America/Phoenix"),
    ("pacific standard time", "America/Los_Angeles"),
    ("alaskan standard time", "America/Anchorage"),
    ("hawaiian standard time", "Pacific/Honolulu"),
    ("atlantic standard time", "America/Halifax"),
    ("e. south america standard time", "America/Sao_Paulo"),
    ("argentina standard time", "America/Argentina/Buenos_Aires"),
];

/// A zone the phone knows for [name]: an IANA name, one at the end of a longer id
/// ("/mozilla.org/20050126_1/Europe/Brussels"), or a Windows name.
pub fn known(name: &str) -> Option<Zone> {
    let n = name.trim().trim_matches('"');
    if n.is_empty() {
        return None;
    }
    if let Some(z) = Zone::named(n) {
        return Some(z);
    }
    let parts: Vec<&str> = n.split('/').filter(|p| !p.is_empty()).collect();
    for i in 1..parts.len() {
        let tail = parts[i..].join("/");
        if tail.contains('/') || (parts.len() - i == 1 && tail.eq_ignore_ascii_case("UTC")) {
            if let Some(z) = Zone::named(&tail) {
                return Some(z);
            }
        }
    }
    let low = n.to_lowercase();
    WINDOWS.iter().find(|(w, _)| *w == low).and_then(|(_, z)| Zone::named(z))
}

/// Turns a TZID into a zone: a known one, the VTIMEZONE's X-LIC-LOCATION, or the VTIMEZONE's own
/// rules; [fallback] when there's nothing to go on.
pub fn resolve(tzid: &str, vtz: Option<&VTimezone>, fallback: &Zone) -> Zone {
    if let Some(z) = known(tzid) {
        return z;
    }
    if let Some(vt) = vtz {
        if let Some(z) = vt.location.as_deref().and_then(known) {
            return z;
        }
        if !vt.observances.is_empty() {
            return Zone::Custom(tzid.to_string(), std::sync::Arc::new(vt.clone()));
        }
    }
    fallback.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil() {
        assert_eq!(Date::new(1970, 1, 1).unwrap().days(), 0);
        assert_eq!(Date::from_days(20_000), Date { y: 2024, m: 10, d: 4 });
        assert_eq!(Date::new(2026, 11, 21).unwrap().weekday(), 6);
        assert_eq!(Date::new(2026, 1, 31).unwrap().add_months(1), Date { y: 2026, m: 2, d: 28 });
        assert_eq!(Date::new(2027, 1, 1).unwrap().iso_week(), 53);
        assert_eq!(nth_weekday(2026, 3, -1, 7), Date::new(2026, 3, 29));
        assert_eq!(nth_weekday(2026, 3, 2, 7), Date::new(2026, 3, 8));
        assert!(Date::new(2026, 2, 29).is_none());
        assert_eq!(LocalDT::parse_ical("20261113T090000Z").unwrap().hour(), 9);
    }

    #[test]
    fn zones() {
        let z = Zone::named("Europe/Brussels").unwrap();
        let t = Date::new(2026, 7, 1).unwrap().at(12, 0);
        let ms = z.to_ms(t);
        assert_eq!(ms, Date::new(2026, 7, 1).unwrap().at(10, 0).naive_ms());
        assert_eq!(z.local_at(ms), t);
        // Spring forward: 02:30 doesn't exist on 29 March 2026.
        let gap = Date::new(2026, 3, 29).unwrap().at(2, 30);
        assert_eq!(z.local_at(z.to_ms(gap)), Date::new(2026, 3, 29).unwrap().at(3, 30));
        // Autumn: 02:30 happens twice; the first one (still +2).
        let twice = Date::new(2026, 10, 25).unwrap().at(2, 30);
        assert_eq!(z.to_ms(twice), Date::new(2026, 10, 25).unwrap().at(0, 30).naive_ms());
        assert!(Zone::named("EST").is_none());
        assert_eq!(known("/mozilla.org/20050126_1/Europe/Brussels").unwrap().id(), "Europe/Brussels");
        assert_eq!(known("Romance Standard Time").unwrap().id(), "Europe/Paris");
    }
}
