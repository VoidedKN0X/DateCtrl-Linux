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

/// Reminders are on: DateCtrl has to keep running (and start at login).
pub fn wanted() -> bool {
    settings::load().reminders
}

/// Keeps the app running with the window closed while reminders are on.
pub fn update() {
    let want = wanted();
    if let Some(app) = crate::app::get() {
        HOLD.with(|h| {
            let mut h = h.borrow_mut();
            if want && h.is_none() {
                *h = Some(app.hold());
            } else if !want {
                *h = None;
            }
        });
    }
    set_autostart(want);
}

/// Runs DateCtrl at login with --background while reminders are on.
fn set_autostart(on: bool) {
    if std::env::var_os("DATECTRL_DATA").is_some() || crate::test_mode() {
        return;
    }
    let dir = glib::user_config_dir().join("autostart");
    let file = dir.join("com.vknxworks.DateCtrl.Background.desktop");
    if !on {
        let _ = std::fs::remove_file(file);
        return;
    }
    let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| "datectrl".into());
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(file, format!("[Desktop Entry]\nType=Application\nName=DateCtrl (event reminders)\nComment=Reminders for the events in your calendars\nExec={exe} --background\nIcon=com.vknxworks.DateCtrl\nNoDisplay=true\nX-GNOME-Autostart-enabled=true\n"));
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
    if std::env::var_os("DATECTRL_TEST_REMINDER").is_some() {
        glib::timeout_add_seconds_local_once(2, crate::reminders::test_now);
    }
}
