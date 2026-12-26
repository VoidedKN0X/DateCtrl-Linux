// SPDX-License-Identifier: GPL-3.0-only
//! DateCtrl's settings (AppSettings.kt), in ~/.config/datectrl/settings.json, and the settings
//! file you can export and import (SettingsBackup.kt): the month view, new-event defaults and
//! reminders; never events, calendars or the app lock.

use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::data::paths;

/// The first day of the week in the month view.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum WeekStart {
    #[default]
    Phone,
    Monday,
    Saturday,
    Sunday,
}

impl WeekStart {
    pub const ALL: [WeekStart; 4] = [WeekStart::Phone, WeekStart::Monday, WeekStart::Saturday, WeekStart::Sunday];
    pub fn name(self) -> &'static str {
        match self {
            WeekStart::Phone => "PHONE",
            WeekStart::Monday => "MONDAY",
            WeekStart::Saturday => "SATURDAY",
            WeekStart::Sunday => "SUNDAY",
        }
    }
    /// The weekday it starts on (1 = Monday … 7 = Sunday).
    pub fn first_day(self) -> u32 {
        match self {
            WeekStart::Phone => crate::fmt::phone_first_weekday(),
            WeekStart::Monday => 1,
            WeekStart::Saturday => 6,
            WeekStart::Sunday => 7,
        }
    }
}

/// What the first tab shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum View {
    #[default]
    Month,
    Week,
    Day,
}

/// Seconds away before the app lock asks again; -1 = only when the app restarts.
pub const LOCK_TIMEOUTS: [i64; 6] = [0, 60, 300, 900, 3600, -1];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub view: View,
    pub week_start: WeekStart,
    /// Reminder for new events, in minutes before (-1: none).
    pub default_reminder: i32,
    /// Length of new events, in minutes.
    pub default_duration: i32,
    /// Calendar for new events ("" : the first one that can be written).
    pub default_calendar: String,
    /// DateCtrl shows event reminders as notifications.
    pub reminders: bool,
    /// "Run in the background": with reminders on, DateCtrl starts at login and keeps running with
    /// its window closed, so reminders show (on by default, like Android's reminder receiver).
    pub run_in_background: bool,
    pub week_numbers: bool,
    pub lock_timeout: i64,
    /// Kept so settings files from Android come back unchanged (Phosh can't hide windows).
    pub hide_screenshots: bool,
    pub hide_recents: bool,
    pub theme: String,
    /// "Colour from wallpaper" (on by default since Ctrl Island): the tones come from the phone's
    /// accent colour instead of DateCtrl's indigo. A new key, so the old switch (off by default
    /// before) doesn't carry over, as on Android.
    pub wallpaper_colour: bool,
    pub reduce_transparency: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            view: View::Month,
            week_start: WeekStart::Phone,
            default_reminder: 10,
            default_duration: 60,
            default_calendar: String::new(),
            reminders: true,
            run_in_background: true,
            week_numbers: false,
            lock_timeout: 0,
            hide_screenshots: false,
            hide_recents: false,
            theme: "system".into(),
            wallpaper_colour: true,
            reduce_transparency: false,
        }
    }
}

static CACHE: Mutex<Option<Settings>> = Mutex::new(None);

pub fn path() -> std::path::PathBuf {
    paths::config_dir().join("settings.json")
}

fn sanitise(mut s: Settings) -> Settings {
    if !LOCK_TIMEOUTS.contains(&s.lock_timeout) {
        s.lock_timeout = 0;
    }
    if !(-1..=4 * 7 * 1440).contains(&s.default_reminder) {
        s.default_reminder = 10;
    }
    if !(5..=24 * 60).contains(&s.default_duration) {
        s.default_duration = 60;
    }
    if !["system", "light", "dark", "black"].contains(&s.theme.as_str()) {
        s.theme = "system".into();
    }
    s
}

pub fn load() -> Settings {
    let mut c = CACHE.lock().unwrap();
    if let Some(s) = c.as_ref() {
        return s.clone();
    }
    let s: Settings = crate::intact::load(&path());
    let s = sanitise(s);
    *c = Some(s.clone());
    s
}

/// Saves a change; returns the settings after it. A storage failure keeps the change in memory, and is said (saved.rs).
pub fn update(f: impl FnOnce(&mut Settings)) -> Settings {
    change(f).0
}

/// As [update], and whether it was saved.
pub fn change(f: impl FnOnce(&mut Settings)) -> (Settings, bool) {
    let mut s = load();
    f(&mut s);
    let s = sanitise(s);
    *CACHE.lock().unwrap() = Some(s.clone());
    let ok = crate::saved::json(&s, |b| crate::intact::write(&path(), b));
    (s, ok)
}

/// Back to the defaults ("Forgot PIN?"). False: the old ones are still there.
pub fn reset() -> bool {
    if !erase(&path()) {
        return false;
    }
    *CACHE.lock().unwrap_or_else(|e| e.into_inner()) = Some(Settings::default());
    crate::intact::forget(&paths::files_dir())
}

/// [file] and what was set aside of it are off the disk. False: something is still there.
fn erase(file: &std::path::Path) -> bool {
    let gone = std::fs::remove_file(file).is_ok() || file.symlink_metadata().is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound);
    gone && file.parent().is_none_or(crate::intact::forget)
}

// ---------- The settings file ----------

pub const BACKUP_FORMAT: &str = "datectrl-settings";
pub const BACKUP_VERSION: i32 = 1;
pub const BACKUP_MAX_BYTES: usize = 256 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Backup {
    #[serde(default)]
    pub format: String,
    #[serde(default = "one")]
    pub version: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub week_start: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub week_numbers: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_reminder: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_duration: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reminders: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hide_screenshots: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hide_recents: Option<bool>,
}

fn one() -> i32 {
    1
}

#[derive(Debug, PartialEq)]
pub enum BackupError {
    NotValid,
    TooNew,
}

pub fn backup_of(s: &Settings, now: &str) -> String {
    let b = Backup {
        format: BACKUP_FORMAT.into(),
        version: BACKUP_VERSION,
        app_version: Some(env!("CARGO_PKG_VERSION").into()),
        created_at: Some(now.into()),
        week_start: Some(s.week_start.name().into()),
        week_numbers: Some(s.week_numbers),
        default_reminder: Some(s.default_reminder),
        default_duration: Some(s.default_duration),
        reminders: Some(s.reminders),
        hide_screenshots: Some(s.hide_screenshots),
        hide_recents: Some(s.hide_recents),
    };
    serde_json::to_string_pretty(&b).unwrap_or_default()
}

pub fn parse_backup(text: &str) -> Result<Backup, BackupError> {
    let b: Backup = serde_json::from_str(text).map_err(|_| BackupError::NotValid)?;
    if b.format != BACKUP_FORMAT {
        return Err(BackupError::NotValid);
    }
    if b.version > BACKUP_VERSION {
        return Err(BackupError::TooNew);
    }
    Ok(b)
}

/// [b] applied to [cur]: what's missing or out of range stays; the hide switches only turn on.
pub fn apply_backup(b: &Backup, cur: &mut Settings) {
    if let Some(w) = b.week_start.as_deref().and_then(|n| WeekStart::ALL.into_iter().find(|w| w.name() == n)) {
        cur.week_start = w;
    }
    if let Some(v) = b.week_numbers {
        cur.week_numbers = v;
    }
    if let Some(v) = b.default_reminder.filter(|v| (-1..=4 * 7 * 1440).contains(v)) {
        cur.default_reminder = v;
    }
    if let Some(v) = b.default_duration.filter(|v| (5..=24 * 60).contains(v)) {
        cur.default_duration = v;
    }
    if let Some(v) = b.reminders {
        cur.reminders = v;
    }
    cur.hide_screenshots |= b.hide_screenshots == Some(true);
    cur.hide_recents |= b.hide_recents == Some(true);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_that_cannot_be_deleted_are_told() {
        // (Root may do everything: this thread becomes a user without rights.)
        if unsafe { libc::geteuid() } == 0 {
            unsafe { libc::syscall(libc::SYS_setfsuid, 65534) };
        }
        use std::os::unix::fs::PermissionsExt;
        let d = std::env::temp_dir().join(format!("reset-date-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("settings.json");
        std::fs::write(&f, "{}").unwrap();
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o500)).unwrap();
        assert!(std::fs::write(d.join("x"), "x").is_err(), "the folder can be written, so this proves nothing");
        assert!(!erase(&f));
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert!(erase(&f) && !f.exists());
        // Nothing there is fine too.
        assert!(erase(&f));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn backup() {
        let mut s = Settings { week_start: WeekStart::Sunday, default_duration: 30, ..Default::default() };
        let text = backup_of(&s, "2026-11-21");
        let b = parse_backup(&text).unwrap();
        let mut t = Settings::default();
        apply_backup(&b, &mut t);
        assert_eq!(t.week_start, WeekStart::Sunday);
        assert_eq!(t.default_duration, 30);
        assert_eq!(parse_backup("{\"format\":\"datectrl-settings\",\"version\":9}"), Err(BackupError::TooNew));
        assert_eq!(parse_backup("{}"), Err(BackupError::NotValid));
        // An Android file: unknown fields are ignored.
        let android = "{\"format\":\"datectrl-settings\",\"version\":1,\"weekStart\":\"MONDAY\",\"defaultReminder\":99999,\"extra\":1}";
        apply_backup(&parse_backup(android).unwrap(), &mut s);
        assert_eq!(s.week_start, WeekStart::Monday);
        assert_eq!(s.default_reminder, 10);
    }
}
