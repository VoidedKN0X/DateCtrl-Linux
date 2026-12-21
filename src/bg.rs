// SPDX-License-Identifier: GPL-3.0-only
//! DateCtrl's own background work (ReminderReceiver, SnoozeRestoreReceiver): while reminders are
//! on, DateCtrl keeps running with the window closed (started at login with --background) and
//! checks every 20 seconds which reminders and snoozes are due.

use std::cell::{Cell, RefCell};

use gtk::prelude::*;
use gtk::{gio, glib};

use crate::data::settings;

thread_local! {
    static HOLD: RefCell<Option<gio::ApplicationHoldGuard>> = const { RefCell::new(None) };
    static STARTED: Cell<bool> = const { Cell::new(false) };
}

/// Reminders and "Run in the background" are on: DateCtrl has to keep running (and start at login).
pub fn wanted() -> bool {
    let s = settings::load();
    s.reminders && s.run_in_background
}

/// Keeps the app running with the window closed while it's wanted.
pub fn update() {
    let want = wanted();
    if let Some(app) = crate::app::get() {
        // Take the old guard out first: dropping it may let the app quit (no borrow held then).
        let old = HOLD.with(|h| h.borrow_mut().take());
        if want {
            HOLD.with(|h| h.replace(Some(old.unwrap_or_else(|| app.hold()))));
        } else {
            drop(old);
        }
    }
    set_autostart(want);
}

/// The installed binary: ~/.local/bin/datectrl when it's there (install.sh), else where this one
/// runs, without the " (deleted)" Linux adds while it's being replaced.
fn stable_exe() -> String {
    let installed = glib::home_dir().join(".local/bin/datectrl");
    if installed.exists() {
        return installed.to_string_lossy().into_owned();
    }
    let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| "datectrl".into());
    exe.strip_suffix(" (deleted)").unwrap_or(&exe).to_string()
}

/// Runs DateCtrl at login with --background while it's wanted; written again whenever it differs
/// (a moved binary, an entry from a reinstall that says "(deleted)").
fn set_autostart(on: bool) {
    let test_ok = crate::test_env("DATECTRL_TEST_AUTOSTART").is_ok_and(|v| v == "1");
    if (crate::test_env_os("DATECTRL_DATA").is_some() || crate::test_mode()) && !test_ok {
        return;
    }
    let dir = glib::user_config_dir().join("autostart");
    let file = dir.join("com.vknxworks.DateCtrl.Background.desktop");
    if !on {
        let _ = std::fs::remove_file(file);
        return;
    }
    let exe = stable_exe();
    let text = format!("[Desktop Entry]\nType=Application\nName=DateCtrl (event reminders)\nComment=Reminders for the events in your calendars\nExec={exe} --background\nIcon=com.vknxworks.DateCtrl\nNoDisplay=true\nX-GNOME-Autostart-enabled=true\n");
    if std::fs::read_to_string(&file).ok().as_deref() != Some(text.as_str()) {
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(file, text);
    }
}

/// Starts the checks once the calendars are loaded.
pub fn start() {
    if STARTED.with(|s| s.replace(true)) {
        return;
    }
    update();
    // The calendars changed: the alarms are worked out again.
    let w = gtk::Label::new(None);
    crate::events::on(crate::events::Event::Data, &w, crate::reminders::invalidate);
    std::mem::forget(w);
    glib::timeout_add_seconds_local(20, || {
        crate::reminders::tick();
        glib::ControlFlow::Continue
    });
    glib::idle_add_local_once(crate::reminders::tick);
    check_after_sleep();
    if crate::test_env_os("DATECTRL_TEST_REMINDER").is_some() {
        glib::timeout_add_seconds_local_once(2, crate::reminders::test_now);
    }
}

/// The timers above stand still while the phone sleeps: when it wakes up, what came due in the
/// meantime is shown at once instead of at the next regular check.
fn check_after_sleep() {
    gio::bus_get(gio::BusType::System, gio::Cancellable::NONE, |conn| {
        let Ok(conn) = conn else { return };
        #[allow(deprecated)]
        conn.signal_subscribe(Some("org.freedesktop.login1"), Some("org.freedesktop.login1.Manager"), Some("PrepareForSleep"), Some("/org/freedesktop/login1"), None, gio::DBusSignalFlags::NONE, |_, _, _, _, _, p| {
            if p.get::<(bool,)>().is_some_and(|(going,)| !going) {
                if crate::test_env_os("DATECTRL_DEBUG").is_some() {
                    eprintln!("reminders: the phone woke up, checking now");
                }
                crate::reminders::tick();
            }
        });
        // Kept for the life of the app.
        std::mem::forget(conn);
    });
}
