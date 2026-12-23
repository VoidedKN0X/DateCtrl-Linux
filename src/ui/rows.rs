// SPDX-License-Identifier: GPL-3.0-only
//! Shared pieces of the calendar screens (Rows.kt): an event's card on a day, calendar colour
//! dots, and the defaults for new events.

use std::cell::RefCell;
use std::collections::HashSet;

use adw::prelude::*;

use crate::cal::event::{CalendarInfo, Instance};
use crate::cal::store;
use crate::cal::time::Date;
use crate::data::settings::Settings;
use crate::i18n::t;
use crate::ui::widgets::*;
use crate::ui::window::Window;

thread_local! {
    static COLORS: RefCell<(Option<gtk::CssProvider>, HashSet<u32>, String)> = RefCell::new((None, HashSet::new(), String::new()));
}

/// A CSS class that paints a background in [color] (calendar colours: one rule per colour).
pub fn color_class(color: u32) -> String {
    let c = color & 0xFFFFFF;
    let name = format!("cal-{c:06x}");
    COLORS.with(|s| {
        let mut s = s.borrow_mut();
        if s.1.insert(c) {
            s.2.push_str(&format!(".{name} {{ background-color: #{c:06x}; }}\n.{name}.faded {{ background-color: alpha(#{c:06x}, 0.4); }}\n"));
            s.2.push_str(&format!("button.time-event.{name} {{ background: color-mix(in srgb, #{c:06x} 32%, var(--window-bg-color)); box-shadow: inset 4px 0 0 #{c:06x}; }}\nbutton.time-event.narrow.{name} {{ box-shadow: inset 2px 0 0 #{c:06x}; }}\nbutton.time-event.faded.{name} {{ background: color-mix(in srgb, #{c:06x} 12%, var(--window-bg-color)); }}\n"));
            let text = s.2.clone();
            let css = s.0.get_or_insert_with(|| {
                let p = gtk::CssProvider::new();
                if let Some(d) = gtk::gdk::Display::default() {
                    gtk::style_context_add_provider_for_display(&d, &p, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1);
                }
                p
            });
            css.load_from_string(&text);
        }
    });
    name
}

/// A small coloured square (a calendar's colour).
pub fn color_dot(color: u32, size: i32) -> gtk::Box {
    let b = gtk::Box::builder().width_request(size).height_request(size).valign(gtk::Align::Center).halign(gtk::Align::Center).css_classes(["color-dot", color_class(color).as_str()]).build();
    b
}

/// One event on a day (InstanceRow): colour bar, title, times and place. Tapping opens it.
pub fn instance_row(win: &Window, e: &Instance, day: Date) -> gtk::Button {
    let row = hbox(12);
    let bar = gtk::Box::builder().width_request(4).height_request(40).valign(gtk::Align::Center).css_classes(["color-bar", color_class(e.color).as_str()]).build();
    if e.declined {
        bar.add_css_class("faded");
    }
    row.append(&bar);
    let col = vbox(2);
    col.set_hexpand(true);
    col.set_valign(gtk::Align::Center);
    let title = if e.title.trim().is_empty() { t("(No title)").to_string() } else { e.title.clone() };
    let tl = gtk::Label::builder().label(&title).xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).lines(2).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["event-title"]).build();
    if e.declined {
        tl.add_css_class("declined");
        let attrs = gtk::pango::AttrList::new();
        attrs.insert(gtk::pango::AttrInt::new_strikethrough(true));
        tl.set_attributes(Some(&attrs));
    }
    col.append(&tl);
    let mut sub = crate::fmt::day_times(e.begin, e.end, e.all_day, day);
    if !e.location.trim().is_empty() {
        sub = format!("{sub} · {}", e.location.trim());
    }
    col.append(&gtk::Label::builder().label(&sub).xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["mono", "dim-label"]).build());
    row.append(&col);
    let b = gtk::Button::builder().child(&row).css_classes(["event-card"]).build();
    let (w, r, begin, end) = (win.clone(), e.r.clone(), e.begin, e.end);
    b.connect_clicked(move |_| w.push(&crate::ui::event::page(&w, r.clone(), begin, end)));
    b
}

/// The calendar new events go to: the one picked in Settings, or the first that can be written
/// (an account's visible one first).
pub fn default_calendar(s: &Settings, cals: &[CalendarInfo]) -> Option<CalendarInfo> {
    let w: Vec<&CalendarInfo> = cals.iter().filter(|c| c.writable).collect();
    w.iter().find(|c| c.uid == s.default_calendar).or_else(|| w.iter().find(|c| c.visible && !c.local)).or_else(|| w.iter().find(|c| c.visible)).or_else(|| w.first()).map(|c| (*c).clone())
}

/// "Work · On this phone" or "Work · the account" (import and export pickers).
pub fn calendar_label(c: &CalendarInfo) -> String {
    format!("{} · {}", c.name, if c.local { t("On this phone").to_string() } else { c.account.clone() })
}

/// The writable calendars, for pickers.
pub fn writable() -> Vec<CalendarInfo> {
    store::calendars().into_iter().filter(|c| c.writable).collect()
}

/// Colours for new calendars (the Ctrl accent first).
pub const CALENDAR_COLORS: [u32; 8] = [0x818CF8, 0x4F8EF7, 0x2BB673, 0xF2B63D, 0xF2704D, 0xE0558F, 0x35B8C4, 0x8A8F98];

/// A centred spinner while something loads.
pub fn spinner() -> gtk::Widget {
    adw::Spinner::builder().width_request(32).height_request(32).halign(gtk::Align::Center).valign(gtk::Align::Center).margin_top(24).margin_bottom(24).build().upcast()
}
