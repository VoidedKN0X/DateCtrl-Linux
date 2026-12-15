// SPDX-License-Identifier: GPL-3.0-only
//! The Calendars tab (CalendarsScreen.kt): every calendar on the phone, by account: show or hide
//! each one, add, rename, recolour and delete the ones on this phone, import and export .ics
//! files, and subscribe to calendars on the web (webcal links).

use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};

use crate::cal::event::CalendarInfo;
use crate::cal::store;
use crate::i18n::{plural, t};
use crate::ui::rows::{color_dot, CALENDAR_COLORS};
use crate::ui::widgets::*;
use crate::ui::window::Window;

pub fn view(win: &Window) -> gtk::Widget {
    let w = win.clone();
    let sc = live_column(move |col| build(&w, col));
    sc.upcast()
}

fn build(win: &Window, col: &gtk::Box) {
    let w = win.clone();
    let add = square_button("list-add-symbolic", t("Add calendar"), move || calendar_dialog(&w, None));
    let (title_row, _, _) = crate::ui::home::tab_title(t("Calendars"), None, &[add]);
    col.append(&title_row);
    let cals = store::calendars();
    if cals.is_empty() {
        let w = win.clone();
        col.append(&message_view("datectrl-layers-symbolic", t("No calendars"), Some(t("Add a calendar on this phone, or add an account with a calendar (for example in Online Accounts) in the phone's settings.")), Some((t("Add calendar"), Box::new(move || calendar_dialog(&w, None))))));
    }
    // On this phone first, then the accounts by name.
    let mut groups: BTreeMap<(bool, String), Vec<CalendarInfo>> = BTreeMap::new();
    for c in cals.iter() {
        let key = if c.local { (false, String::new()) } else { (true, c.account.to_lowercase()) };
        groups.entry(key).or_default().push(c.clone());
    }
    for ((_, _), list) in groups {
        let heading = if list[0].local { t("On this phone").to_string() } else { list[0].account.clone() };
        let (g, lb) = list_group(Some(&heading), None);
        // An account's calendars: a rounded edge in the raised tone, no fill (CalendarsScreen).
        lb.add_css_class("outline-list");
        for c in list {
            lb.append(&calendar_row(win, &c));
        }
        col.append(&g);
    }
    // Import and export.
    let (g, lb) = list_group(Some(t("Import and export")), None);
    let w = win.clone();
    lb.append(&nav_row(t("Import events"), Some(t("Add the events in an .ics file to one of your calendars")), Some("document-open-symbolic"), move || pick_import(&w)));
    let w = win.clone();
    let ex = nav_row(t("Export events"), Some(t("Save a calendar, or the part of it in a date range, as an .ics file")), Some("document-save-symbolic"), move || w.push(&crate::ui::export::page(&w, None)));
    ex.set_sensitive(!cals.is_empty());
    lb.append(&ex);
    col.append(&g);
    let foot = vbox(10);
    foot.set_margin_start(4);
    foot.set_margin_top(6);
    foot.append(&note(t("Tap a calendar to show or hide its events. Calendars from accounts sync through the app that added the account; calendars on this phone stay only here and aren't backed up.")));
    let acc = gtk::Button::builder().css_classes(["flat", "accent"]).halign(gtk::Align::Start).child(&adw::ButtonContent::builder().icon_name("view-refresh-symbolic").label(t("Accounts and sync")).build()).build();
    let w = win.clone();
    acc.connect_clicked(move |_| open_accounts(&w));
    foot.append(&acc);
    col.append(&foot);
}

/// GNOME's Online Accounts, where calendar accounts are added and synced.
fn open_accounts(win: &Window) {
    crate::data::lock::expect_return();
    let ok = gio::AppInfo::create_from_commandline("gnome-control-center online-accounts", None::<&str>, gio::AppInfoCreateFlags::NONE).ok().map(|a| a.launch(&[], None::<&gio::AppLaunchContext>).is_ok()).unwrap_or(false);
    if !ok {
        win.toast(t("No app on this phone can open that"));
    }
}

fn calendar_row(win: &Window, c: &CalendarInfo) -> adw::ActionRow {
    let r = adw::ActionRow::builder().title(glib::markup_escape_text(&c.name)).activatable(true).build();
    r.set_title_lines(2);
    if !c.writable {
        r.set_subtitle(t("Read only"));
    }
    let dot = color_dot(c.color, 18);
    if !c.visible {
        dot.add_css_class("faded");
        r.add_css_class("hidden-calendar");
    }
    r.add_prefix(&dot);
    if c.local || (c.backend == "webcal" && store::removable(&c.uid)) {
        let (w, c2) = (win.clone(), c.clone());
        let e = gtk::Button::builder().icon_name("document-edit-symbolic").tooltip_text(t("Edit calendar")).css_classes(["flat"]).valign(gtk::Align::Center).build();
        e.connect_clicked(move |_| calendar_dialog(&w, Some(c2.clone())));
        r.add_suffix(&e);
    }
    let sw = gtk::Switch::builder().active(c.visible).valign(gtk::Align::Center).build();
    let uid = c.uid.clone();
    sw.connect_state_set(move |_, on| {
        store::set_visible(&uid, on);
        glib::Propagation::Proceed
    });
    r.add_suffix(&sw);
    // The row toggles the switch itself instead of through activatable-widget: the row disconnects
    // that widget's handlers by id when it goes, after release.rs dropped them (a GLib-CRITICAL).
    let sw2 = sw.downgrade();
    r.connect_activated(move |_| {
        if let Some(s) = sw2.upgrade() {
            s.set_active(!s.is_active());
        }
    });
    r
}

/// The colour chips of the calendar dialog.
fn color_picker(initial: u32) -> (gtk::Box, Rc<Cell<u32>>) {
    let b = hbox(6);
    b.set_halign(gtk::Align::Center);
    let cur = Rc::new(Cell::new(initial));
    let buttons: Rc<std::cell::RefCell<Vec<(u32, gtk::Button)>>> = Rc::default();
    for &col in CALENDAR_COLORS.iter() {
        let chip = gtk::Button::builder().css_classes(["color-chip", crate::ui::rows::color_class(col).as_str()]).tooltip_text(crate::cal::store::color_text(col)).build();
        if col == initial & 0xFFFFFF {
            chip.add_css_class("on");
            chip.set_icon_name("object-select-symbolic");
        }
        let (c2, bs) = (cur.clone(), buttons.clone());
        chip.connect_clicked(move |_| {
            c2.set(col);
            for (v, bt) in bs.borrow().iter() {
                if *v == col {
                    bt.add_css_class("on");
                    bt.set_icon_name("object-select-symbolic");
                } else {
                    bt.remove_css_class("on");
                    bt.set_child(None::<&gtk::Widget>);
                }
            }
        });
        buttons.borrow_mut().push((col, chip.clone()));
        b.append(&chip);
    }
    (b, cur)
}

/// Name and colour of a calendar on this phone; Delete when it already exists.
fn calendar_dialog(win: &Window, existing: Option<CalendarInfo>) {
    let count = store::calendars().iter().filter(|c| c.local).count();
    let initial = existing.as_ref().map(|c| c.color).unwrap_or(CALENDAR_COLORS[count % CALENDAR_COLORS.len()]);
    let content = vbox(14);
    let lb = gtk::ListBox::builder().css_classes(["boxed-list"]).selection_mode(gtk::SelectionMode::None).build();
    let name = adw::EntryRow::builder().title(t("Calendar name")).text(existing.as_ref().map(|c| c.name.as_str()).unwrap_or("")).activates_default(true).build();
    name.set_max_length(60);
    lb.append(&name);
    content.append(&lb);
    let (chips, color) = color_picker(initial);
    content.append(&chips);
    let d = adw::AlertDialog::new(Some(if existing.is_some() { t("Edit calendar") } else { t("Add calendar") }), None);
    if let Some(c) = existing.clone() {
        let w = win.clone();
        let d2 = d.clone();
        let del = gtk::Button::builder().css_classes(["flat", "destructive-text"]).halign(gtk::Align::Start).child(&adw::ButtonContent::builder().icon_name("user-trash-symbolic").label(t("Delete calendar")).build()).build();
        del.connect_clicked(move |_| {
            d2.close();
            confirm_delete(&w, &c);
        });
        content.append(&del);
    }
    d.set_extra_child(Some(&content));
    d.add_responses(&[("cancel", t("Cancel")), ("ok", t("Save"))]);
    d.set_response_appearance("ok", adw::ResponseAppearance::Suggested);
    d.set_default_response(Some("ok"));
    d.set_close_response("cancel");
    d.set_response_enabled("ok", !name.text().trim().is_empty());
    let d2 = d.clone();
    name.connect_changed(move |e| d2.set_response_enabled("ok", !e.text().trim().is_empty()));
    let w = win.clone();
    d.connect_response(None, move |_, r| {
        if r != "ok" {
            return;
        }
        let n = name.text().trim().to_string();
        let col = color.get();
        let (w, ex) = (w.clone(), existing.clone());
        glib::MainContext::default().spawn_local(async move {
            let ok = match ex {
                Some(c) => store::change_local(&c.uid, &n, col).await,
                None => store::create_local(&n, col).await.is_some(),
            };
            if !ok {
                w.toast(t("Couldn't save it"));
            }
        });
    });
    d.present(Some(win.widget()));
}

fn confirm_delete(win: &Window, c: &CalendarInfo) {
    let n = store::event_count(&c.uid) as i64;
    let (w, uid) = (win.clone(), c.uid.clone());
    confirm(win.widget(), &crate::i18n::f("Delete \"{name}\"?", &[("name", &c.name)]), &plural(n, "The calendar and its {n} event are deleted from this phone. This can't be undone.", "The calendar and its {n} events are deleted from this phone. This can't be undone.", &[]), t("Delete"), true, move || {
        let (w, uid) = (w.clone(), uid.clone());
        glib::MainContext::default().spawn_local(async move {
            if !store::delete_calendar(&uid).await {
                w.toast(t("Couldn't delete it"));
            }
        });
    });
}

/// The file picker for "Import events".
fn pick_import(win: &Window) {
    crate::data::lock::expect_return();
    let filter = gtk::FileFilter::new();
    filter.set_name(Some(t("Calendar files (.ics)")));
    for m in ["text/calendar", "application/ics", "text/x-vcalendar"] {
        filter.add_mime_type(m);
    }
    filter.add_suffix("ics");
    filter.add_suffix("ical");
    filter.add_suffix("ifb");
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    let dlg = gtk::FileDialog::builder().title(t("Import events")).modal(true).filters(&filters).build();
    let w = win.clone();
    dlg.open(Some(win.widget()), gio::Cancellable::NONE, move |r| {
        if let Ok(f) = r {
            if let Some(p) = f.path() {
                w.push(&crate::ui::import::page(&w, p));
            }
        }
    });
}

/// A webcal link was opened: subscribe to that calendar (EDS downloads and refreshes it).
pub fn subscribe(win: &Window, url: &str) {
    let url = url.trim().to_string();
    let host = glib::Uri::parse(&url.replacen("webcals://", "https://", 1).replacen("webcal://", "https://", 1), glib::UriFlags::NONE).ok().and_then(|u| u.host().map(|h| h.to_string())).unwrap_or_default();
    let content = vbox(14);
    content.append(&label(&url, &["dim-label", "caption", "mono"]));
    let lb = gtk::ListBox::builder().css_classes(["boxed-list"]).selection_mode(gtk::SelectionMode::None).build();
    let name = adw::EntryRow::builder().title(t("Calendar name")).text(&host).activates_default(true).build();
    lb.append(&name);
    content.append(&lb);
    let count = store::calendars().len();
    let (chips, color) = color_picker(CALENDAR_COLORS[count % CALENDAR_COLORS.len()]);
    content.append(&chips);
    content.append(&note(t("The phone's calendar storage downloads this calendar and keeps it up to date; DateCtrl itself never goes online. It shows as read only under On the web.")));
    let d = adw::AlertDialog::new(Some(t("Subscribe to this calendar?")), None);
    d.set_extra_child(Some(&content));
    d.add_responses(&[("cancel", t("Cancel")), ("ok", t("Subscribe"))]);
    d.set_response_appearance("ok", adw::ResponseAppearance::Suggested);
    d.set_default_response(Some("ok"));
    d.set_close_response("cancel");
    let w = win.clone();
    d.connect_response(None, move |_, r| {
        if r != "ok" {
            return;
        }
        let n = Some(name.text().trim().to_string()).filter(|n| !n.is_empty()).unwrap_or_else(|| host.clone());
        let (w, url, col) = (w.clone(), url.clone(), color.get());
        glib::MainContext::default().spawn_local(async move {
            if store::subscribe(&url, &n, col).await.is_some() {
                w.select_tab("calendars");
            } else {
                w.toast(t("Couldn't subscribe to this calendar"));
            }
        });
    });
    d.present(Some(win.widget()));
    auto_respond(&d);
}

/// For checking on a device (DATECTRL_PAGE=calendar:new|edit): the calendar dialog.
pub fn test_dialog(win: &Window, what: &str) {
    let existing = if what == "edit" { store::calendars().into_iter().find(|c| c.local) } else { None };
    calendar_dialog(win, existing);
}
