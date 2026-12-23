// SPDX-License-Identifier: GPL-3.0-only
//! Dates and times as the phone's language writes them (Common.kt): English, Dutch, French and
//! German names (musl's C library has no translated ones), and the phone's 12/24-hour setting.

use crate::cal::time::{now_ms, Date, Zone, DAY_MS};
use crate::i18n::{lang, plural, t};

const MONTHS: [[&str; 12]; 4] = [
    ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"],
    ["januari", "februari", "maart", "april", "mei", "juni", "juli", "augustus", "september", "oktober", "november", "december"],
    ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"],
    ["Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"],
];
const MONTHS_SHORT: [[&str; 12]; 4] = [
    ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"],
    ["jan", "feb", "mrt", "apr", "mei", "jun", "jul", "aug", "sep", "okt", "nov", "dec"],
    ["janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc."],
    ["Jan.", "Feb.", "März", "Apr.", "Mai", "Juni", "Juli", "Aug.", "Sept.", "Okt.", "Nov.", "Dez."],
];
const DAYS: [[&str; 7]; 4] = [
    ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"],
    ["maandag", "dinsdag", "woensdag", "donderdag", "vrijdag", "zaterdag", "zondag"],
    ["lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche"],
    ["Montag", "Dienstag", "Mittwoch", "Donnerstag", "Freitag", "Samstag", "Sonntag"],
];
const DAYS_SHORT: [[&str; 7]; 4] = [
    ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"],
    ["ma", "di", "wo", "do", "vr", "za", "zo"],
    ["lun.", "mar.", "mer.", "jeu.", "ven.", "sam.", "dim."],
    ["Mo.", "Di.", "Mi.", "Do.", "Fr.", "Sa.", "So."],
];
const DAYS_NARROW: [[&str; 7]; 4] = [["M", "T", "W", "T", "F", "S", "S"], ["M", "D", "W", "D", "V", "Z", "Z"], ["L", "M", "M", "J", "V", "S", "D"], ["M", "D", "M", "D", "F", "S", "S"]];

fn li() -> usize {
    match lang() {
        "nl" => 1,
        "fr" => 2,
        "de" => 3,
        _ => 0,
    }
}

fn cap(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// The month's name on its own, capitalised ("November").
pub fn month_name(m: u32) -> String {
    cap(MONTHS[li()][(m.clamp(1, 12) - 1) as usize])
}

pub fn day_narrow(wd: u32) -> &'static str {
    DAYS_NARROW[li()][(wd.clamp(1, 7) - 1) as usize]
}
pub fn day_short(wd: u32) -> &'static str {
    DAYS_SHORT[li()][(wd.clamp(1, 7) - 1) as usize]
}
pub fn day_full(wd: u32) -> &'static str {
    DAYS[li()][(wd.clamp(1, 7) - 1) as usize]
}

/// The region of the phone's language setting ("US" in en_US.UTF-8).
fn region() -> String {
    for v in ["LC_ALL", "LC_TIME", "LANG"] {
        if let Ok(s) = std::env::var(v) {
            if let Some(r) = s.split('.').next().and_then(|l| l.split('_').nth(1)) {
                return r.to_uppercase();
            }
        }
    }
    String::new()
}

/// The first day of the week where the phone's language setting is from.
pub fn phone_first_weekday() -> u32 {
    let r = region();
    if ["US", "CA", "MX", "BR", "JP", "KR", "CN", "TW", "HK", "IL", "PH", "IN", "ZA", "SA", "PE", "CO", "VE"].contains(&r.as_str()) {
        7
    } else if ["AE", "AF", "BH", "DJ", "DZ", "EG", "IQ", "IR", "JO", "KW", "LY", "OM", "QA", "SD", "SY"].contains(&r.as_str()) {
        6
    } else {
        1
    }
}

/// The phone's clock: 24-hour unless it's set to 12 hours (GNOME's clock-format).
pub fn use_24h() -> bool {
    thread_local! {
        static H24: std::cell::OnceCell<bool> = const { std::cell::OnceCell::new() };
    }
    H24.with(|c| {
        *c.get_or_init(|| {
            use gtk::gio;
            use gtk::prelude::*;
            let schema = gio::SettingsSchemaSource::default().and_then(|s| s.lookup("org.gnome.desktop.interface", true));
            match schema {
                Some(sc) if sc.has_key("clock-format") => gio::Settings::new("org.gnome.desktop.interface").string("clock-format") != "12h",
                _ => region() != "US",
            }
        })
    })
}

/// "14:05" or "2:05 PM".
pub fn hm(h: u32, m: u32) -> String {
    if use_24h() {
        format!("{h:02}:{m:02}")
    } else {
        let hh = if h % 12 == 0 { 12 } else { h % 12 };
        format!("{hh}:{m:02} {}", if h < 12 { "AM" } else { "PM" })
    }
}

/// "14:00" or "2 PM": a whole hour beside the grid.
pub fn hour(h: u32) -> String {
    if use_24h() { hm(h, 0) } else { hm(h, 0).replace(":00", "") }
}

pub fn time(ms: i64, z: &Zone) -> String {
    let t = z.local_at(ms);
    hm(t.hour(), t.minute())
}

/// "Thursday 5 November 2026".
pub fn date_long(d: Date) -> String {
    let (wd, m) = (day_full(d.weekday()), MONTHS[li()][(d.m - 1) as usize]);
    match li() {
        3 => format!("{wd}, {}. {m} {}", d.d, d.y),
        _ => format!("{wd} {} {m} {}", d.d, d.y),
    }
}

/// "5 Nov 2026" ("05.11.2026" in German).
pub fn date_medium(d: Date) -> String {
    match li() {
        3 => format!("{:02}.{:02}.{}", d.d, d.m, d.y),
        i => format!("{} {} {}", d.d, MONTHS_SHORT[i][(d.m - 1) as usize], d.y),
    }
}

/// "Thu 5 Nov" (with the year when it isn't this year).
pub fn date_short(d: Date, today: Date) -> String {
    let i = li();
    let wd = day_short(d.weekday());
    let m = MONTHS_SHORT[i][(d.m - 1) as usize];
    let base = if i == 3 { format!("{wd} {}. {m}", d.d) } else { format!("{wd} {} {m}", d.d) };
    if d.y == today.y { base } else { format!("{base} {}", d.y) }
}

/// "Thu 5" for the agenda's ring.
pub fn day_and_number(d: Date) -> String {
    let wd = day_short(d.weekday());
    if li() == 3 { format!("{wd} {}.", d.d) } else { format!("{wd} {}", d.d) }
}

/// "Today", "Tomorrow", "Yesterday" or the date.
pub fn relative_day(d: Date, long: bool) -> String {
    let today = Zone::local().today();
    if d == today {
        t("Today").to_string()
    } else if d == today.add_days(1) {
        t("Tomorrow").to_string()
    } else if d == today.add_days(-1) {
        t("Yesterday").to_string()
    } else if long {
        date_long(d)
    } else {
        date_short(d, today)
    }
}

/// When an occurrence happens, in one line: "Today 14:00 – 15:00", "Mon 9 Nov – Wed 11 Nov".
pub fn time_range(begin: i64, end: i64, all_day: bool) -> String {
    let z = Zone::local();
    if all_day {
        let first = Date::from_utc_ms(begin);
        let last = Date::from_utc_ms(end).add_days(-1).max(first);
        return if first == last { format!("{} · {}", relative_day(first, false), t("All day")) } else { format!("{} – {}", relative_day(first, false), relative_day(last, false)) };
    }
    let a = z.local_at(begin);
    let b = z.local_at(end.max(begin));
    if end <= begin {
        format!("{} {}", relative_day(a.date, false), time(begin, &z))
    } else if a.date == b.date || end - begin < 60_000 {
        format!("{} {} – {}", relative_day(a.date, false), time(begin, &z), time(end, &z))
    } else {
        format!("{} {} – {} {}", relative_day(a.date, false), time(begin, &z), relative_day(b.date, false), time(end, &z))
    }
}

/// "09:00 – 10:00" for a day's list, or "All day"; a multi-day event shows where it starts or ends.
pub fn day_times(begin: i64, end: i64, all_day: bool, day: Date) -> String {
    if all_day {
        return t("All day").to_string();
    }
    let z = Zone::local();
    let a = z.local_at(begin);
    let b = z.local_at(end);
    let starts = a.date == day;
    let ends = b.date == day || (b.date == day.add_days(1) && b.secs == 0);
    match (starts, ends) {
        (true, true) => {
            if end <= begin {
                time(begin, &z)
            } else {
                format!("{} – {}", time(begin, &z), time(end, &z))
            }
        }
        (true, false) => format!("{} →", time(begin, &z)),
        (false, true) => format!("→ {}", time(end, &z)),
        _ => t("All day").to_string(),
    }
}

/// "At the time of the event", "10 minutes before", "1 day before".
pub fn reminder_text(minutes: i32) -> String {
    let m = minutes as i64;
    if m <= 0 {
        t("At the time of the event").to_string()
    } else if m % (7 * 1440) == 0 {
        plural(m / (7 * 1440), "{n} week before", "{n} weeks before", &[])
    } else if m % 1440 == 0 {
        plural(m / 1440, "{n} day before", "{n} days before", &[])
    } else if m % 60 == 0 {
        plural(m / 60, "{n} hour before", "{n} hours before", &[])
    } else {
        plural(m, "{n} minute before", "{n} minutes before", &[])
    }
}

/// "1 hour", "45 minutes" (event lengths).
pub fn length_text(minutes: i32) -> String {
    let m = minutes as i64;
    if m % 60 == 0 { plural(m / 60, "{n} hour", "{n} hours", &[]) } else { plural(m, "{n} minute", "{n} minutes", &[]) }
}

/// The ISO date of today, for file names.
pub fn today_iso() -> String {
    Zone::local().today().iso()
}

/// The time of day as a fraction (for the agenda's ring).
pub fn day_fraction() -> f64 {
    let z = Zone::local();
    let t = z.local_at(now_ms());
    t.secs as f64 / (DAY_MS / 1000) as f64
}
