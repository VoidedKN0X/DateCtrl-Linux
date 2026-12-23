// SPDX-License-Identifier: GPL-3.0-only
//! Calendars, events and occurrences (Models.kt) on top of iCalendar components as Evolution Data
//! Server keeps them. An event keeps its whole component, so changing it only touches what the
//! editor shows (title, times, repeat, place, notes, reminders) and keeps everything else: guests,
//! other apps' properties, repeats DateCtrl can't edit.

use std::collections::HashMap;

use crate::cal::ics::{self, Component, Prop};
use crate::cal::rrule::Rule;
use crate::cal::time::{now_ms, Date, LocalDT, VTimezone, Zone, DAY_MS, HOUR_MS};

/// The colour of a calendar without one (the Ctrl indigo).
pub const DEFAULT_COLOR: u32 = 0x818CF8;

/// One calendar Evolution Data Server knows (from an account, or on this phone).
#[derive(Clone, Debug, PartialEq)]
pub struct CalendarInfo {
    /// The ESource UID.
    pub uid: String,
    pub name: String,
    /// The account it belongs to ("" for calendars on this phone).
    pub account: String,
    pub local: bool,
    /// 0xRRGGBB.
    pub color: u32,
    /// Shown in the month view and agenda (ESource "Selected").
    pub visible: bool,
    /// Events can be added and changed.
    pub writable: bool,
    /// The backend ("local", "caldav", "google", "webcal", "contacts", …).
    pub backend: String,
    /// The calendar's own address (for the guest list: did you decline?).
    pub email: String,
}

/// Which component an event is: its calendar, UID and RECURRENCE-ID ("" for the series or a
/// single event).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EventRef {
    pub cal: String,
    pub uid: String,
    pub rid: String,
}

impl EventRef {
    pub fn key(&self) -> String {
        format!("{}\u{1f}{}\u{1f}{}", self.cal, self.uid, self.rid)
    }
    pub fn from_key(s: &str) -> Option<EventRef> {
        let mut p = s.split('\u{1f}');
        Some(EventRef { cal: p.next()?.to_string(), uid: p.next()?.to_string(), rid: p.next().unwrap_or("").to_string() })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Attendee {
    pub name: String,
    pub email: String,
    /// "ACCEPTED", "DECLINED", "TENTATIVE", "NEEDS-ACTION", …
    pub status: String,
    pub organizer: bool,
}

/// A point in time as an iCalendar property gives it.
#[derive(Clone, Debug, PartialEq)]
pub enum When {
    Date(Date),
    Utc(LocalDT),
    /// A wall-clock time in a zone (TZID) or floating (None: the phone's zone).
    Local(LocalDT, Option<String>),
}

/// One VEVENT, read.
#[derive(Clone, Debug)]
pub struct Event {
    pub r: EventRef,
    pub comp: Component,
    pub title: String,
    pub location: String,
    pub description: String,
    pub all_day: bool,
    /// The zone the times are in (UTC for all-day events and times given in UTC).
    pub zone: Zone,
    /// The start as written (wall-clock time in [zone]; midnight for all-day events).
    pub start_local: LocalDT,
    pub start: i64,
    pub end: i64,
    pub rrule: Option<String>,
    /// Extra dates (RDATE) and skipped ones (EXDATE), as instants (UTC midnight for all-day).
    pub rdates: Vec<i64>,
    pub exdates: Vec<i64>,
    /// For a changed occurrence: the start of the occurrence it replaces.
    pub rid_ms: Option<i64>,
    /// Reminders, in minutes before the start (display and sound alarms relative to the start).
    pub reminders: Vec<i32>,
    pub attendees: Vec<Attendee>,
    pub organizer: Option<String>,
    pub cancelled: bool,
}

impl Event {
    pub fn repeating(&self) -> bool {
        self.rrule.is_some() || !self.rdates.is_empty()
    }
    pub fn length(&self) -> i64 {
        (self.end - self.start).max(0)
    }
}

/// One occurrence (Instance in Models.kt).
#[derive(Clone, Debug)]
pub struct Instance {
    /// The component that defines it (a changed occurrence has its own).
    pub r: EventRef,
    pub begin: i64,
    pub end: i64,
    pub title: String,
    pub location: String,
    pub all_day: bool,
    pub color: u32,
    pub declined: bool,
    pub repeating: bool,
}

impl Instance {
    /// The first day it's on, in the phone's zone (all-day events by their own date).
    pub fn first_day(&self, z: &Zone) -> Date {
        if self.all_day { Date::from_utc_ms(self.begin) } else { z.local_at(self.begin).date }
    }
    /// The last day it's on (an event ending at midnight doesn't reach into the next day).
    pub fn last_day(&self, z: &Zone) -> Date {
        let first = self.first_day(z);
        let last = if self.all_day { Date::from_utc_ms(self.end).add_days(-1) } else { z.local_at((self.end - 1).max(self.begin)).date };
        last.max(first)
    }
}

// ---------- Reading ----------

/// Resolves TZIDs: the calendar's VTIMEZONEs (from EDS) and the phone's zone for floating times.
pub struct Zones<'a> {
    pub vtz: &'a HashMap<String, VTimezone>,
    pub local: Zone,
}

impl Zones<'_> {
    pub fn zone(&self, tzid: Option<&str>) -> Zone {
        match tzid {
            None => self.local.clone(),
            Some(t) => crate::cal::time::resolve(t, self.vtz.get(t), &self.local),
        }
    }
}

pub fn when_of(p: &Prop) -> Option<When> {
    when_of_value(&p.value, p)
}

fn when_of_value(v: &str, p: &Prop) -> Option<When> {
    let v = v.trim();
    let t = LocalDT::parse_ical(v)?;
    if p.param("VALUE").is_some_and(|x| x.eq_ignore_ascii_case("DATE")) || v.len() == 8 {
        return Some(When::Date(t.date));
    }
    if v.ends_with(['Z', 'z']) {
        return Some(When::Utc(t));
    }
    Some(When::Local(t, p.param("TZID").map(|s| s.to_string())))
}

/// An instant for [w] (all-day: UTC midnight; [all_day] turns a time into its UTC day).
pub fn when_ms(w: &When, zones: &Zones, all_day: bool) -> i64 {
    let ms = match w {
        When::Date(d) => d.utc_ms(),
        When::Utc(t) => t.naive_ms(),
        When::Local(t, tz) => zones.zone(tz.as_deref()).to_ms(*t),
    };
    if all_day && !matches!(w, When::Date(_)) { Date::from_utc_ms(ms).utc_ms() } else { ms }
}

fn trigger_minutes(a: &Component, start: i64, end: i64) -> Option<i64> {
    let action = a.value("ACTION").map(|s| s.trim().to_uppercase()).unwrap_or_else(|| "DISPLAY".into());
    if action != "DISPLAY" && action != "AUDIO" {
        return None;
    }
    let t = a.first("TRIGGER")?;
    let before = if t.param("VALUE").is_some_and(|v| v.eq_ignore_ascii_case("DATE-TIME")) {
        start - LocalDT::parse_ical(&t.value)?.naive_ms()
    } else {
        let d = ics::parse_duration(&t.value)?;
        let related = if t.param("RELATED").is_some_and(|r| r.eq_ignore_ascii_case("END")) { end } else { start };
        start - (related + d)
    };
    (before >= 0).then_some(before / 60_000)
}

fn mailto(v: &str) -> String {
    let v = v.trim();
    v.strip_prefix("mailto:").or_else(|| v.strip_prefix("MAILTO:")).unwrap_or(v).to_string()
}

/// Reads one VEVENT; None when it has no usable start.
pub fn read(cal: &str, c: Component, zones: &Zones) -> Option<Event> {
    let sp = c.first("DTSTART")?;
    let start_w = when_of(sp)?;
    let all_day = matches!(start_w, When::Date(_));
    let (zone, start_local) = match &start_w {
        When::Date(d) => (Zone::Utc, d.start()),
        When::Utc(t) => (Zone::Utc, *t),
        When::Local(t, tz) => (zones.zone(tz.as_deref()), *t),
    };
    let start = when_ms(&start_w, zones, false);
    let mut end = if let Some(e) = c.first("DTEND").and_then(when_of) {
        let ms = when_ms(&e, zones, all_day);
        if all_day && !matches!(e, When::Date(_)) { Date::from_utc_ms(ms).utc_ms() } else { ms }
    } else if let Some(d) = c.value("DURATION").and_then(ics::parse_duration).filter(|d| *d >= 0) {
        if all_day { start + (d / DAY_MS).max(1) * DAY_MS } else { start + d }
    } else if all_day {
        start + DAY_MS
    } else {
        start
    };
    if all_day && end <= start {
        end = start + DAY_MS;
    }
    if end < start {
        end = start;
    }
    let rrule = c.first("RRULE").map(|p| p.value.trim().to_uppercase()).filter(|r| r.contains("FREQ="));
    let list = |name: &str| -> Vec<i64> {
        c.all(name)
            .flat_map(|p| p.value.split(',').filter_map(|v| when_of_value(v, p)).map(|w| when_ms(&w, zones, all_day)).collect::<Vec<_>>())
            .take(5000)
            .collect()
    };
    let rdates = list("RDATE");
    let exdates = list("EXDATE");
    let rid = c.first("RECURRENCE-ID");
    let rid_ms = rid.and_then(when_of).map(|w| when_ms(&w, zones, all_day));
    let mut reminders: Vec<i32> = c.children.iter().filter(|a| a.name == "VALARM").filter_map(|a| trigger_minutes(a, start, end)).map(|m| m.min(i32::MAX as i64) as i32).collect();
    reminders.sort();
    reminders.dedup();
    let attendees = c
        .all("ATTENDEE")
        .take(500)
        .map(|p| Attendee { name: p.param("CN").unwrap_or("").to_string(), email: mailto(&p.value), status: p.param("PARTSTAT").unwrap_or("NEEDS-ACTION").to_uppercase(), organizer: false })
        .collect::<Vec<_>>();
    let organizer = c.first("ORGANIZER").map(|p| mailto(&p.value));
    let uid = c.text("UID").unwrap_or_default();
    let r = EventRef { cal: cal.to_string(), uid, rid: rid.map(|p| p.value.trim().to_string()).unwrap_or_default() };
    Some(Event {
        r,
        title: c.text("SUMMARY").unwrap_or_default(),
        location: c.text("LOCATION").unwrap_or_default(),
        description: c.text("DESCRIPTION").unwrap_or_default(),
        all_day,
        zone,
        start_local,
        start,
        end,
        rrule,
        rdates,
        exdates,
        rid_ms,
        reminders,
        attendees,
        organizer,
        cancelled: c.value("STATUS").is_some_and(|s| s.trim().eq_ignore_ascii_case("CANCELLED")),
        comp: c,
    })
}

/// The guest list as the detail screen shows it: the organiser marked, and a lone attendee who is
/// the calendar's own address isn't a guest list.
pub fn guests(e: &Event, cal_email: &str) -> Vec<Attendee> {
    let mut list = e.attendees.clone();
    if let Some(o) = &e.organizer {
        if let Some(a) = list.iter_mut().find(|a| a.email.eq_ignore_ascii_case(o)) {
            a.organizer = true;
        } else if !o.is_empty() {
            let cn = e.comp.first("ORGANIZER").and_then(|p| p.param("CN")).unwrap_or("").to_string();
            list.insert(0, Attendee { name: cn, email: o.clone(), status: "ACCEPTED".into(), organizer: true });
        }
    }
    list.retain(|a| !(a.email.is_empty() && a.name.is_empty()));
    if list.len() == 1 && (list[0].email.eq_ignore_ascii_case(cal_email) || e.attendees.is_empty()) {
        return vec![];
    }
    list
}

/// Whether you declined this event (your own address in its guest list says so).
pub fn declined(e: &Event, cal_email: &str) -> bool {
    !cal_email.is_empty() && e.attendees.iter().any(|a| a.email.eq_ignore_ascii_case(cal_email) && a.status == "DECLINED")
}

/// The RECURRENCE-ID text of the occurrence at [ms] of [series], in the form EDS uses for it: the
/// series' DTSTART form (a date, a UTC time, or the wall-clock time in the event's zone).
pub fn rid_string(series: &Event, ms: i64) -> String {
    if series.all_day {
        return Date::from_utc_ms(ms).ical();
    }
    match series.comp.first("DTSTART").and_then(when_of) {
        Some(When::Utc(_)) => format!("{}Z", LocalDT::from_naive_ms(ms).ical()),
        _ => series.zone.local_at(ms).ical(),
    }
}

/// Where the occurrence of [r] at [begin] is now, for a page that stays open while it is changed:
/// a single event at its own time, an occurrence that was changed on its own as that component, and
/// one of a series whose times moved as the nearest one. (component, begin, end).
pub fn now_at(events: &[Event], info: &CalendarInfo, r: &EventRef, begin: i64) -> (EventRef, i64, i64) {
    let Some(e) = events.iter().find(|e| e.r == *r) else { return (r.clone(), begin, begin) };
    let own = (r.clone(), e.start, e.end);
    if !e.repeating() || begin <= 0 {
        return own;
    }
    let same: Vec<Event> = events.iter().filter(|x| x.r.uid == r.uid).cloned().collect();
    if let Some(o) = same.iter().find(|o| !o.r.rid.is_empty() && o.rid_ms == Some(begin) && !o.cancelled) {
        return (o.r.clone(), o.start, o.end);
    }
    let mut out = vec![];
    instances(&same, info, begin - 2 * DAY_MS, begin + 40 * DAY_MS, &mut out);
    out.iter().filter(|i| i.r == *r).min_by_key(|i| (i.begin - begin).abs()).map(|i| (r.clone(), i.begin, i.end)).unwrap_or(own)
}

/// Every occurrence of the events of one calendar between [from] and [to] (milliseconds).
/// Changed occurrences replace the ones they stand for; cancelled ones are left out.
pub fn instances(events: &[Event], info: &CalendarInfo, from: i64, to: i64, out: &mut Vec<Instance>) {
    let mut overrides: HashMap<&str, Vec<&Event>> = HashMap::new();
    let mut masters: HashMap<&str, &Event> = HashMap::new();
    for e in events {
        if e.r.rid.is_empty() {
            masters.insert(e.r.uid.as_str(), e);
        } else {
            overrides.entry(e.r.uid.as_str()).or_default().push(e);
        }
    }
    let push = |e: &Event, series: Option<&Event>, begin: i64, end: i64, out: &mut Vec<Instance>| {
        if e.cancelled || end < from || begin > to || (end == begin && begin < from) {
            return;
        }
        out.push(Instance {
            r: e.r.clone(),
            begin,
            end,
            title: e.title.clone(),
            location: e.location.clone(),
            all_day: e.all_day,
            color: info.color,
            declined: declined(e, &info.email),
            repeating: series.is_some(),
        });
    };
    for e in events {
        if !e.r.rid.is_empty() {
            // A changed occurrence without its series shows on its own.
            if !masters.contains_key(e.r.uid.as_str()) {
                push(e, None, e.start, e.end, out);
            }
            continue;
        }
        if !e.repeating() {
            push(e, None, e.start, e.end, out);
            continue;
        }
        let ovs = overrides.get(e.r.uid.as_str()).cloned().unwrap_or_default();
        let len = e.length();
        let mut used = vec![false; ovs.len()];
        let mut emit = |ms: i64, out: &mut Vec<Instance>| {
            if e.exdates.contains(&ms) {
                return;
            }
            if let Some(i) = ovs.iter().position(|o| o.rid_ms == Some(ms)) {
                used[i] = true;
                let o = ovs[i];
                push(o, Some(e), o.start, o.end, out);
                return;
            }
            push(e, Some(e), ms, ms + len, out);
        };
        let mut starts: Vec<i64> = vec![];
        // Changed occurrences can move far from where they were: look wider for those.
        let window_from = from - len - DAY_MS;
        if let Some(rule) = e.rrule.as_deref().and_then(Rule::parse) {
            let z = e.zone.clone();
            let to_ms = move |t: LocalDT| z.to_ms(t);
            let from_day = Date::from_utc_ms(window_from - 2 * DAY_MS);
            let mut n = 0;
            rule.expand(e.start_local, Some(from_day), to.saturating_add(DAY_MS), &to_ms, |t| {
                let ms = if e.all_day { t.date.utc_ms() } else { to_ms(t) };
                if ms + len >= window_from {
                    starts.push(ms);
                }
                n += 1;
                n < 200_000
            });
        } else {
            starts.push(e.start);
        }
        for r in &e.rdates {
            if !starts.contains(r) {
                starts.push(*r);
            }
        }
        starts.sort();
        for ms in starts {
            emit(ms, out);
        }
        // Changed occurrences whose original time wasn't generated (moved in from elsewhere).
        for (i, o) in ovs.iter().enumerate() {
            if !used[i] && o.rid_ms.is_some_and(|r| !e.exdates.contains(&r)) {
                push(o, Some(e), o.start, o.end, out);
            }
        }
    }
}

/// Sorts by start, longer first (Android's "BEGIN ASC, END DESC").
pub fn sort(list: &mut [Instance]) {
    list.sort_by(|a, b| a.begin.cmp(&b.begin).then(b.end.cmp(&a.end)).then(a.title.cmp(&b.title)));
}

// ---------- Writing ----------

/// What the editor saves (EventDraft). Times are instants; all-day events use [start_date] ..=
/// [end_date].
#[derive(Clone, Debug, PartialEq)]
pub struct Draft {
    pub cal: String,
    pub title: String,
    pub location: String,
    pub description: String,
    pub all_day: bool,
    pub start: i64,
    pub end: i64,
    pub start_date: Date,
    pub end_date: Date,
    pub rrule: Option<String>,
    pub tz: String,
    pub reminders: Vec<i32>,
    /// Who is invited, without the organiser ([invited]).
    pub guests: Vec<Attendee>,
    /// The calendar's own address, which organises an event with guests ("": the guest list isn't
    /// touched).
    pub me: String,
}

impl Draft {
    pub fn zone(&self) -> Zone {
        Zone::named(&self.tz).unwrap_or_else(Zone::local)
    }
}

fn stamp() -> String {
    format!("{}Z", LocalDT::from_naive_ms(now_ms()).ical())
}

fn time_prop(name: &str, ms: i64, all_day: bool, zone: &Zone) -> Prop {
    if all_day {
        return Prop::new(name, Date::from_utc_ms(ms).ical()).with("VALUE", "DATE");
    }
    match zone {
        Zone::Utc => Prop::new(name, format!("{}Z", LocalDT::from_naive_ms(ms).ical())),
        z => Prop::new(name, z.local_at(ms).ical()).with("TZID", z.id()),
    }
}

/// The time properties of [d] (DTSTART and DTEND; all-day as dates with an exclusive end).
fn set_times(c: &mut Component, d: &Draft) {
    c.remove("DURATION");
    if d.all_day {
        c.set(time_prop("DTSTART", d.start_date.utc_ms(), true, &Zone::Utc));
        c.set(time_prop("DTEND", d.end_date.max(d.start_date).add_days(1).utc_ms(), true, &Zone::Utc));
    } else {
        let z = d.zone();
        c.set(time_prop("DTSTART", d.start, false, &z));
        c.set(time_prop("DTEND", d.end.max(d.start), false, &z));
    }
}

/// The VALARMs: display alarms whose minutes are still wanted stay as they are, the rest of
/// DateCtrl's kind go, new ones are added. E-mail alarms and others DateCtrl doesn't show stay.
fn set_reminders(c: &mut Component, wanted: &[i32], title: &str, start: i64, end: i64) {
    let mut have: Vec<i32> = vec![];
    c.children.retain(|a| {
        if a.name != "VALARM" {
            return true;
        }
        match trigger_minutes(a, start, end) {
            Some(m) => {
                let m = m as i32;
                if wanted.contains(&m) && !have.contains(&m) {
                    have.push(m);
                    true
                } else {
                    false
                }
            }
            None => true,
        }
    });
    for &m in wanted {
        if have.contains(&m) {
            continue;
        }
        let mut a = Component::new("VALARM");
        a.props.push(Prop::new("ACTION", "DISPLAY"));
        a.props.push(Prop::new("TRIGGER", if m <= 0 { "PT0S".to_string() } else { format!("-{}", ics::format_duration(m as i64 * 60_000)) }).with("RELATED", "START"));
        a.props.push(Prop::new("DESCRIPTION", ics::escape(if title.is_empty() { "Reminder" } else { title })));
        c.children.push(a);
    }
}

/// The guests of [e] as the editor lists them: everyone but the organiser and the calendar itself.
pub fn invited(e: &Event, cal_email: &str) -> Vec<Attendee> {
    guests(e, cal_email).into_iter().filter(|a| !a.organizer && !a.email.eq_ignore_ascii_case(cal_email)).collect()
}

/// Whether the guest list can be changed here: the calendar has an address of its own to invite
/// from, and the event isn't somebody else's.
pub fn can_invite(e: Option<&Event>, cal_email: &str) -> bool {
    !cal_email.is_empty() && e.is_none_or(|e| e.organizer.as_deref().is_none_or(|o| o.is_empty() || o.eq_ignore_ascii_case(cal_email)))
}

/// An e-mail address as typed (also "Alice <alice@example.org>", also a mailto: link), or None.
pub fn guest_address(text: &str) -> Option<Attendee> {
    let s = text.trim();
    let (name, mail) = match (s.rfind('<'), s.ends_with('>')) {
        (Some(i), true) => (s[..i].trim().trim_matches('"').trim(), &s[i + 1..s.len() - 1]),
        _ => ("", s),
    };
    let mail = mail.trim();
    let mail = mail.strip_prefix("mailto:").unwrap_or(mail);
    let (user, host) = mail.rsplit_once('@')?;
    let bad = |c: char| c.is_whitespace() || c.is_control() || matches!(c, '<' | '>' | ',' | ';' | ':' | '"' | '@' | '(' | ')' | '\\');
    if user.is_empty() || host.is_empty() || mail.len() > 254 || user.contains(bad) || host.contains(bad) || host.starts_with('.') || host.ends_with('.') || host.contains("..") {
        return None;
    }
    let name: String = name.chars().filter(|c| !c.is_control() && *c != '"').take(200).collect();
    Some(Attendee { name, email: mail.to_string(), status: "NEEDS-ACTION".into(), organizer: false })
}

/// The guest list: guests who stay keep their line as it is (with their answer), the others go, new
/// ones are asked for an answer. The calendar's own address organises it while there are guests.
fn set_guests(c: &mut Component, d: &Draft) {
    if d.me.is_empty() {
        return;
    }
    let is_me = |p: &Prop| mailto(&p.value).eq_ignore_ascii_case(&d.me);
    let organizer = c.first("ORGANIZER").map(|p| mailto(&p.value)).unwrap_or_default();
    if !organizer.is_empty() && !organizer.eq_ignore_ascii_case(&d.me) {
        return;
    }
    let had = c.props.iter().any(|p| p.name == "ATTENDEE" && !is_me(p));
    if !had && d.guests.is_empty() {
        return;
    }
    // (A line without an address can't be matched with a guest: it stays.)
    c.props.retain(|p| p.name != "ATTENDEE" || is_me(p) || mailto(&p.value).is_empty() || d.guests.iter().any(|g| g.email.eq_ignore_ascii_case(&mailto(&p.value))));
    for g in &d.guests {
        if g.email.is_empty() || c.props.iter().any(|p| p.name == "ATTENDEE" && mailto(&p.value).eq_ignore_ascii_case(&g.email)) {
            continue;
        }
        let mut p = Prop::new("ATTENDEE", format!("mailto:{}", g.email));
        if !g.name.trim().is_empty() {
            p = p.with("CN", g.name.trim());
        }
        c.props.push(p.with("ROLE", "REQ-PARTICIPANT").with("PARTSTAT", "NEEDS-ACTION").with("RSVP", "TRUE"));
    }
    if d.guests.is_empty() {
        // Nobody left to invite: an ordinary event again.
        c.remove("ORGANIZER");
        c.props.retain(|p| p.name != "ATTENDEE" || !is_me(p));
        return;
    }
    if organizer.is_empty() {
        c.set(Prop::new("ORGANIZER", format!("mailto:{}", d.me)));
    }
    if !c.props.iter().any(|p| p.name == "ATTENDEE" && is_me(p)) {
        c.props.push(Prop::new("ATTENDEE", format!("mailto:{}", d.me)).with("ROLE", "CHAIR").with("PARTSTAT", "ACCEPTED"));
    }
}

fn touch(c: &mut Component) {
    let s = stamp();
    c.set(Prop::new("DTSTAMP", s.clone()));
    c.set(Prop::new("LAST-MODIFIED", s));
    let seq = c.value("SEQUENCE").and_then(|v| v.trim().parse::<i64>().ok()).map(|n| n + 1).unwrap_or(0);
    if seq > 0 {
        c.set(Prop::new("SEQUENCE", seq.to_string()));
    }
}

pub fn new_uid() -> String {
    use rand::RngCore;
    let mut b = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut b);
    format!("{}@datectrl", b.iter().map(|x| format!("{x:02x}")).collect::<String>())
}

/// A new VEVENT for [d].
pub fn build(d: &Draft) -> Component {
    let mut c = Component::new("VEVENT");
    c.props.push(Prop::new("UID", new_uid()));
    let s = stamp();
    c.props.push(Prop::new("DTSTAMP", s.clone()));
    c.props.push(Prop::new("CREATED", s.clone()));
    c.props.push(Prop::new("LAST-MODIFIED", s));
    apply(&mut c, d, None);
    c
}

/// [d] written into [c] (an existing event). [old_rrule] is the event's rule text: unchanged
/// rules are left exactly as written.
pub fn apply(c: &mut Component, d: &Draft, old_rrule: Option<&str>) {
    c.set_text("SUMMARY", &d.title);
    c.set_text("LOCATION", &d.location);
    c.set_text("DESCRIPTION", &d.description);
    set_times(c, d);
    match d.rrule.as_deref() {
        None => {
            c.remove("RRULE");
            c.remove("RDATE");
            c.remove("EXDATE");
        }
        Some(r) => {
            if old_rrule.map(str::to_uppercase).as_deref() != Some(&r.to_uppercase()) {
                c.set(Prop::new("RRULE", r.to_string()));
            }
        }
    }
    let (s, e) = if d.all_day { (d.start_date.utc_ms(), d.end_date.add_days(1).utc_ms()) } else { (d.start, d.end) };
    set_reminders(c, &d.reminders, &d.title, s, e);
    set_guests(c, d);
    touch(c);
}

/// A changed occurrence of [series]: its own VEVENT with the series' UID and a RECURRENCE-ID.
pub fn build_override(series: &Event, occurrence_ms: i64, d: &Draft) -> Component {
    let mut c = Component::new("VEVENT");
    for p in &series.comp.props {
        if !matches!(p.name.as_str(), "RRULE" | "RDATE" | "EXDATE" | "DTSTART" | "DTEND" | "DURATION" | "RECURRENCE-ID" | "SEQUENCE") {
            c.props.push(p.clone());
        }
    }
    c.children = series.comp.children.clone();
    let mut rid = time_prop("RECURRENCE-ID", occurrence_ms, series.all_day, &series.zone);
    if !series.all_day {
        if let Some(When::Utc(_)) = series.comp.first("DTSTART").and_then(when_of) {
            rid = time_prop("RECURRENCE-ID", occurrence_ms, false, &Zone::Utc);
        }
    }
    c.props.push(rid);
    let d = Draft { rrule: None, ..d.clone() };
    apply(&mut c, &d, None);
    c
}

/// A start for a new event on [day]: the next full hour today, 9:00 on other days (newDraft).
pub fn new_start(day: Date, z: &Zone) -> i64 {
    let now = now_ms();
    let today = z.local_at(now).date;
    if day == today {
        let t = z.local_at(now);
        let next = LocalDT::from_naive_ms(LocalDT { date: t.date, secs: t.hour() * 3600 }.naive_ms() + HOUR_MS);
        if next.date != day {
            return z.to_ms(day.at(23, 0));
        }
        return z.to_ms(next);
    }
    z.to_ms(day.at(9, 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cal() -> CalendarInfo {
        CalendarInfo { uid: "c".into(), name: "C".into(), account: String::new(), local: true, color: 1, visible: true, writable: true, backend: "local".into(), email: String::new() }
    }

    #[test]
    fn expand_with_overrides() {
        let vtz = HashMap::new();
        let zones = Zones { vtz: &vtz, local: Zone::named("Europe/Brussels").unwrap() };
        let master = ics::parse_one("BEGIN:VEVENT\r\nUID:t1\r\nDTSTART;TZID=Europe/Brussels:20261215T090000\r\nDTEND;TZID=Europe/Brussels:20261215T100000\r\nRRULE:FREQ=WEEKLY;COUNT=5\r\nEXDATE:20261229T090000\r\nSUMMARY:Test\r\nBEGIN:VALARM\r\nACTION:DISPLAY\r\nTRIGGER:-PT10M\r\nEND:VALARM\r\nEND:VEVENT\r\n").unwrap();
        let ov = ics::parse_one("BEGIN:VEVENT\r\nUID:t1\r\nRECURRENCE-ID;TZID=Europe/Brussels:20261222T090000\r\nDTSTART;TZID=Europe/Brussels:20261222T110000\r\nDTEND;TZID=Europe/Brussels:20261222T120000\r\nSUMMARY:Moved\r\nEND:VEVENT\r\n").unwrap();
        let m = read("c", master, &zones).unwrap();
        // EXDATE without TZID is floating: the phone's zone (Brussels here).
        let o = read("c", ov, &zones).unwrap();
        assert_eq!(m.reminders, vec![10]);
        let mut out = vec![];
        instances(&[m.clone(), o], &cal(), 0, i64::MAX / 4, &mut out);
        sort(&mut out);
        let titles: Vec<&str> = out.iter().map(|i| i.title.as_str()).collect();
        assert_eq!(titles, ["Test", "Moved", "Test", "Test"]);
        assert_eq!(rid_string(&m, out[2].begin), "20270105T090000");
        assert_eq!(out[1].r.rid, "20261222T090000");
    }

    #[test]
    fn page_follows_an_edit() {
        let vtz = HashMap::new();
        let zones = Zones { vtz: &vtz, local: Zone::named("Europe/Brussels").unwrap() };
        let ev = |uid: &str, s: &str| read("c", ics::parse_one(&format!("BEGIN:VEVENT\r\nUID:{uid}\r\n{s}SUMMARY:T\r\nEND:VEVENT\r\n")).unwrap(), &zones).unwrap();
        let daily = |h: &str| ev("d", &format!("DTSTART;TZID=Europe/Brussels:20261220T{h}00\r\nDTEND;TZID=Europe/Brussels:20261220T{h}30\r\nRRULE:FREQ=DAILY;COUNT=10\r\n"));
        let at = |h: u32| Zone::named("Europe/Brussels").unwrap().to_ms(Date::new(2026, 12, 23).unwrap().at(h, 0));
        let m = daily("0800");
        // Unchanged: the same occurrence.
        assert_eq!(now_at(&[m.clone()], &cal(), &m.r, at(8)), (m.r.clone(), at(8), at(8) + 30_000));
        // Only this occurrence changed: its own component, at its new time.
        let o = ev("d", "RECURRENCE-ID;TZID=Europe/Brussels:20261223T080000\r\nDTSTART;TZID=Europe/Brussels:20261223T110000\r\nDTEND;TZID=Europe/Brussels:20261223T120000\r\n");
        assert_eq!(now_at(&[m.clone(), o.clone()], &cal(), &m.r, at(8)), (o.r.clone(), at(11), at(12)));
        // The whole series moved: the same day at the new time.
        let later = daily("1000");
        assert_eq!(now_at(&[later.clone()], &cal(), &m.r, at(8)).1, at(10));
        // A single event that moved: its own time.
        let one = ev("s", "DTSTART;TZID=Europe/Brussels:20261223T150000\r\nDTEND;TZID=Europe/Brussels:20261223T160000\r\n");
        assert_eq!(now_at(&[one.clone()], &cal(), &one.r, at(9)), (one.r.clone(), at(15), at(16)));
    }

    #[test]
    fn guest_list() {
        let g = |s: &str| guest_address(s).unwrap();
        assert_eq!((g(" Alice B <alice@example.org> ").name.as_str(), g("mailto:bob@example.org").email.as_str()), ("Alice B", "bob@example.org"));
        for bad in ["", "alice", "a@", "@example.org", "a b@example.org", "a@b@example.org", "a@example..org", "a@example.org\r\nX:1", "a@example.org, b@example.org"] {
            assert!(guest_address(bad).is_none(), "{bad}");
        }
        let vtz = HashMap::new();
        let zones = Zones { vtz: &vtz, local: Zone::Utc };
        let me = "me@example.org";
        let ev = |s: &str| read("c", ics::parse_one(&format!("BEGIN:VEVENT\r\nUID:g\r\nDTSTART:20261215T090000Z\r\nDTEND:20261215T100000Z\r\nSUMMARY:G\r\n{s}END:VEVENT\r\n")).unwrap(), &zones).unwrap();
        let day = Date::new(2026, 12, 15).unwrap();
        let save = |e: &Event, guests: Vec<Attendee>, me: &str| {
            let d = Draft { cal: "c".into(), title: "G".into(), location: String::new(), description: String::new(), all_day: false, start: e.start, end: e.end, start_date: day, end_date: day, rrule: None, tz: "UTC".into(), reminders: vec![], guests, me: me.into() };
            let mut c = e.comp.clone();
            apply(&mut c, &d, None);
            read("c", ics::parse_one(&c.to_ical()).unwrap(), &zones).unwrap()
        };
        // The first guest makes the calendar the organiser; a name with a comma survives.
        let a = save(&ev(""), vec![g("\"Baker, Alice\" <alice@example.org>")], me);
        assert_eq!(a.organizer.as_deref(), Some(me));
        assert_eq!(invited(&a, me), vec![Attendee { name: "Baker, Alice".into(), email: "alice@example.org".into(), status: "NEEDS-ACTION".into(), organizer: false }]);
        assert!(guests(&a, me).iter().any(|x| x.organizer && x.email == me && x.status == "ACCEPTED"));
        // Someone who answered keeps the whole line; one leaves, one comes.
        let old = ev("ORGANIZER:mailto:me@example.org\r\nATTENDEE;PARTSTAT=ACCEPTED;X-NUM=2;CN=Alice:MAILTO:Alice@example.org\r\nATTENDEE;PARTSTAT=DECLINED:mailto:bob@example.org\r\n");
        let mut list = invited(&old, me);
        assert_eq!(list.len(), 2);
        list.remove(1);
        list.push(g("carol@example.org"));
        let b = save(&old, list, me);
        let alice = b.comp.all("ATTENDEE").find(|p| p.value.contains("Alice")).unwrap();
        assert_eq!((alice.param("PARTSTAT"), alice.param("X-NUM")), (Some("ACCEPTED"), Some("2")));
        assert_eq!(invited(&b, me).iter().map(|x| x.email.as_str()).collect::<Vec<_>>(), ["Alice@example.org", "carol@example.org"]);
        // The last one gone: an ordinary event.
        let n = save(&b, vec![], me);
        assert!(n.organizer.is_none() && n.attendees.is_empty());
        // Another organiser's event and a calendar without an address: untouched.
        let other = ev("ORGANIZER:mailto:dave@example.org\r\nATTENDEE;PARTSTAT=ACCEPTED:mailto:me@example.org\r\nATTENDEE:mailto:bob@example.org\r\n");
        assert!(!can_invite(Some(&other), me) && can_invite(Some(&old), me) && can_invite(None, me) && !can_invite(None, ""));
        assert_eq!(save(&other, vec![], me).attendees, other.attendees);
        assert_eq!(save(&old, vec![], "").attendees, old.attendees);
        // An event with only yourself in it isn't changed by saving it.
        let own = ev("ORGANIZER:mailto:me@example.org\r\nATTENDEE;PARTSTAT=ACCEPTED:mailto:me@example.org\r\n");
        assert_eq!(save(&own, vec![], me).attendees, own.attendees);
    }

    #[test]
    fn draft_round_trip() {
        let vtz = HashMap::new();
        let zones = Zones { vtz: &vtz, local: Zone::named("Europe/Brussels").unwrap() };
        let z = Zone::named("Europe/Brussels").unwrap();
        let s = z.to_ms(Date::new(2026, 12, 1).unwrap().at(14, 0));
        let d = Draft { cal: "c".into(), title: "A, b".into(), location: String::new(), description: "x\ny".into(), all_day: false, start: s, end: s + HOUR_MS, start_date: Date::new(2026, 12, 1).unwrap(), end_date: Date::new(2026, 12, 1).unwrap(), rrule: Some("FREQ=DAILY".into()), tz: "Europe/Brussels".into(), reminders: vec![0, 30], guests: vec![], me: String::new() };
        let c = build(&d);
        let e = read("c", ics::parse_one(&c.to_ical()).unwrap(), &zones).unwrap();
        assert_eq!(e.title, "A, b");
        assert_eq!(e.description, "x\ny");
        assert_eq!(e.start, s);
        assert_eq!(e.reminders, vec![0, 30]);
        assert_eq!(e.rrule.as_deref(), Some("FREQ=DAILY"));
    }
}
