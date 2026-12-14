// SPDX-License-Identifier: GPL-3.0-only
//! .ics files (IcsParser.kt, IcsWriter.kt, ExistingEvents.kt): reading a file from another app
//! into events to import, and writing events as an RFC 5545 file with a VTIMEZONE for every
//! zone used (from the phone's tz database). Nothing in a file is ever fetched (no TZURL, ATTACH).

use std::collections::{HashMap, HashSet};

use crate::cal::event::{self, Zones};
use crate::cal::ics::{self, limits, Component, ParseError, Prop};
use crate::cal::time::{now_ms, Date, LocalDT, VTimezone, Zone, DAY_MS};

/// One event read from or written to a file. All-day events at UTC midnight, end exclusive.
#[derive(Clone, Debug, PartialEq)]
pub struct IcsEvent {
    pub uid: String,
    pub title: String,
    pub location: String,
    pub description: String,
    pub all_day: bool,
    pub start: i64,
    pub end: i64,
    /// The zone the times belong to ("UTC" for all-day events and UTC times).
    pub tz: String,
    pub rrule: Option<String>,
    pub exdates: Vec<i64>,
    pub reminders: Vec<i32>,
    pub recurrence_id: Option<i64>,
    pub overrides: Vec<IcsEvent>,
}

impl IcsEvent {
    pub fn repeating(&self) -> bool {
        self.rrule.is_some()
    }
}

pub struct ParseResult {
    pub events: Vec<IcsEvent>,
    pub skipped: usize,
    pub truncated: bool,
}

fn safe_rrule(r: &str) -> bool {
    r.len() <= limits::MAX_RRULE && r.contains("FREQ=") && r.bytes().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || b"=;,:+-".contains(&c))
}

fn take_chars(s: String, n: usize) -> String {
    if s.chars().count() <= n { s } else { s.chars().take(n).collect() }
}

fn sha_hex(s: &str) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(s.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// Reads a file's text into events to import.
pub fn parse(text: &str) -> Result<ParseResult, ParseError> {
    let tree = ics::parse(text, true)?;
    let local = Zone::local();
    let mut vtz: HashMap<String, VTimezone> = HashMap::new();
    let mut floating = local.clone();
    for cal in &tree.roots {
        if let Some(z) = cal.value("X-WR-TIMEZONE").and_then(|t| Zone::named(t.trim())) {
            floating = z;
        }
        for c in cal.children.iter().filter(|c| c.name == "VTIMEZONE") {
            if let Some(v) = VTimezone::from_component(c) {
                vtz.entry(v.tzid.clone()).or_insert(v);
            }
        }
    }
    let zones = Zones { vtz: &vtz, local: floating.clone() };
    let mut masters: Vec<IcsEvent> = vec![];
    let mut by_uid: HashMap<String, usize> = HashMap::new();
    let mut changed: Vec<(IcsEvent, bool)> = vec![];
    let mut reused: Vec<IcsEvent> = vec![];
    let mut skipped = 0;
    for cal in &tree.roots {
        for c in cal.children.iter().filter(|c| c.name == "VEVENT") {
            let Some(e) = event::read("", c.clone(), &zones) else {
                skipped += 1;
                continue;
            };
            let rrule = e.rrule.clone().filter(|r| safe_rrule(r));
            let title = take_chars(e.title.trim().to_string(), limits::MAX_TITLE);
            let uid = Some(take_chars(e.r.uid.trim().to_string(), limits::MAX_UID)).filter(|u| !u.is_empty()).unwrap_or_else(|| format!("datectrl-{}", &sha_hex(&format!("{}\0{}\0{}", e.start, e.end, title))[..32]));
            let tz = if e.all_day {
                "UTC".to_string()
            } else {
                match &e.zone {
                    Zone::Utc if rrule.is_none() => floating.id().to_string(),
                    Zone::Custom(..) => floating.id().to_string(),
                    z => z.id().to_string(),
                }
            };
            let mut exdates = if rrule.is_some() { e.exdates.clone() } else { vec![] };
            exdates.sort();
            exdates.dedup();
            exdates.truncate(limits::MAX_EXDATES);
            let mut reminders: Vec<i32> = e.reminders.iter().copied().filter(|m| (*m as i64) <= limits::MAX_REMINDER_MINUTES).collect();
            reminders.truncate(limits::MAX_REMINDERS);
            let ie = IcsEvent {
                uid,
                title,
                location: take_chars(e.location.trim().to_string(), limits::MAX_LOCATION),
                description: take_chars(e.description.trim().to_string(), limits::MAX_DESCRIPTION),
                all_day: e.all_day,
                start: e.start,
                end: e.end,
                tz,
                rrule,
                exdates,
                reminders,
                recurrence_id: e.rid_ms,
                overrides: vec![],
            };
            if ie.recurrence_id.is_some() {
                changed.push((ie, e.cancelled));
            } else if e.cancelled {
                skipped += 1;
            } else if let Some(&i) = by_uid.get(&ie.uid) {
                // The same UID twice: the same event, or another one that reused the UID.
                if masters[i].start == ie.start || reused.iter().any(|r| r.uid == ie.uid && r.start == ie.start) {
                    skipped += 1;
                } else {
                    reused.push(ie);
                }
            } else {
                by_uid.insert(ie.uid.clone(), masters.len());
                masters.push(ie);
            }
        }
    }
    let mut standalone = vec![];
    for (o, cancelled) in changed {
        let rid = o.recurrence_id.unwrap();
        match by_uid.get(&o.uid).map(|&i| &mut masters[i]).filter(|m| m.repeating()) {
            Some(m) => {
                if cancelled {
                    if !m.exdates.contains(&rid) && m.exdates.len() < limits::MAX_EXDATES {
                        m.exdates.push(rid);
                    }
                } else if m.overrides.len() < limits::MAX_OVERRIDES {
                    m.overrides.push(IcsEvent { rrule: None, exdates: vec![], ..o });
                } else {
                    skipped += 1;
                }
            }
            None if !cancelled => {
                let uid = format!("{}-{}", o.uid.chars().take(200).collect::<String>(), rid);
                standalone.push(IcsEvent { recurrence_id: None, rrule: None, exdates: vec![], uid, ..o });
            }
            None => skipped += 1,
        }
    }
    let mut all: Vec<IcsEvent> = masters.into_iter().chain(reused).chain(standalone).collect();
    all.sort_by_key(|e| e.start);
    Ok(ParseResult { events: all, skipped, truncated: tree.truncated })
}

/// The events already in a calendar, to skip duplicates when importing: the same UID at the same
/// start, or (for events without a UID) the same title at the same start.
#[derive(Default)]
pub struct Existing {
    keys: HashSet<String>,
}

impl Existing {
    pub fn of(rows: impl Iterator<Item = (Option<String>, i64, String)>) -> Existing {
        let mut keys = HashSet::new();
        for (uid, start, title) in rows {
            match uid.map(|u| u.trim().to_string()).filter(|u| !u.is_empty()) {
                Some(u) => keys.insert(format!("u\0{u}\0{start}")),
                None => keys.insert(format!("t\0{}\0{start}", title.trim().to_lowercase())),
            };
        }
        Existing { keys }
    }
    pub fn contains(&self, e: &IcsEvent) -> bool {
        self.keys.contains(&format!("u\0{}\0{}", e.uid.trim(), e.start)) || self.keys.contains(&format!("t\0{}\0{}", e.title.trim().to_lowercase(), e.start))
    }
    pub fn add(&mut self, e: &IcsEvent) {
        self.keys.insert(format!("u\0{}\0{}", e.uid.trim(), e.start));
    }
}

// ---------- Writing ----------

const PRODID: &str = "-//VKNXWorks//DateCtrl//EN";

/// The zone a timed event is written in with TZID; None for dates and UTC.
fn zone_of(e: &IcsEvent) -> Option<Zone> {
    if e.all_day {
        return None;
    }
    match Zone::named(&e.tz) {
        Some(Zone::Utc) | None => None,
        z => z,
    }
}

fn time_prop(name: &str, ms: i64, all_day: bool, zone: Option<&Zone>) -> Prop {
    if all_day {
        Prop::new(name, Date::from_utc_ms(ms).ical()).with("VALUE", "DATE")
    } else if let Some(z) = zone {
        Prop::new(name, z.local_at(ms).ical()).with("TZID", z.id())
    } else {
        Prop::new(name, format!("{}Z", LocalDT::from_naive_ms(ms).ical()))
    }
}

/// One VEVENT for [e] ([series] for a changed occurrence's RECURRENCE-ID).
pub fn vevent(e: &IcsEvent, series: Option<&IcsEvent>, stamp: &str) -> Component {
    let zone = zone_of(e);
    let mut c = Component::new("VEVENT");
    c.props.push(Prop::new("UID", ics::escape(&e.uid)));
    c.props.push(Prop::new("DTSTAMP", stamp.to_string()));
    if let (Some(s), Some(rid)) = (series, e.recurrence_id) {
        c.props.push(time_prop("RECURRENCE-ID", rid, s.all_day, zone_of(s).as_ref()));
    }
    c.props.push(time_prop("DTSTART", e.start, e.all_day, zone.as_ref()));
    let end = if e.all_day { e.end.max(e.start + DAY_MS) } else { e.end.max(e.start) };
    c.props.push(time_prop("DTEND", end, e.all_day, zone.as_ref()));
    if !e.title.is_empty() {
        c.props.push(Prop::new("SUMMARY", ics::escape(&e.title)));
    }
    if !e.location.is_empty() {
        c.props.push(Prop::new("LOCATION", ics::escape(&e.location)));
    }
    if !e.description.is_empty() {
        c.props.push(Prop::new("DESCRIPTION", ics::escape(&e.description)));
    }
    if series.is_none() {
        if let Some(r) = e.rrule.as_deref().map(|r| r.trim().to_uppercase()).filter(|r| safe_rrule(r)) {
            c.props.push(Prop::new("RRULE", r));
            if !e.exdates.is_empty() {
                let mut ex = e.exdates.clone();
                ex.sort();
                let values: Vec<String> = ex.iter().map(|&x| time_prop("X", x, e.all_day, zone.as_ref()).value).collect();
                let mut p = Prop::new("EXDATE", values.join(","));
                if e.all_day {
                    p = p.with("VALUE", "DATE");
                } else if let Some(z) = &zone {
                    p = p.with("TZID", z.id());
                }
                c.props.push(p);
            }
        }
    }
    let mut rem = e.reminders.clone();
    rem.sort();
    rem.dedup();
    for m in rem {
        let mut a = Component::new("VALARM");
        a.props.push(Prop::new("ACTION", "DISPLAY"));
        a.props.push(Prop::new("DESCRIPTION", ics::escape(if e.title.is_empty() { "Reminder" } else { &e.title })));
        a.props.push(Prop::new("TRIGGER", if m <= 0 { "PT0S".to_string() } else { format!("-{}", ics::format_duration(m as i64 * 60_000)) }));
        c.children.push(a);
    }
    c
}

pub fn stamp() -> String {
    format!("{}Z", LocalDT::from_naive_ms(now_ms()).ical())
}

/// The whole file.
pub fn write(events: &[IcsEvent]) -> String {
    let mut out = String::with_capacity(events.len() * 400 + 256);
    for l in ["BEGIN:VCALENDAR", "VERSION:2.0", &format!("PRODID:{PRODID}"), "CALSCALE:GREGORIAN", "METHOD:PUBLISH"] {
        ics::fold(l, &mut out);
    }
    let mut zones: std::collections::BTreeMap<String, i32> = Default::default();
    for e in events {
        for x in std::iter::once(e).chain(e.overrides.iter()) {
            if let Some(z) = zone_of(x) {
                let y = z.local_at(x.start).date.y;
                let v = zones.entry(z.id().to_string()).or_insert(y);
                *v = (*v).min(y);
            }
        }
    }
    for (id, year) in &zones {
        if let Some(c) = vtimezone(id, *year) {
            c.write(&mut out);
        }
    }
    let st = stamp();
    for e in events {
        vevent(e, None, &st).write(&mut out);
        for o in &e.overrides {
            let o = IcsEvent { uid: e.uid.clone(), ..o.clone() };
            vevent(&o, Some(e), &st).write(&mut out);
        }
    }
    ics::fold("END:VCALENDAR", &mut out);
    out
}

// ---------- VTIMEZONE from the tz database ----------

/// The POSIX TZ string at the end of a TZif file ("CET-1CEST,M3.5.0,M10.5.0/3").
fn posix_tz(id: &str) -> Option<String> {
    let dir = std::env::var_os("TZDIR").map(std::path::PathBuf::from).unwrap_or_else(|| "/usr/share/zoneinfo".into());
    if id.contains("..") {
        return None;
    }
    let b = std::fs::read(dir.join(id)).ok()?;
    if !b.starts_with(b"TZif") {
        return None;
    }
    let s = String::from_utf8_lossy(&b[b.len().saturating_sub(200)..]).to_string();
    let t = s.trim_end_matches('\n');
    let line = t.rsplit('\n').next()?.trim();
    (!line.is_empty() && line.is_ascii()).then(|| line.to_string())
}

/// Reads a POSIX TZ name (alphabetic, or <+03>) and offset; returns (offset east in seconds, rest).
fn posix_part(s: &str) -> Option<(Option<i32>, &str)> {
    let s = if let Some(r) = s.strip_prefix('<') { &r[r.find('>')? + 1..] } else { s.trim_start_matches(|c: char| c.is_ascii_alphabetic()) };
    let end = s.find(|c: char| !(c.is_ascii_digit() || c == ':' || c == '+' || c == '-')).unwrap_or(s.len());
    let off = &s[..end];
    if off.is_empty() {
        return Some((None, s));
    }
    let (neg, o) = match off.as_bytes()[0] {
        b'-' => (true, &off[1..]),
        b'+' => (false, &off[1..]),
        _ => (false, off),
    };
    let mut it = o.split(':').map(|x| x.parse::<i32>().unwrap_or(0));
    let secs = it.next().unwrap_or(0) * 3600 + it.next().unwrap_or(0) * 60 + it.next().unwrap_or(0);
    // POSIX counts west as positive.
    Some((Some(if neg { secs } else { -secs }), &s[end..]))
}

/// "M3.5.0/3" → (month, week (5 = last), weekday 0 = Sunday, seconds after midnight).
fn posix_rule(s: &str) -> Option<(u32, i32, u32, i32)> {
    let (date, time) = s.split_once('/').map(|(a, b)| (a, Some(b))).unwrap_or((s, None));
    let mut p = date.strip_prefix('M')?.split('.');
    let m: u32 = p.next()?.parse().ok()?;
    let w: i32 = p.next()?.parse().ok()?;
    let d: u32 = p.next()?.parse().ok()?;
    let secs = match time {
        Some(t) => {
            let (neg, t) = t.strip_prefix('-').map(|t| (true, t)).unwrap_or((false, t));
            let mut it = t.split(':').map(|x| x.parse::<i32>().unwrap_or(0));
            let v = it.next().unwrap_or(0) * 3600 + it.next().unwrap_or(0) * 60 + it.next().unwrap_or(0);
            if neg { -v } else { v }
        }
        None => 7200,
    };
    ((1..=12).contains(&m) && (1..=5).contains(&w) && d <= 6).then_some((m, w, d, secs))
}

fn offset_text(o: i32) -> String {
    let a = o.abs();
    let s = a % 60;
    format!("{}{:02}{:02}{}", if o < 0 { "-" } else { "+" }, a / 3600, (a % 3600) / 60, if s != 0 { format!("{s:02}") } else { String::new() })
}

/// A VTIMEZONE for [id] from the phone's tz database: yearly STANDARD and DAYLIGHT rules for
/// zones that change the clocks, one STANDARD block for the others.
pub fn vtimezone(id: &str, from_year: i32) -> Option<Component> {
    let z = Zone::named(id)?;
    let mut c = Component::new("VTIMEZONE");
    c.props.push(Prop::new("TZID", id));
    let obs = |kind: &str, start: LocalDT, from: i32, to: i32, rrule: Option<String>| {
        let mut o = Component::new(kind);
        o.props.push(Prop::new("DTSTART", start.ical()));
        o.props.push(Prop::new("TZOFFSETFROM", offset_text(from)));
        o.props.push(Prop::new("TZOFFSETTO", offset_text(to)));
        if let Some(r) = rrule {
            o.props.push(Prop::new("RRULE", r));
        }
        o
    };
    let year = from_year.clamp(1970, 2200);
    let rules = posix_tz(id).and_then(|p| {
        let (std, rest) = posix_part(&p)?;
        let std = std?;
        if rest.is_empty() {
            return Some((std, None));
        }
        let (dst, rest) = posix_part(rest)?;
        let dst = dst.unwrap_or(std + 3600);
        let mut parts = rest.trim_start_matches(',').split(',');
        let on = posix_rule(parts.next()?)?;
        let off = posix_rule(parts.next()?)?;
        Some((std, Some((dst, on, off))))
    });
    match rules {
        Some((std, Some((dst, on, off)))) => {
            let rule = |(m, w, d, _): (u32, i32, u32, i32)| {
                let wd = if d == 0 { 7 } else { d };
                format!("FREQ=YEARLY;BYMONTH={m};BYDAY={}{}", if w == 5 { -1 } else { w }, crate::cal::time::weekday_name(wd))
            };
            let onset = |(m, w, d, secs): (u32, i32, u32, i32)| {
                let wd = if d == 0 { 7 } else { d };
                let day = crate::cal::time::nth_weekday(year, m, if w == 5 { -1 } else { w }, wd).unwrap_or(Date { y: year, m, d: 1 });
                LocalDT::from_naive_ms(day.utc_ms() + secs as i64 * 1000)
            };
            // Southern zones: daylight time over the new year; the rules are the same.
            c.children.push(obs("DAYLIGHT", onset(on), std, dst, Some(rule(on))));
            c.children.push(obs("STANDARD", onset(off), dst, std, Some(rule(off))));
        }
        Some((std, None)) => c.children.push(obs("STANDARD", Date { y: 1970, m: 1, d: 1 }.start(), std, std, None)),
        None => {
            let o = z.offset_at(now_ms());
            c.children.push(obs("STANDARD", Date { y: 1970, m: 1, d: 1 }.start(), o, o, None));
        }
    }
    Some(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hostile and broken files (truncated, garbage, huge, odd encodings, wrong dates, endless
    /// nesting): parsing returns a result or an error, never panics.
    #[test]
    fn hostile_files_never_panic() {
        let good = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:a@b\r\nDTSTART:20261215T110000Z\r\nDTEND:20261215T120000Z\r\nSUMMARY:x\r\nRRULE:FREQ=DAILY;COUNT=3\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
        let mut cases: Vec<String> = (0..good.len()).map(|i| good[..i].to_string()).collect();
        cases.extend([
            String::new(),
            "garbage".into(),
            "BEGIN:VEVENT\n".repeat(5000),
            format!("BEGIN:VCALENDAR\nBEGIN:VEVENT\nSUMMARY:{}\nEND:VEVENT\nEND:VCALENDAR", "😀\u{202e}ب".repeat(20000)),
            "BEGIN:VCALENDAR\nBEGIN:VEVENT\nDTSTART:99999999T999999\nDTEND:00000000\nRRULE:FREQ=SECONDLY;INTERVAL=0;COUNT=-1\nEND:VEVENT\nEND:VCALENDAR".into(),
            "BEGIN:VCALENDAR\nBEGIN:VEVENT\nDTSTART;TZID=Nowhere/Nope:20261215T110000\nRECURRENCE-ID:garbage\nEND:VEVENT\nEND:VCALENDAR".into(),
            "BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:x\nRECURRENCE-ID:20261215T110000Z\nDTSTART:20261215T110000Z\nEND:VEVENT\nEND:VCALENDAR".into(),
            "END:VCALENDAR\nEND:VEVENT\nBEGIN:".into(),
            " folded\n continued\n\t\n:\n;;;\n".into(),
        ]);
        for c in &cases {
            let _ = parse(c);
        }
    }

    #[test]
    fn round_trip() {
        let text = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:a1\r\nDTSTART;TZID=Europe/Brussels:20261113T090000\r\nDTEND;TZID=Europe/Brussels:20261113T100000\r\nSUMMARY:Dentist\\, check\r\nRRULE:FREQ=WEEKLY;COUNT=3\r\nBEGIN:VALARM\r\nACTION:DISPLAY\r\nTRIGGER:-PT15M\r\nEND:VALARM\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:a1\r\nRECURRENCE-ID;TZID=Europe/Brussels:20261120T090000\r\nSTATUS:CANCELLED\r\nDTSTART;TZID=Europe/Brussels:20261120T090000\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20261224\r\nSUMMARY:Eve\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
        let r = parse(text).unwrap();
        assert_eq!(r.events.len(), 2);
        let a = &r.events[0];
        assert_eq!(a.title, "Dentist, check");
        assert_eq!(a.reminders, vec![15]);
        assert_eq!(a.exdates.len(), 1);
        assert!(r.events[1].all_day && r.events[1].uid.starts_with("datectrl-"));
        let out = write(&r.events);
        assert!(out.contains("BEGIN:VTIMEZONE\r\nTZID:Europe/Brussels"));
        assert!(out.contains("RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=-1SU"));
        let again = parse(&out).unwrap();
        assert_eq!(again.events, r.events);
        assert!(parse("<html>").is_err());
        let ex = Existing::of(std::iter::once((Some("a1".to_string()), a.start, String::new())));
        assert!(ex.contains(a));
        assert!(!ex.contains(&r.events[1]));
    }
}
