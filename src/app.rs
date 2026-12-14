// SPDX-License-Identifier: GPL-3.0-only
//! The application object, and notifications through it.

use std::cell::RefCell;

use gtk::gio;
use gtk::prelude::*;

thread_local! {
    static APP: RefCell<Option<adw::Application>> = const { RefCell::new(None) };
}

pub fn set(app: &adw::Application) {
    APP.with(|a| a.replace(Some(app.clone())));
}

pub fn get() -> Option<adw::Application> {
    APP.with(|a| a.borrow().clone())
}

pub fn notify(id: &str, n: &gio::Notification) {
    if let Some(app) = get() {
        n.set_icon(&gio::ThemedIcon::new(crate::APP_ID));
        app.send_notification(Some(id), n);
    }
}

pub fn withdraw(id: &str) {
    if let Some(app) = get() {
        app.withdraw_notification(id);
    }
}
