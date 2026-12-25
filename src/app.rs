// SPDX-License-Identifier: GPL-3.0-only
//! The application object, notifications through it, and short vibrations (feedbackd, Android's
//! haptic feedback).

use std::cell::RefCell;

use gtk::prelude::*;
use gtk::gio;

thread_local! {
    static APP: RefCell<Option<adw::Application>> = const { RefCell::new(None) };
}

/// A short vibration through feedbackd (a switch flipped, a tab changed). Does nothing without it.
pub fn haptic(event: &'static str) {
    crate::haptic::haptic(crate::app_id(), event);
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
