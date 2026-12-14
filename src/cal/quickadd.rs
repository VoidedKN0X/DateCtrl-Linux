// SPDX-License-Identifier: GPL-3.0-only
//! Quick add (QuickAdd.kt): reads "dentist friday 14:00", "lunch with Anna tomorrow 12:30-13:30",
//! "tandarts vrijdag om 14u", "dentiste vendredi à 14h30" or "Zahnarzt Freitag um 14 Uhr" into a
//! title, a day and a start (and end) time, on the phone. English, Dutch, French and German.

use crate::cal::time::Date;

/// A time of day in minutes.
pub type Hm = u32;

#[derive(Clone, Debug, PartialEq)]
pub struct QuickEvent {
    pub title: String,
    pub date: Date,
    pub start: Option<Hm>,
    pub end: Option<Hm>,
    /// The sentence named a day itself (otherwise [date] is today, or tomorrow for a time already past).
    pub date_given: bool,
}

fn weekday(w: &str) -> Option<u32> {
    Some(match w {
        "monday" | "mon" | "maandag" | "lundi" | "montag" => 1,
        "tuesday" | "tue" | "tues" | "dinsdag" | "mardi" | "dienstag" => 2,
        "wednesday" | "wed" | "woensdag" | "mercredi" | "mittwoch" => 3,
        "thursday" | "thu" | "thur" | "thurs" | "donderdag" | "jeudi" | "donnerstag" => 4,
        "friday" | "fri" | "vrijdag" | "vendredi" | "freitag" => 5,
        "saturday" | "sat" | "zaterdag" | "samedi" | "samstag" | "sonnabend" => 6,
        "sunday" | "zondag" | "dimanche" | "sonntag" => 7,
        _ => return None,
    })
}

fn month(w: &str) -> Option<u32> {
    Some(match w {
        "january" | "jan" | "januari" | "janvier" | "janv" | "januar" | "jänner" => 1,
        "february" | "feb" | "februari" | "février" | "fevrier" | "févr" | "fevr" | "fév" | "februar" => 2,
        "march" | "mar" | "maart" | "mrt" | "maa" | "mars" | "märz" | "maerz" | "mär" => 3,
        "april" | "apr" | "avril" | "avr" => 4,
        "may" | "mei" | "mai" => 5,
        "june" | "jun" | "juni" | "juin" => 6,
        "july" | "jul" | "juli" | "juillet" | "juil" => 7,
        "august" | "aug" | "augustus" | "août" | "aout" => 8,
        "september" | "sep" | "sept" | "septembre" => 9,
        "october" | "oct" | "oktober" | "okt" | "octobre" => 10,
        "november" | "nov" | "novembre" => 11,
        "december" | "dec" | "décembre" | "decembre" | "déc" | "dezember" | "dez" => 12,
        _ => return None,
    })
}

const NEXT: &[&str] = &["next", "volgende", "komende", "nächste", "nächsten", "nächster", "naechste", "naechsten", "naechster", "kommende", "kommenden"];
const NEXT_AFTER: &[&str] = &["prochain", "prochaine"];
const THIS: &[&str] = &["this", "deze", "ce", "diesen", "dieser"];
const IN: &[&str] = &["in", "over", "dans"];
const DAY_UNITS: &[&str] = &["day", "days", "dag", "dagen", "jour", "jours", "tag", "tage", "tagen"];
const WEEK_UNITS: &[&str] = &["week", "weeks", "weken", "semaine", "semaines", "woche", "wochen"];
const RANGE: &[&str] = &["-", "–", "to", "tot", "until", "till", "à", "jusqu'à", "bis"];
const TODAY: &[&str] = &["today", "vandaag", "tonight", "vanavond", "aujourd'hui", "heute"];
const TOMORROW: &[&str] = &["tomorrow", "morgen", "demain"];
const DAY_AFTER: &[&str] = &["overmorgen", "après-demain", "apres-demain", "übermorgen", "uebermorgen"];
const AT: &[&str] = &["at", "om", "à", "um"];
const LINKS: &[&str] = &["at", "om", "on", "op", "from", "van", "the", "de", "rond", "around", "à", "le", "la", "vers", "am", "um", "von", "ab", "gegen"];

fn has(list: &[&str], w: Option<&str>) -> bool {
    w.is_some_and(|w| list.contains(&w))
}

/// The parts of a time word: hour, minutes after ':' '.' or 'h', minutes after 'u', a bare 'u'/'h',
/// and am/pm (the TIME regex in QuickAdd.kt).
struct TimeParts {
    hour: u32,
    min_sep: Option<u32>,
    min_u: Option<u32>,
    marker: bool,
    ampm: String,
}

fn time_parts(w: &str) -> Option<TimeParts> {
    let b: Vec<char> = w.chars().collect();
    let mut i = 0;
    while i < b.len() && i < 2 && b[i].is_ascii_digit() {
        i += 1;
    }
    if i == 0 {
        return None;
    }
    let hour: u32 = b[..i].iter().collect::<String>().parse().ok()?;
    let mut tp = TimeParts { hour, min_sep: None, min_u: None, marker: false, ampm: String::new() };
    let digits2 = |at: usize| -> Option<u32> {
        if at + 2 <= b.len() && b[at].is_ascii_digit() && b[at + 1].is_ascii_digit() { b[at..at + 2].iter().collect::<String>().parse().ok() } else { None }
    };
    if i < b.len() {
        match b[i] {
            ':' | '.' => {
                tp.min_sep = Some(digits2(i + 1)?);
                i += 3;
            }
            'h' => {
                if let Some(m) = digits2(i + 1) {
                    tp.min_sep = Some(m);
                    i += 3;
                } else {
                    tp.marker = true;
                    i += 1;
                }
            }
            'u' => {
                if let Some(m) = digits2(i + 1) {
                    tp.min_u = Some(m);
                    i += 3;
                } else {
                    tp.marker = true;
                    i += 1;
                }
            }
            _ => {}
        }
    }
    let rest: String = b[i.min(b.len())..].iter().collect();
    match rest.as_str() {
        "" => {}
        "am" | "pm" | "a.m." | "p.m." => tp.ampm = rest,
        _ => return None,
    }
    Some(tp)
}

fn looks_like_time(w: &str) -> bool {
    time_parts(w).is_some_and(|t| t.min_sep.is_some() || t.min_u.is_some() || !t.ampm.is_empty() || w.ends_with('u') || w.ends_with('h'))
}

/// One time ("14:00", "14u30", "2pm"); [partner] lends its am/pm ("2-4pm").
fn time(w: &str, partner: Option<&str>) -> Option<Hm> {
    let t = time_parts(w)?;
    let mut h = t.hour;
    let min = t.min_sep.or(t.min_u).unwrap_or(0);
    let mut ampm = t.ampm.clone();
    if ampm.is_empty() {
        if let Some(p) = partner.and_then(time_parts) {
            ampm = p.ampm;
        }
    }
    if ampm.starts_with('p') && (1..=11).contains(&h) {
        h += 12;
    }
    if ampm.starts_with('a') && h == 12 {
        h = 0;
    }
    if !ampm.is_empty() && !(1..=12).contains(&t.hour) {
        return None;
    }
    if h > 23 || min > 59 {
        return None;
    }
    Some(h * 60 + min)
}

fn ordinal(w: &str) -> Option<u32> {
    let digits: String = w.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() || digits.len() > 2 {
        return None;
    }
    let rest = &w[digits.len()..];
    if !["", "st", "nd", "rd", "th", "e", "de", "ste", "er"].contains(&rest) {
        return None;
    }
    digits.parse().ok()
}

fn is_year(w: &str) -> bool {
    w.len() == 4 && w.chars().all(|c| c.is_ascii_digit())
}

/// The next [day]/[month] from today on.
fn upcoming(day: u32, month: u32, today: Date) -> Option<Date> {
    let d = Date::new(today.y, month, day).or_else(|| Date::new(today.y + 1, month, day))?;
    if d < today { Date::new(today.y + 1, month, day) } else { Some(d) }
}

fn date_at(low: &[String], i: usize, today: Date) -> Option<(Date, usize)> {
    let w = low[i].as_str();
    // ISO: 2027-12-03
    let dash: Vec<&str> = w.split('-').collect();
    if dash.len() == 3 && dash[0].len() == 4 && dash.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())) && dash[1].len() <= 2 && dash[2].len() <= 2 {
        return Date::new(dash[0].parse().ok()?, dash[1].parse().ok()?, dash[2].parse().ok()?).map(|d| (d, 1));
    }
    // 3/12, 3-12-2027, 3.12.2027 (day before month)
    for sep in ['/', '.', '-'] {
        let p: Vec<&str> = w.split(sep).collect();
        if (p.len() == 2 || p.len() == 3) && p.iter().all(|x| !x.is_empty() && x.chars().all(|c| c.is_ascii_digit())) && p[0].len() <= 2 && p[1].len() <= 2 && (p.len() == 2 || p[2].len() == 2 || p[2].len() == 4) {
            if sep == '.' && p.len() == 2 {
                return None;
            }
            let (day, month): (u32, u32) = (p[0].parse().ok()?, p[1].parse().ok()?);
            return if p.len() == 2 {
                upcoming(day, month, today).map(|d| (d, 1))
            } else {
                let y: i32 = p[2].parse().ok()?;
                Date::new(if p[2].len() == 2 { 2000 + y } else { y }, month, day).map(|d| (d, 1))
            };
        }
    }
    let next = low.get(i + 1).map(String::as_str);
    if let (Some(dn), Some(m)) = (ordinal(w), next.and_then(month)) {
        let y = low.get(i + 2).filter(|y| is_year(y));
        return match y {
            Some(y) => Date::new(y.parse().ok()?, m, dn).map(|d| (d, 3)),
            None => upcoming(dn, m, today).map(|d| (d, 2)),
        };
    }
    if let (Some(m), Some(dn)) = (month(w), next.and_then(ordinal)) {
        let y = low.get(i + 2).filter(|y| is_year(y));
        return match y {
            Some(y) => Date::new(y.parse().ok()?, m, dn).map(|d| (d, 3)),
            None => upcoming(dn, m, today).map(|d| (d, 2)),
        };
    }
    None
}

/// A time or range at word [i]; returns start, end and how many words it took.
fn time_at(low: &[String], i: usize) -> Option<(Hm, Option<Hm>, usize)> {
    let w = low[i].as_str();
    let uhr = |at: usize| low.get(at).map(String::as_str) == Some("uhr");
    let with_uhr = |s: Hm, e: Option<Hm>, n: usize| (s, e, if uhr(i + n) { n + 1 } else { n });
    // One word with a dash: "14:00-15:30", "14-16u".
    if let Some(pos) = w.char_indices().skip(1).find(|(_, c)| *c == '-' || *c == '–').map(|(p, _)| p) {
        let a = &w[..pos];
        let b = &w[pos + w[pos..].chars().next().unwrap().len_utf8()..];
        if !b.is_empty() {
            if let (Some(e), Some(s)) = (time(b, None), time(a, Some(b))) {
                if looks_like_time(a) || looks_like_time(b) || uhr(i + 1) {
                    return Some(with_uhr(s, Some(e), 1));
                }
            }
        }
    }
    let start = time(w, None)?;
    let bare = !looks_like_time(w) && !uhr(i + 1);
    let n1 = low.get(i + 1).map(String::as_str);
    if let Some(n1) = n1 {
        if n1.chars().count() > 1 && (n1.starts_with('-') || n1.starts_with('–')) {
            let other = &n1[n1.chars().next().unwrap().len_utf8()..];
            if let Some(e) = time(other, None) {
                if !bare || looks_like_time(other) || uhr(i + 2) {
                    return Some(with_uhr(time(w, Some(other)).unwrap_or(start), Some(e), 2));
                }
            }
        }
        if RANGE.contains(&n1) {
            if let Some(other) = low.get(i + 2) {
                if let Some(e) = time(other, None) {
                    if !bare || looks_like_time(other) || uhr(i + 3) {
                        return Some(with_uhr(time(w, Some(other)).unwrap_or(start), Some(e), 3));
                    }
                }
            }
        }
    }
    if bare && !has(AT, i.checked_sub(1).and_then(|j| low.get(j)).map(String::as_str)) {
        return None;
    }
    Some(with_uhr(start, None, 1))
}

/// [text] read on [today]; [now] (minutes) decides whether a time without a day is today or tomorrow.
pub fn parse(text: &str, today: Date, now: Option<Hm>) -> Option<QuickEvent> {
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.is_empty() {
        return None;
    }
    let low: Vec<String> = words
        .iter()
        .map(|w| {
            let w = w.to_lowercase().replace('\u{2019}', "'");
            let w = w.trim_end_matches([',', ';', '!', '?']).to_string();
            if w.ends_with('.') && !w.ends_with("m.") { w[..w.len() - 1].to_string() } else { w }
        })
        .collect();
    let mut used = vec![false; words.len()];
    let mut date: Option<Date> = None;
    let mut start: Option<Hm> = None;
    let mut end: Option<Hm> = None;
    let take = |used: &mut Vec<bool>, from: usize, n: usize| {
        for u in used.iter_mut().skip(from).take(n) {
            *u = true;
        }
        let mut j = from as isize - 1;
        while j >= 0 && !used[j as usize] && LINKS.contains(&low[j as usize].as_str()) {
            used[j as usize] = true;
            j -= 1;
        }
    };
    let mut i = 0;
    while i < low.len() {
        if used[i] {
            i += 1;
            continue;
        }
        let w = low[i].as_str();
        let n1 = low.get(i + 1).map(String::as_str);
        let n2 = low.get(i + 2).map(String::as_str);
        if date.is_none() {
            let d: Option<(Date, usize)> = if w == "ce" && n1 == Some("soir") || w == "heute" && n1 == Some("abend") {
                Some((today, 2))
            } else if TODAY.contains(&w) {
                Some((today, 1))
            } else if TOMORROW.contains(&w) {
                Some((today.add_days(1), 1))
            } else if DAY_AFTER.contains(&w) {
                Some((today.add_days(2), 1))
            } else if w == "day" && n1 == Some("after") && n2 == Some("tomorrow") {
                Some((today.add_days(2), 3))
            } else if NEXT.contains(&w) && n1.and_then(weekday).is_some() {
                Some((today.next_weekday(weekday(n1.unwrap()).unwrap(), true), 2))
            } else if NEXT.contains(&w) && has(WEEK_UNITS, n1) {
                Some((monday_of(today.add_days(7)), 2))
            } else if weekday(w).is_some() && has(NEXT_AFTER, n1) {
                Some((today.next_weekday(weekday(w).unwrap(), true), 2))
            } else if WEEK_UNITS.contains(&w) && has(NEXT_AFTER, n1) {
                Some((monday_of(today.add_days(7)), 2))
            } else if THIS.contains(&w) && n1.and_then(weekday).is_some() {
                Some((today.next_weekday(weekday(n1.unwrap()).unwrap(), false), 2))
            } else if let Some(wd) = weekday(w) {
                Some((today.next_weekday(wd, false), 1))
            } else if IN.contains(&w) && n1.and_then(|n| n.parse::<i64>().ok()).is_some() && (has(DAY_UNITS, n2) || has(WEEK_UNITS, n2)) {
                let n: i64 = n1.unwrap().parse().unwrap();
                Some((if has(DAY_UNITS, n2) { today.add_days(n.clamp(0, 3650)) } else { today.add_days(7 * n.clamp(0, 520)) }, 3))
            } else {
                date_at(&low, i, today)
            };
            if let Some((d, n)) = d {
                date = Some(d);
                take(&mut used, i, n);
                i += n;
                continue;
            }
        }
        if start.is_none() {
            if let Some((s, e, n)) = time_at(&low, i) {
                start = Some(s);
                end = e;
                take(&mut used, i, n);
                i += n;
                continue;
            }
        }
        i += 1;
    }
    let title = words.iter().enumerate().filter(|(k, _)| !used[*k]).map(|(_, w)| *w).collect::<Vec<_>>().join(" ");
    let title = title.trim().trim_matches([',', '-', '–']).trim().to_string();
    let given = date.is_some();
    let mut day = date.unwrap_or(today);
    if !given {
        if let (Some(s), Some(n)) = (start, now) {
            if s < n {
                day = today.add_days(1);
            }
        }
    }
    Some(QuickEvent { title, date: day, start, end, date_given: given })
}

/// The Monday of the week [d] is in ("next week" is the Monday of next week).
fn monday_of(d: Date) -> Date {
    d.add_days(-(d.weekday() as i64 - 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn today() -> Date {
        Date::new(2026, 11, 21).unwrap()
    }
    fn p(s: &str) -> QuickEvent {
        parse(s, today(), None).unwrap()
    }
    fn hm(h: u32, m: u32) -> Option<Hm> {
        Some(h * 60 + m)
    }

    /// Absurd counts ("in -9223372036854775808 days", "in 99999999999 weeks") never overflow.
    #[test]
    fn huge_and_negative_counts() {
        for s in ["call in -9223372036854775808 days", "call in 9223372036854775807 weeks", "call in -3 weeks"] {
            let _ = parse(s, today(), None);
        }
        let e = p("call in 99999 days");
        assert!(e.date <= today().add_days(3650));
    }

    #[test]
    fn quick() {
        let e = p("dentist friday 14:00");
        assert_eq!(e.title, "dentist");
        assert_eq!(e.date, Date::new(2026, 11, 27).unwrap());
        assert_eq!(e.start, hm(14, 0));
        assert!(e.date_given);
        let e = p("Tandarts vrijdag om 14u30");
        assert_eq!(e.title, "Tandarts");
        assert_eq!(e.start, hm(14, 30));
        let a = p("lunch with Anna tomorrow 12:30-13:30");
        assert_eq!(a.title, "lunch with Anna");
        assert_eq!(a.date, today().add_days(1));
        assert_eq!((a.start, a.end), (hm(12, 30), hm(13, 30)));
        let b = p("vergadering maandag van 14u tot 16u");
        assert_eq!(b.title, "vergadering");
        assert_eq!(b.date, Date::new(2026, 11, 23).unwrap());
        assert_eq!((b.start, b.end), (hm(14, 0), hm(16, 0)));
        assert_eq!((p("gym 2pm to 4pm").start, p("gym 2pm to 4pm").end), (hm(14, 0), hm(16, 0)));
        assert_eq!((p("call 2-4pm").start, p("call 2-4pm").end), (hm(14, 0), hm(16, 0)));
        let e = p("standup 9:00 - 9:15 monday");
        assert_eq!((e.start, e.end, e.title.as_str()), (hm(9, 0), hm(9, 15), "standup"));
        assert_eq!(p("party 3 dec").date, Date::new(2026, 12, 3).unwrap());
        assert_eq!(p("party December 3rd").date, Date::new(2026, 12, 3).unwrap());
        assert_eq!(p("verjaardag 3 maart").date, Date::new(2027, 3, 3).unwrap());
        assert_eq!(p("x 5/1").date, Date::new(2027, 1, 5).unwrap());
        let f = p("dentiste vendredi à 14h30");
        assert_eq!((f.title.as_str(), f.start), ("dentiste", hm(14, 30)));
        let g = p("Zahnarzt Freitag um 14 Uhr");
        assert_eq!((g.title.as_str(), g.start), ("Zahnarzt", hm(14, 0)));
        assert_eq!(p("meeting next week").date, Date::new(2026, 11, 23).unwrap());
        assert_eq!(p("x vendredi prochain").date, Date::new(2026, 11, 27).unwrap());
        assert_eq!(p("x in 3 days").date, today().add_days(3));
        assert_eq!(p("x 14.00").start, hm(14, 0));
        assert_eq!(p("3 kids").start, None);
        let late = parse("call 9:00", today(), Some(10 * 60)).unwrap();
        assert_eq!(late.date, today().add_days(1));
        assert!(!late.date_given);
    }
}
