// SPDX-License-Identifier: GPL-3.0-only
//! An event's details (EventScreen.kt): time, calendar, repeat, place (opens in a maps app),
//! description, reminders and the guest list with replies; share (as an .ics file), edit, delete.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};

use crate::cal::event::{self, Event, EventRef};
use crate::cal::repeat::{Freq, Repeat, RepeatRule};
use crate::cal::store;
use crate::cal::time::Zone;
use crate::events::{self, Event as Ev};
use crate::i18n::{f, plural, t};
use crate::ui::rows::color_dot;
use crate::ui::widgets::*;
use crate::ui::window::Window;

/// "Every 2 weeks, until 5 Jan 2027", "Every day, 10 times".
pub fn repeat_rule_label(r: &RepeatRule) -> String {
    let n = r.interval as i64;
    let every = match r.freq {
        Freq::Daily => plural(n, "Every day", "Every {n} days", &[]),
        Freq::Weekly => plural(n, "Every week", "Every {n} weeks", &[]),
        Freq::Monthly => plural(n, "Every month", "Every {n} months", &[]),
        Freq::Yearly => plural(n, "Every year", "Every {n} years", &[]),
    };
    if let Some(u) = r.until {
        f("{every}, until {date}", &[("every", &every), ("date", &crate::fmt::date_medium(u))])
    } else if let Some(c) = r.count {
        plural(c as i64, "{every}, {n} time", "{every}, {n} times", &[("every", &every)])
    } else {
        every
    }
}

pub fn repeat_label(rrule: Option<&str>, zone: &Zone) -> String {
    if let Some(r) = RepeatRule::parse(rrule, zone) {
        if r.interval > 1 || r.until.is_some() || r.count.is_some() {
            return repeat_rule_label(&r);
        }
    }
    match Repeat::of(rrule) {
        Repeat::Never => t("Doesn't repeat"),
        Repeat::Daily => t("Every day"),
        Repeat::Weekly => t("Every week"),
        Repeat::Monthly => t("Every month"),
        Repeat::Yearly => t("Every year"),
        Repeat::Custom => t("Custom repeat"),
    }
    .to_string()
}

pub fn status_text(a: &event::Attendee) -> Option<&'static str> {
    if a.organizer {
        return Some(t("Organiser"));
    }
    match a.status.as_str() {
        "ACCEPTED" => Some(t("Going")),
        "DECLINED" => Some(t("Not going")),
        "TENTATIVE" => Some(t("Maybe")),
        _ => None,
    }
}

/// The detail page of [r]'s occurrence at [begin]..[end] (0: the event's own times).
pub fn page(win: &Window, r: EventRef, begin: i64, end: i64) -> adw::NavigationPage {
    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let share = square_button("send-to-symbolic", t("Share event"), || {});
    let del = square_button("user-trash-symbolic", t("Delete"), || {});
    del.add_css_class("danger-icon");
    let edit = square_button("document-edit-symbolic", t("Edit"), || {});
    let page = sub_page(t("Event"), "event", &content, vec![share.clone().upcast(), del.clone().upcast(), edit.clone().upcast()]);
    let at = Rc::new(RefCell::new((r, begin, end)));
    let refresh = {
        let (w, at, content, share, del, edit) = (win.clone(), at.clone(), content.clone(), share.clone(), del.clone(), edit.clone());
        move || {
            clear(&content);
            let (r, begin, end) = at.borrow().clone();
            // After an edit: the changed occurrence, or the event's new time.
            let (r, begin, end) = store::now_at(&r, begin).unwrap_or((r, begin, end));
            at.replace((r.clone(), begin, end));
            match store::event(&r) {
                None => {
                    share.set_visible(false);
                    del.set_visible(false);
                    edit.set_visible(false);
                    content.append(&message_view("appointment-missed-symbolic", t("This event doesn't exist any more"), Some(t("It was deleted, or the calendar it was in is gone.")), None));
                }
                Some(e) => {
                    let writable = store::calendar(&r.cal).is_some_and(|c| c.writable);
                    share.set_visible(true);
                    del.set_visible(writable);
                    edit.set_visible(writable);
                    let sc = scrolled(&details(&w, &e, begin, end));
                    // A tap on a long description doesn't jump to its end.
                    crate::ui::stays::stays(&sc);
                    content.append(&sc);
                }
            }
        }
    };
    refresh();
    let again = crate::ui::widgets::gently(Rc::new(refresh));
    events::on(Ev::Data, &content, move || again());
    {
        let (w, a) = (win.clone(), at.clone());
        share.connect_clicked(move |_| share_event(&w, &a.borrow().0));
        let (w, a) = (win.clone(), at.clone());
        del.connect_clicked(move |_| {
            let (r, begin, _) = a.borrow().clone();
            ask_delete(&w, &r, begin)
        });
        let (w, a) = (win.clone(), at);
        edit.connect_clicked(move |_| {
            let (r, begin, _) = a.borrow().clone();
            crate::ui::edit::edit_event(&w, r, begin)
        });
    }
    page
}

fn details(win: &Window, e: &Event, begin: i64, end: i64) -> gtk::Box {
    let col = column();
    let cal = store::calendar(&e.r.cal);
    let b = if begin > 0 { begin } else { e.start };
    let en = if begin > 0 && end >= begin { end } else { b + e.length() };
    let inner = vbox(8);
    let title = gtk::Label::builder().label(if e.title.trim().is_empty() { t("(No title)") } else { e.title.as_str() }).xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).selectable(true).css_classes(["hero-title"]).build();
    inner.append(&title);
    inner.append(&gtk::Label::builder().label(crate::fmt::time_range(b, en, e.all_day)).xalign(0.0).wrap(true).css_classes(["hero-time"]).build());
    let hero = hero_card(cal.as_ref().map(|c| c.name.as_str()).filter(|n| !n.is_empty()).unwrap_or(t("Event")), None, &inner);
    col.append(&hero);

    let g = group(None, None);
    if let Some(c) = &cal {
        let row = row(t("Calendar"), Some(if c.name.is_empty() { &c.account } else { &c.name }), Some("datectrl-layers-symbolic"));
        row.add_suffix(&color_dot(c.color, 14));
        g.add(&row);
    }
    let series = if e.r.rid.is_empty() { None } else { store::series(&e.r) };
    let rule_src = if e.repeating() { Some(e) } else { series.as_ref() };
    if let Some(s) = rule_src.filter(|s| s.rrule.is_some()) {
        g.add(&row(t("Repeat"), Some(&repeat_label(s.rrule.as_deref(), &s.zone)), Some("media-playlist-repeat-symbolic")));
    }
    if !e.location.trim().is_empty() {
        let (w, place) = (win.clone(), e.location.trim().to_string());
        g.add(&nav_row(t("Location"), Some(&place.clone()), Some("mark-location-symbolic"), move || open_place(&w, &place)));
    }
    let rem = if e.reminders.is_empty() { t("No reminder").to_string() } else { e.reminders.iter().map(|m| crate::fmt::reminder_text(*m)).collect::<Vec<_>>().join(", ") };
    g.add(&row(t("Reminders"), Some(&rem), Some("preferences-system-notifications-symbolic")));
    col.append(&g);

    if !e.description.trim().is_empty() {
        let (gb, lb) = list_group(Some(t("Description")), None);
        let r = hbox(14);
        r.set_margin_top(14);
        r.set_margin_bottom(14);
        r.set_margin_start(16);
        r.set_margin_end(16);
        r.append(&icon("text-x-generic-symbolic", 16, &[]));
        let text: String = e.description.chars().take(20_000).collect();
        r.append(&gtk::Label::builder().label(&text).xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).selectable(true).hexpand(true).build());
        lb.append(&gtk::ListBoxRow::builder().child(&r).activatable(false).build());
        col.append(&gb);
    }
    let guests = event::guests(e, cal.as_ref().map(|c| c.email.as_str()).unwrap_or(""));
    if !guests.is_empty() {
        let g = group(Some(&f("Guests ({n})", &[("n", &guests.len())])), None);
        for a in guests.iter().take(200) {
            let name = if a.name.trim().is_empty() { a.email.clone() } else { a.name.clone() };
            let mut parts = vec![];
            if !a.email.is_empty() && !a.name.trim().is_empty() {
                parts.push(a.email.clone());
            }
            if let Some(s) = status_text(a) {
                parts.push(s.to_string());
            }
            g.add(&row(&name, Some(&parts.join(" · ")), Some("system-users-symbolic")));
        }
        col.append(&g);
    }
    if !cal.as_ref().is_some_and(|c| c.writable) {
        let n = label(t("This event is in a calendar you can't change from this phone."), &["mono", "dim-label"]);
        n.set_margin_start(4);
        col.append(&n);
    }
    col
}

/// Opens the place in a maps app (a geo: link with the place's text).
fn open_place(win: &Window, place: &str) {
    crate::data::lock::expect_return();
    let uri = format!("geo:0,0?q={}", glib::Uri::escape_string(place, None, false));
    let w = win.clone();
    gtk::UriLauncher::new(&uri).launch(Some(win.widget()), gio::Cancellable::NONE, move |r| {
        if r.is_err() {
            w.toast(t("No maps app on this phone can show the place"));
        }
    });
}

fn ask_delete(win: &Window, r: &EventRef, begin: i64) {
    let Some(e) = store::event(r) else { return };
    let done = {
        let w = win.clone();
        move |ok: bool| {
            if ok {
                w.pop();
            } else {
                w.toast(t("Couldn't delete it"));
            }
        }
    };
    if e.repeating() && begin > 0 {
        let rid = event::rid_string(&e, begin);
        let (cal, uid) = (e.r.cal.clone(), e.r.uid.clone());
        choice_sheet(win.widget(), t("Delete a repeating event"), vec![(false, t("Only this event").to_string()), (true, t("All events in the series").to_string())], None, move |all| {
            let (e, cal, uid, rid, done) = (e.clone(), cal.clone(), uid.clone(), rid.clone(), done.clone());
            glib::MainContext::default().spawn_local(async move {
                let ok = if all { crate::cal::ops::delete(&e).await } else { crate::cal::ops::delete_occurrence(&cal, &uid, &rid).await };
                done(ok);
            });
        });
        return;
    }
    let title = if e.title.trim().is_empty() { t("(No title)").to_string() } else { e.title.clone() };
    confirm(win.widget(), t("Delete this event?"), &f("\"{title}\" is deleted from its calendar. Calendars from accounts delete it everywhere they sync.", &[("title", &title)]), t("Delete"), true, move || {
        let (e, done) = (e.clone(), done.clone());
        glib::MainContext::default().spawn_local(async move {
            // A changed occurrence is removed as that occurrence (the series skips it).
            let ok = if e.r.rid.is_empty() { crate::cal::ops::delete(&e).await } else { crate::cal::ops::delete_occurrence(&e.r.cal, &e.r.uid, &e.r.rid).await };
            done(ok);
        });
    });
}

/// "Share event": the event (with its changed occurrences) as an .ics file where you choose.
fn share_event(win: &Window, r: &EventRef) {
    let master = EventRef { rid: String::new(), ..r.clone() };
    let events = crate::ui::export::ics_events(&r.cal, None, Some(&master.uid));
    if events.is_empty() {
        win.toast(t("Couldn't share the event"));
        return;
    }
    let title = events[0].title.clone();
    let name = crate::ui::export::file_name(if title.trim().is_empty() { t("Event") } else { &title });
    let text = crate::cal::icsfile::write(&events);
    crate::ui::export::save_text(win, t("Share event"), &name, text, |w, ok| {
        if !ok {
            w.toast(t("Couldn't share the event"));
        }
    });
}
