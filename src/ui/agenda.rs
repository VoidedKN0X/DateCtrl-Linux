// SPDX-License-Identifier: GPL-3.0-only
//! The Agenda tab (AgendaScreen.kt): today in a ring that fills as the day goes by, then what's
//! coming up day by day, three months ahead and a year more at a time. Search looks through every
//! event in the calendars you show, past and future, by title, place or description.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use crate::cal::event::Instance;
use crate::cal::store;
use crate::cal::time::Zone;
use crate::events::{self, Event};
use crate::i18n::{f, plural, t};
use crate::ui::rows::instance_row;
use crate::ui::widgets::*;
use crate::ui::window::Window;

struct State {
    win: Window,
    months: Cell<i64>,
    query: RefCell<String>,
    body: gtk::Box,
    pending: RefCell<Option<glib::SourceId>>,
}

/// Today inside one ring that fills as the day goes by (PulseRingHero).
fn ring_hero(value: &str, label_text: &str, fraction: f64, line: &str) -> gtk::Widget {
    let o = gtk::Overlay::new();
    let da = gtk::DrawingArea::builder().content_width(180).content_height(180).halign(gtk::Align::Center).css_classes(["ring"]).build();
    da.set_draw_func(move |w, cr, width, height| {
        let c = w.color();
        let (cx, cy) = (width as f64 / 2.0, height as f64 / 2.0);
        let r = cx.min(cy) - 8.0;
        cr.set_line_width(8.0);
        cr.set_source_rgba(c.red() as f64, c.green() as f64, c.blue() as f64, 0.18);
        cr.arc(cx, cy, r, 0.0, std::f64::consts::TAU);
        let _ = cr.stroke();
        cr.set_source_rgba(c.red() as f64, c.green() as f64, c.blue() as f64, 1.0);
        cr.set_line_cap(gtk::cairo::LineCap::Round);
        let start = -std::f64::consts::FRAC_PI_2;
        cr.arc(cx, cy, r, start, start + std::f64::consts::TAU * fraction.clamp(0.0, 1.0));
        let _ = cr.stroke();
    });
    o.set_child(Some(&da));
    let inner = vbox(2);
    inner.set_halign(gtk::Align::Center);
    inner.set_valign(gtk::Align::Center);
    inner.append(&gtk::Label::builder().label(label_text.to_uppercase()).css_classes(["ctrl-label"]).build());
    inner.append(&gtk::Label::builder().label(value).css_classes(["readout"]).build());
    o.add_overlay(&inner);
    let b = vbox(8);
    b.add_css_class("ring-hero");
    b.append(&o);
    b.append(&gtk::Label::builder().label(line).css_classes(["hero-line"]).build());
    b.upcast()
}

pub fn view(win: &Window) -> gtk::Widget {
    let col = column();
    let quick_b = square_button("datectrl-bolt-symbolic", t("Quick add"), || {});
    let add_b = square_button("list-add-symbolic", t("New event"), || {});
    let (title_row, _, _) = crate::ui::home::tab_title(t("Agenda"), None, &[quick_b.clone(), add_b.clone()]);
    col.append(&title_row);
    let search = gtk::SearchEntry::builder().placeholder_text(t("Search events")).css_classes(["search-field"]).build();
    col.append(&search);
    let body = vbox(8);
    col.append(&body);
    let st = Rc::new(State { win: win.clone(), months: Cell::new(3), query: RefCell::new(String::new()), body, pending: RefCell::new(None) });
    {
        let w = win.clone();
        quick_b.connect_clicked(move |_| crate::ui::quick::open(&w, None));
        let w = win.clone();
        add_b.connect_clicked(move |_| crate::ui::edit::new_event(&w, Zone::local().today()));
    }
    {
        let s = st.clone();
        search.connect_search_changed(move |e| {
            let q: String = e.text().chars().take(80).collect();
            s.query.replace(q);
            if let Some(id) = s.pending.borrow_mut().take() {
                id.remove();
            }
            let s2 = s.clone();
            *s.pending.borrow_mut() = Some(glib::timeout_add_local_once(std::time::Duration::from_millis(250), move || {
                s2.pending.borrow_mut().take();
                fill(&s2);
            }));
        });
    }
    // For checking on a device: DATECTRL_SEARCH=<text> starts with that search.
    if let Ok(q) = std::env::var("DATECTRL_SEARCH") {
        search.set_text(&q);
    }
    fill(&st);
    for e in [Event::Data, Event::Settings] {
        let s = st.clone();
        events::on(e, &col, move || fill(&s));
    }
    let sc = scrolled(&col);
    // Typing anywhere on the agenda searches (with a keyboard).
    search.set_key_capture_widget(Some(&sc));
    sc.upcast()
}

fn day_header(text: &str) -> gtk::Label {
    let l = ctrl_label(text);
    l.set_margin_start(4);
    l.set_margin_top(14);
    l
}

fn fill(s: &Rc<State>) {
    clear(&s.body);
    let q = s.query.borrow().trim().to_lowercase();
    let z = Zone::local();
    let today = z.today();
    if !q.is_empty() {
        search_results(s, &q);
        return;
    }
    let months = s.months.get();
    let until = today.add_months(months);
    let all = store::instances_for_days(today, until);
    // Each event under the day it starts, or today for one that's already going on.
    let mut by_day: BTreeMap<crate::cal::time::Date, Vec<Instance>> = BTreeMap::new();
    for e in all {
        by_day.entry(e.first_day(&z).max(today)).or_default().push(e);
    }
    let count = by_day.get(&today).map(Vec::len).unwrap_or(0) as i64;
    s.body.append(&ring_hero(&crate::fmt::day_and_number(today), t("Today"), crate::fmt::day_fraction(), &plural(count, "{n} event today", "{n} events today", &[])));
    if by_day.is_empty() {
        let w = s.win.clone();
        s.body.append(&message_view("appointment-new-symbolic", t("No upcoming events"), Some(&f("Nothing in the next {n} months in the calendars you show.", &[("n", &months)])), Some((t("New event"), Box::new(move || crate::ui::edit::new_event(&w, Zone::local().today()))))));
    }
    for (day, list) in by_day {
        s.body.append(&day_header(&crate::fmt::relative_day(day, true).to_uppercase()));
        for e in list {
            s.body.append(&instance_row(&s.win, &e, day));
        }
    }
    if months < 60 {
        let s2 = s.clone();
        let b = secondary_button(t("Show 12 more months"), move || {
            s2.months.set(s2.months.get() + 12);
            fill(&s2);
        });
        b.set_margin_top(14);
        s.body.append(&b);
    }
}

/// Coming up first (soonest first), then repeating events, then the past (newest first).
fn search_results(s: &Rc<State>, q: &str) {
    let z = Zone::local();
    let today = z.today();
    let hits = store::search(q, 300);
    if hits.is_empty() {
        s.body.append(&message_view("system-search-symbolic", t("No events found"), Some(t("No event in your visible calendars has this in its title, place or description, at any time.")), None));
        return;
    }
    let repeating: Vec<&Instance> = hits.iter().filter(|h| h.repeating).collect();
    let mut upcoming: Vec<&Instance> = hits.iter().filter(|h| !h.repeating && h.last_day(&z) >= today).collect();
    upcoming.sort_by_key(|h| h.begin);
    let past: Vec<&Instance> = hits.iter().filter(|h| !h.repeating && h.last_day(&z) < today).collect();
    for (label_text, list) in [(t("Coming up"), upcoming), (t("Repeating events"), repeating), (t("Past"), past)] {
        if list.is_empty() {
            continue;
        }
        s.body.append(&day_header(&label_text.to_uppercase()));
        for h in list {
            let row = instance_row(&s.win, h, h.first_day(&z));
            s.body.append(&row);
        }
    }
}
