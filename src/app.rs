// SPDX-License-Identifier: GPL-3.0-only
//! The application object, notifications through it, and short vibrations (feedbackd, Android's
//! haptic feedback).

use std::cell::RefCell;

use gtk::prelude::*;
use gtk::{gio, glib};

thread_local! {
    static APP: RefCell<Option<adw::Application>> = const { RefCell::new(None) };
    static FEEDBACK: RefCell<Option<gio::DBusProxy>> = const { RefCell::new(None) };
}

/// A short vibration through feedbackd (a switch flipped, a tab changed). Does nothing without it.
pub fn haptic(event: &'static str) {
    let have = FEEDBACK.with(|f| f.borrow().clone());
    let send = move |p: &gio::DBusProxy| {
        let hints = glib::VariantDict::new(None).end();
        p.call("TriggerFeedback", Some(&(crate::app_id(), event, hints, -1i32).to_variant()), gio::DBusCallFlags::NONE, 1000, gio::Cancellable::NONE, |_| {});
    };
    match have {
        Some(p) => send(&p),
        None => {
            gio::DBusProxy::for_bus(gio::BusType::Session, gio::DBusProxyFlags::DO_NOT_LOAD_PROPERTIES | gio::DBusProxyFlags::DO_NOT_CONNECT_SIGNALS, None, "org.sigxcpu.Feedback", "/org/sigxcpu/Feedback", "org.sigxcpu.Feedback", gio::Cancellable::NONE, move |r| {
                if let Ok(p) = r {
                    send(&p);
                    FEEDBACK.with(|f| f.replace(Some(p)));
                }
            });
        }
    }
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
