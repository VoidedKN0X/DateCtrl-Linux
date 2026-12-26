// SPDX-License-Identifier: GPL-3.0-only
//! Event reminders as notifications (Reminders.kt, Snoozes.kt). Android's calendar storage told
//! the app when a reminder was due; here DateCtrl's own process (running in the background while
//! reminders are on) works out when the alarms (VALARM) of events in the calendars you show are
//! due, and posts a notification with Snooze (10 minutes) and Dismiss.
//!
//! What DateCtrl keeps (reminders.json in its private folder): the time it last checked, and the
//! waiting snoozes (event ids and times, no titles: those are read from the calendar when due).
//! A snooze survives a restart. Reminders missed while the phone was off are shown when DateCtrl
//! starts, unless the event ended more than an hour ago.

use gtk::gio;
use gtk::prelude::*;
use serde::{Deserialize, Serialize};

use crate::cal::event::{EventRef, Instance};
use crate::cal::store;
use crate::cal::time::{now_ms, DAY_MS, HOUR_MS, MINUTE_MS};
use crate::data::{paths, settings};
use crate::i18n::t;

const SNOOZE_MS: i64 = 10 * MINUTE_MS;
/// An event that ended longer ago than this gets no reminder any more.
const LATE_MS: i64 = HOUR_MS;
/// A snooze older than this is never shown.
const MAX_SNOOZE_AGE: i64 = 7 * DAY_MS;
/// How far back missed reminders are looked for (the phone was off).
const LOOKBACK: i64 = 2 * DAY_MS;
const MAX_SNOOZES: usize = 50;
/// The furthest ahead a reminder can be (imported files allow 60 days).
const MAX_AHEAD: i64 = 61 * DAY_MS;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Snooze {
    pub key: String,
    pub begin: i64,
    pub end: i64,
    pub all_day: bool,
    pub at: i64,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct State {
    last_check: i64,
    snoozes: Vec<Snooze>,
    /// Notifications on screen now (their ids), to take them away when asked.
    shown: Vec<String>,
}

pub fn path() -> std::path::PathBuf {
    paths::files_dir().join("reminders.json")
}

/// Reads the file: that is what finds damage.
pub fn check() {
    load();
}

thread_local! {
    /// What couldn't be saved, so that a snoozed reminder still comes back while DateCtrl runs, and one that was shown
    /// isn't shown again at every check.
    static UNSAVED: std::cell::RefCell<Option<State>> = const { std::cell::RefCell::new(None) };
}

/// Settings says so with the reminders.
pub fn unsaved() -> bool {
    UNSAVED.with(|u| u.borrow().is_some())
}

fn load() -> State {
    UNSAVED.with(|u| u.borrow().clone()).unwrap_or_else(|| crate::intact::load(&path()))
}

fn save(s: &State) {
    if save_to(&path(), s) {
        crate::events::emit(crate::events::Event::Settings);
    }
}

/// True: whether it can be saved has changed. (Said once, not at every check.)
fn save_to(p: &std::path::Path, s: &State) -> bool {
    let r = serde_json::to_vec(s).map_err(std::io::Error::other).and_then(|b| crate::intact::write(p, &b));
    let failed = r.is_err();
    let before = UNSAVED.with(|u| u.replace(failed.then(|| s.clone()))).is_some();
    if failed && !before {
        crate::saved::tell(r);
    }
    failed != before
}

/// One due alarm.
#[derive(Clone, Debug)]
struct Due {
    at: i64,
    inst: Instance,
}

thread_local! {
    /// The alarms of the next day (and the recent past), worked out when the calendars change.
    static UPCOMING: std::cell::RefCell<Option<(i64, Vec<Due>)>> = const { std::cell::RefCell::new(None) };
}

/// Forget the worked-out alarms (the calendars changed).
pub fn invalidate() {
    UPCOMING.with(|u| u.replace(None));
}

fn upcoming(now: i64) -> Vec<Due> {
    if let Some((made, list)) = UPCOMING.with(|u| u.borrow().clone()) {
        if now - made < 10 * MINUTE_MS {
            return list;
        }
    }
    let mut list = vec![];
    for inst in store::instances(now - LOOKBACK, now + MAX_AHEAD) {
        let Some(e) = store::event(&inst.r) else { continue };
        if inst.declined {
            continue;
        }
        for &m in &e.reminders {
            let at = inst.begin - m as i64 * MINUTE_MS;
            if at > now - LOOKBACK && at <= now + DAY_MS {
                list.push(Due { at, inst: inst.clone() });
            }
        }
    }
    list.sort_by_key(|d| d.at);
    UPCOMING.with(|u| u.replace(Some((now, list.clone()))));
    list
}

/// Evolution's own reminder service shows the same reminders: then DateCtrl leaves them to it.
pub fn other_notifier_running() -> bool {
    let Ok(rd) = std::fs::read_dir("/proc") else { return false };
    let uid = unsafe_uid();
    for e in rd.flatten() {
        let n = e.file_name();
        if !n.to_string_lossy().bytes().all(|c| c.is_ascii_digit()) {
            continue;
        }
        if let Ok(md) = std::fs::metadata(e.path()) {
            use std::os::unix::fs::MetadataExt;
            if md.uid() != uid {
                continue;
            }
        }
        if let Ok(c) = std::fs::read(e.path().join("cmdline")) {
            if String::from_utf8_lossy(&c).contains("evolution-alarm-notify") {
                return true;
            }
        }
    }
    false
}

fn unsafe_uid() -> u32 {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata("/proc/self").map(|m| m.uid()).unwrap_or(0)
}

/// Checks what's due now: new alarms since the last check, and snoozes. Main thread, once the
/// calendars are loaded.
pub fn tick() {
    if !store::ready() || store::failed() {
        return;
    }
    let now = now_ms();
    let mut st = load();
    let enabled = settings::load().reminders && !other_notifier_running();
    let since = if st.last_check <= 0 || st.last_check > now { now - MINUTE_MS } else { st.last_check.max(now - LOOKBACK) };
    if enabled {
        for d in upcoming(now) {
            if d.at > since && d.at <= now && d.inst.end > now - LATE_MS {
                show(&d.inst, &mut st);
            }
        }
    }
    // Snoozes that are due.
    let (due, keep): (Vec<Snooze>, Vec<Snooze>) = st.snoozes.drain(..).partition(|s| s.at <= now);
    st.snoozes = keep;
    for s in due {
        if s.at < now - MAX_SNOOZE_AGE || !enabled {
            continue;
        }
        let Some(r) = EventRef::from_key(&s.key) else { continue };
        if let Some(e) = store::event(&r) {
            if s.end > now - LATE_MS {
                let inst = Instance { r, begin: s.begin, end: s.end, title: e.title.clone(), location: e.location.clone(), all_day: s.all_day, color: 0, declined: false, repeating: false };
                show(&inst, &mut st);
            }
        }
    }
    st.last_check = now;
    // The next thing due before the next regular check gets a timer of its own (on time).
    let next = upcoming(now).iter().map(|d| d.at).chain(st.snoozes.iter().map(|s| s.at)).filter(|t| *t > now).min();
    save(&st);
    if let Some(n) = next.filter(|n| *n - now < 20_000) {
        gtk::glib::timeout_add_local_once(std::time::Duration::from_millis((n - now + 200) as u64), tick);
    }
}

fn notification_id(key: &str, begin: i64) -> String {
    use sha2::Digest;
    let h = sha2::Sha256::digest(format!("{key}@{begin}").as_bytes());
    format!("reminder-{}", h[..8].iter().map(|b| format!("{b:02x}")).collect::<String>())
}

/// The target the notification's buttons carry: event key, begin, end, all-day, and this install's
/// secret token ([open_token]).
fn target(i: &Instance) -> String {
    format!("{}\u{1e}{}\u{1e}{}\u{1e}{}\u{1e}{}", i.r.key(), i.begin, i.end, i.all_day as u8, open_token())
}

fn token_path() -> std::path::PathBuf {
    paths::files_dir().join("reminder-token")
}

/// A random secret made once per install and kept in DateCtrl's private folder (never in a settings
/// file). Every reminder notification carries it; the notification's actions can be called by any app
/// on the session bus, so only one that carries it may cancel a waiting snooze (Snoozes.openToken).
pub fn open_token() -> String {
    if let Some(t) = std::fs::read_to_string(token_path()).ok().map(|s| s.trim().to_string()).filter(|s| s.len() >= 32 && s.bytes().all(|b| b.is_ascii_hexdigit())) {
        return t;
    }
    use rand::RngCore;
    let mut b = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut b);
    let t: String = b.iter().map(|x| format!("{x:02x}")).collect();
    let _ = paths::write_atomic(&token_path(), t.as_bytes());
    t
}

/// Compared in constant time; empty or missing never matches (SnoozePlan.tokenMatches).
pub fn token_matches(expected: &str, given: Option<&str>) -> bool {
    let Some(g) = given.filter(|g| !g.is_empty()) else { return false };
    if expected.is_empty() || expected.len() != g.len() {
        return false;
    }
    expected.bytes().zip(g.bytes()).fold(0u8, |a, (x, y)| a | (x ^ y)) == 0
}

/// The token part of a target (None for notifications from before it existed).
fn target_token(s: &str) -> Option<&str> {
    s.split('\u{1e}').nth(4)
}

fn from_reminder(tg: &str) -> bool {
    token_matches(&open_token(), target_token(tg))
}

pub fn parse_target(s: &str) -> Option<(String, i64, i64, bool)> {
    let mut p = s.split('\u{1e}');
    Some((p.next()?.to_string(), p.next()?.parse().ok()?, p.next()?.parse().ok()?, p.next()? == "1"))
}

fn show(i: &Instance, st: &mut State) {
    let title = if i.title.trim().is_empty() { t("(No title)").to_string() } else { i.title.clone() };
    let mut body = crate::fmt::time_range(i.begin, i.end, i.all_day);
    if !i.location.trim().is_empty() {
        body = format!("{body} · {}", i.location.trim());
    }
    let n = gio::Notification::new(&title);
    n.set_body(Some(&body));
    n.set_priority(gio::NotificationPriority::High);
    n.set_category(Some("x-gnome.calendar"));
    let tg = target(i).to_variant();
    n.set_default_action_and_target_value("app.open-reminder", Some(&tg));
    n.add_button_with_target_value(t("Snooze"), "app.snooze", Some(&tg));
    n.add_button_with_target_value(t("Dismiss"), "app.dismiss", Some(&tg));
    let id = notification_id(&i.r.key(), i.begin);
    crate::app::notify(&id, &n);
    if !st.shown.contains(&id) {
        st.shown.push(id);
        if st.shown.len() > 100 {
            st.shown.remove(0);
        }
    }
}

fn withdraw(key: &str, begin: i64, st: &mut State) {
    let id = notification_id(key, begin);
    crate::app::withdraw(&id);
    st.shown.retain(|s| *s != id);
}

/// "Dismiss": the notification goes, and a snooze waiting for it too (only when [tg] carries this
/// install's token, so another app can't cancel a snooze).
pub fn dismiss(tg: &str) {
    let Some((key, begin, _, _)) = parse_target(tg) else { return };
    let mut st = load();
    withdraw(&key, begin, &mut st);
    if from_reminder(tg) {
        st.snoozes.retain(|s| !(s.key == key && s.begin == begin));
    }
    save(&st);
}

/// "Snooze": shown again in 10 minutes, also after a restart.
pub fn snooze(tg: &str) {
    let Some((key, begin, end, all_day)) = parse_target(tg) else { return };
    let mut st = load();
    withdraw(&key, begin, &mut st);
    // Without this install's token a waiting snooze is never moved later (another app could keep
    // putting a reminder off that way).
    if from_reminder(tg) {
        st.snoozes.retain(|s| !(s.key == key && s.begin == begin));
    } else if st.snoozes.iter().any(|s| s.key == key && s.begin == begin) {
        save(&st);
        return;
    }
    st.snoozes.push(Snooze { key, begin, end, all_day, at: now_ms() + SNOOZE_MS });
    // At most 50 remembered: the ones due earliest go first.
    if st.snoozes.len() > MAX_SNOOZES {
        st.snoozes.sort_by_key(|s| s.at);
        let n = st.snoozes.len() - MAX_SNOOZES;
        st.snoozes.drain(..n);
    }
    save(&st);
}

/// Opened from the notification: it goes, and so does a snooze waiting for it (with the token).
pub fn opened(tg: &str) {
    dismiss(tg);
}

/// An event (or one occurrence) was deleted: its snoozes and notifications go.
pub fn cancel_event(cal: &str, uid: &str, rid: Option<&str>) {
    let mut st = load();
    let prefix = format!("{cal}\u{1f}{uid}\u{1f}");
    let gone: Vec<Snooze> = st.snoozes.iter().filter(|s| s.key.starts_with(&prefix) && rid.is_none_or(|r| s.key.ends_with(&format!("\u{1f}{r}")) || s.key == prefix)).cloned().collect();
    for g in &gone {
        withdraw(&g.key, g.begin, &mut st);
    }
    st.snoozes.retain(|s| !gone.contains(s));
    save(&st);
    invalidate();
}

/// The waiting snoozes (for checks).
#[allow(dead_code)]
pub fn snoozes() -> Vec<Snooze> {
    load().snoozes
}

/// Takes away every reminder on screen (app.clear-reminders, for checks on a device).
pub fn clear_shown() {
    let mut st = load();
    for id in std::mem::take(&mut st.shown) {
        crate::app::withdraw(&id);
    }
    save(&st);
}

/// "Forgot PIN?" resets DateCtrl's own files: notifications and snoozes go too (the token stays, as
/// on Android, so reminders already on screen keep working).
pub fn reset() {
    let st = load();
    for id in &st.shown {
        crate::app::withdraw(id);
    }
    let _ = std::fs::remove_file(path());
    UNSAVED.with(|u| u.replace(None));
    invalidate();
}

/// For checking on a device (DATECTRL_TEST_REMINDER=1): shows a reminder for the next event now.
pub fn test_now() {
    let now = now_ms();
    let list = store::instances(now - HOUR_MS, now + 30 * DAY_MS);
    if let Some(i) = list.into_iter().next() {
        let mut st = load();
        show(&i, &mut st);
        save(&st);
        // Taken away again after a few seconds, so a check leaves nothing behind.
        let key = i.r.key();
        gtk::glib::timeout_add_seconds_local_once(6, move || {
            let mut st = load();
            withdraw(&key, i.begin, &mut st);
            save(&st);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A reminder snoozed while nothing can be saved comes back all the same, and is saved when it can be.
    #[test]
    fn an_unsaved_snooze_is_kept() {
        let d = std::env::temp_dir().join(format!("datectrl-snooze-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let p = d.join("reminders.json");
        // (A folder with something in it is in the way.)
        std::fs::create_dir_all(p.join("x")).unwrap();
        let s = State { last_check: 5, snoozes: vec![Snooze { key: "k".into(), begin: 1, end: 2, all_day: false, at: 3 }], shown: vec![] };
        assert!(save_to(&p, &s) && unsaved());
        assert!(!save_to(&p, &s) && unsaved());
        assert!(load().snoozes == s.snoozes && load().last_check == 5);
        std::fs::remove_dir_all(&p).unwrap();
        assert!(save_to(&p, &load()) && !unsaved());
        assert_eq!(crate::intact::load::<State>(&p).snoozes, s.snoozes);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn token_must_match() {
        let tok = "ab".repeat(32);
        assert!(token_matches(&tok, Some(&tok)));
        assert!(!token_matches(&tok, Some(&"ac".repeat(32))));
        assert!(!token_matches(&tok, Some("")));
        assert!(!token_matches(&tok, None));
        assert!(!token_matches("", Some("")));
        assert!(!token_matches(&tok, Some("ab")));
        let tg = format!("cal\u{1f}uid\u{1f}\u{1e}10\u{1e}20\u{1e}0\u{1e}{tok}");
        assert_eq!(target_token(&tg), Some(tok.as_str()));
        assert_eq!(parse_target(&tg), Some(("cal\u{1f}uid\u{1f}".to_string(), 10, 20, false)));
        assert_eq!(target_token("k\u{1e}1\u{1e}2\u{1e}1"), None);
    }
}
