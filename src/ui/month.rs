// SPDX-License-Identifier: GPL-3.0-only
//! The Month tab (MonthScreen.kt): six weeks with a dot per event under each day, swipe for other
//! months, Today, optional week numbers, and the chosen day's events below.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use crate::cal::store;
use crate::cal::time::{Date, Zone};
use crate::data::settings;
use crate::events::{self, Event};
use crate::i18n::t;
use crate::ui::rows::{color_class, instance_row};
use crate::ui::widgets::*;
use crate::ui::window::Window;

/// Words that make an event a birthday (the cake easter egg), in the app's languages.
const BIRTHDAY: [&str; 5] = ["birthday", "verjaardag", "jarig", "anniversaire", "geburtstag"];

struct State {
    win: Window,
    /// The month shown (its first day).
    shown: Cell<Date>,
    carousel: adw::Carousel,
    places: [adw::Bin; 3],
    title: gtk::Label,
    year: gtk::Label,
    weekdays: gtk::Box,
    day_label: gtk::Label,
    day_title: gtk::Label,
    list: gtk::Box,
    /// Cell buttons of the middle page, by date (to move the selection without rebuilding).
    cells: RefCell<HashMap<Date, gtk::Button>>,
    rebuilding: Cell<bool>,
}

fn first_of_grid(month: Date, first_wd: u32) -> Date {
    let d = month.first_of_month();
    d.add_days(-((d.weekday() as i64 - first_wd as i64).rem_euclid(7)))
}

/// The first tab: the month, or the week or day with their hours (time.rs).
pub fn view(win: &Window) -> gtk::Widget {
    let (month, pick_month) = month(win);
    // (The room for the floating tab bar, style.css: the stack stands between the tab and the page.)
    month.add_css_class("tab-content");
    let (time, pick_time) = crate::ui::time::view(win);
    let stack = gtk::Stack::builder().vhomogeneous(false).build();
    stack.add_named(&month, Some("month"));
    stack.add_named(&time, Some("time"));
    let is_month = || settings::load().view == settings::View::Month;
    stack.set_visible_child_name(if is_month() { "month" } else { "time" });
    let st = stack.clone();
    events::on(Event::Settings, &stack, move || st.set_visible_child_name(if is_month() { "month" } else { "time" }));
    win.set_select_day(Rc::new(move |d| if is_month() { pick_month(d) } else { pick_time(d) }));
    stack.upcast()
}

fn month(win: &Window) -> (gtk::Widget, Rc<dyn Fn(Date)>) {
    let col = column();
    let today_b = square_button("datectrl-today-symbolic", t("Today"), || {});
    let quick_b = square_button("datectrl-bolt-symbolic", t("Quick add"), || {});
    let add_b = square_button("list-add-symbolic", t("New event"), || {});
    let (title_row, title, year) = crate::ui::home::tab_title("", Some(""), &[today_b.clone(), quick_b.clone(), add_b.clone()]);
    col.append(&title_row);
    // (A month that alone is wider than its room beside the buttons gets smaller letters: "Decem-ber" at a large text size.)
    let fit = {
        let beside = [today_b.clone(), quick_b.clone(), add_b.clone()];
        move |l: &gtk::Label, width: i32| {
            let taken: i32 = beside.iter().map(|b| b.measure(gtk::Orientation::Horizontal, -1).1 + 8).sum();
            word_fits(l, width.min(640) - 40 - taken);
        }
    };
    crate::ui::fit::when_sized(&title, fit.clone());
    title.connect_label_notify(move |l| {
        if let Some(r) = l.root().filter(|_| l.is_mapped()) {
            fit(l, r.width());
        }
    });
    let switch = crate::ui::time::view_switch();
    switch.set_margin_bottom(8);
    col.append(&switch);
    let weekdays = hbox(0);
    weekdays.set_homogeneous(false);
    col.append(&weekdays);
    let carousel = adw::Carousel::builder().allow_long_swipes(false).allow_scroll_wheel(false).height_request(6 * 50 + 4).build();
    col.append(&carousel);
    let day_row = hbox(8);
    day_row.set_margin_top(8);
    let dl = vbox(2);
    dl.set_hexpand(true);
    let day_label = ctrl_label("");
    let day_title = gtk::Label::builder().xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).css_classes(["title-4"]).build();
    dl.append(&day_label);
    dl.append(&day_title);
    day_row.append(&dl);
    let prev = square_button("go-previous-symbolic", t("Previous day"), || {});
    let next = square_button("go-next-symbolic", t("Next day"), || {});
    day_row.append(&prev);
    day_row.append(&next);
    col.append(&day_row);
    let list = vbox(8);
    col.append(&list);

    let st = Rc::new(State {
        win: win.clone(),
        shown: Cell::new(win.selected_day().first_of_month()),
        places: crate::ui::widgets::three_places(&carousel),
        carousel,
        title: title.clone(),
        year: year.unwrap(),
        weekdays,
        day_label,
        day_title,
        list,
        cells: RefCell::new(HashMap::new()),
        rebuilding: Cell::new(false),
    });
    {
        let w = win.clone();
        today_b.connect_clicked(move |_| w.pick_day(Zone::local().today()));
        let w = win.clone();
        quick_b.connect_clicked(move |_| crate::ui::quick::open(&w, Some(w.selected_day())));
        let w = win.clone();
        add_b.connect_clicked(move |_| crate::ui::edit::new_event(&w, w.selected_day()));
        let w = win.clone();
        prev.connect_clicked(move |_| w.pick_day(w.selected_day().add_days(-1)));
        let w = win.clone();
        next.connect_clicked(move |_| w.pick_day(w.selected_day().add_days(1)));
    }
    {
        let s = st.clone();
        st.carousel.connect_page_changed(move |c, idx| {
            // (While the pages are being replaced nobody swiped.)
            if s.rebuilding.get() || idx == 1 || !c.is_mapped() {
                return;
            }
            let s2 = s.clone();
            // Swiped to the month before or after: that one becomes the middle.
            glib::idle_add_local_once(move || {
                let m = s2.shown.get().add_months(if idx == 0 { -1 } else { 1 });
                s2.shown.set(m);
                let today = Zone::local().today();
                let day = if today.first_of_month() == m { today } else { m };
                s2.win.set_selected(day);
                rebuild(&s2);
            });
        });
    }
    let pick = {
        let s = st.clone();
        Rc::new(move |d: Date| {
            if d.first_of_month() != s.shown.get() {
                s.shown.set(d.first_of_month());
                rebuild(&s);
            } else {
                mark_selected(&s);
                fill_day(&s);
            }
        }) as Rc<dyn Fn(Date)>
    };
    rebuild(&st);
    // For checking on a device: DATECTRL_SWIPE=-1|1 swipes to the month before or after, twice.
    if let Some(dir) = crate::test_env("DATECTRL_SWIPE").ok().and_then(|v| v.parse::<i32>().ok()) {
        let s = st.clone();
        let n = Cell::new(0);
        glib::timeout_add_local(std::time::Duration::from_millis(1500), move || {
            s.carousel.scroll_to(&s.places[if dir < 0 { 0 } else { 2 }], true);
            n.set(n.get() + 1);
            if n.get() < 2 { glib::ControlFlow::Continue } else { glib::ControlFlow::Break }
        });
    }
    let sc = scrolled(&col);
    let s = st.clone();
    let again = crate::ui::widgets::when_still(&st.carousel, Rc::new(move || {
        // Behind the week or the day it waits; switching back is a change of the settings too.
        if settings::load().view == settings::View::Month {
            s.shown.set(s.win.selected_day().first_of_month());
            rebuild(&s);
        }
    }));
    for e in [Event::Data, Event::Settings] {
        let again = again.clone();
        events::on(e, &col, move || again());
    }
    // The day marked as today moves on at midnight, here and on every page that listens for changes: the week, the day and
    // the agenda, also when they aren't the one on screen.
    {
        let last = Cell::new(Zone::local().today());
        let weak = col.downgrade();
        glib::timeout_add_seconds_local(60, move || {
            if weak.upgrade().is_none() {
                return glib::ControlFlow::Break;
            }
            let now = Zone::local().today();
            if now != last.get() {
                last.set(now);
                events::emit(Event::Data);
            }
            glib::ControlFlow::Continue
        });
    }
    (sc.upcast(), pick)
}

fn rebuild(s: &Rc<State>) {
    let set = settings::load();
    let first_wd = set.week_start.first_day();
    let m = s.shown.get();
    s.title.set_label(&crate::fmt::month_name(m.m));
    s.year.set_label(&m.y.to_string());
    // Weekday names.
    clear(&s.weekdays);
    if set.week_numbers {
        s.weekdays.append(&gtk::Box::builder().width_request(26).build());
    }
    for i in 0..7 {
        let wd = (first_wd - 1 + i) % 7 + 1;
        let l = gtk::Label::builder().label(crate::fmt::day_narrow(wd)).hexpand(true).css_classes(["weekday"]).build();
        if wd >= 6 {
            l.add_css_class("dim-label");
        }
        l.update_property(&[gtk::accessible::Property::Label(crate::fmt::day_short(wd))]);
        s.weekdays.append(&l);
    }
    s.rebuilding.set(true);
    s.cells.borrow_mut().clear();
    for (place, k) in s.places.iter().zip([-1, 0, 1]) {
        place.set_child(Some(&grid(s, m.add_months(k), first_wd, set.week_numbers, k == 0)));
    }
    let s2 = Rc::downgrade(s);
    crate::ui::widgets::to_middle(&s.carousel, &s.places[1], move || {
        if let Some(s) = s2.upgrade() {
            s.rebuilding.set(false);
        }
    });
    mark_selected(s);
    fill_day(s);
}

fn grid(s: &Rc<State>, month: Date, first_wd: u32, week_numbers: bool, middle: bool) -> gtk::Grid {
    let g = gtk::Grid::builder().column_homogeneous(false).row_homogeneous(true).hexpand(true).build();
    let start = first_of_grid(month, first_wd);
    let end = start.add_days(41);
    let today = Zone::local().today();
    let z = Zone::local();
    let mut dots: HashMap<Date, Vec<u32>> = HashMap::new();
    let mut cakes = std::collections::HashSet::new();
    for e in store::instances_for_days(start, end) {
        let low = e.title.to_lowercase();
        if BIRTHDAY.iter().any(|b| low.contains(b)) {
            cakes.insert(e.first_day(&z));
        }
        let mut d = e.first_day(&z).max(start);
        let last = e.last_day(&z).min(end);
        while d <= last {
            dots.entry(d).or_default().push(e.color);
            d = d.add_days(1);
        }
    }
    for week in 0..6 {
        let col0 = if week_numbers {
            let wn = start.add_days(week * 7 + 3).iso_week();
            g.attach(&gtk::Label::builder().label(wn.to_string()).width_request(26).xalign(0.0).css_classes(["week-number"]).build(), 0, week as i32, 1, 1);
            1
        } else {
            0
        };
        for dow in 0..7 {
            let day = start.add_days(week * 7 + dow);
            // The number in the middle, the dots under it (they take no room of their own).
            let inner = gtk::Overlay::new();
            let num = if cakes.contains(&day) { "🎂".to_string() } else { day.d.to_string() };
            let num = gtk::Label::builder().label(&num).css_classes(["day-num"]).build();
            if cakes.contains(&day) {
                // A cake is higher than a number: smaller, so the dots don't touch it.
                num.set_markup("<span size=\"80%\">🎂</span>");
            }
            inner.set_child(Some(&num));
            let dr = hbox(3);
            dr.set_halign(gtk::Align::Center);
            dr.set_valign(gtk::Align::End);
            dr.set_margin_bottom(5);
            for c in dots.get(&day).map(|v| v.iter().take(3).copied().collect::<Vec<_>>()).unwrap_or_default() {
                let dot = gtk::Box::builder().width_request(5).height_request(5).css_classes(["dot", color_class(c).as_str()]).build();
                if day.first_of_month() != month {
                    dot.add_css_class("faded");
                }
                dr.append(&dot);
            }
            inner.add_overlay(&dr);
            let b = gtk::Button::builder().child(&inner).hexpand(true).css_classes(["month-cell"]).build();
            if day.first_of_month() != month {
                b.add_css_class("out");
            }
            if day == today {
                b.add_css_class("today");
            }
            b.update_property(&[gtk::accessible::Property::Label(&crate::fmt::date_long(day))]);
            let w = s.win.clone();
            b.connect_clicked(move |_| w.pick_day(day));
            g.attach(&b, col0 + dow as i32, week as i32, 1, 1);
            if middle {
                s.cells.borrow_mut().insert(day, b);
            }
        }
    }
    g
}

fn mark_selected(s: &Rc<State>) {
    let sel = s.win.selected_day();
    for (d, b) in s.cells.borrow().iter() {
        if *d == sel {
            b.add_css_class("selected");
        } else {
            b.remove_css_class("selected");
        }
    }
}

fn fill_day(s: &Rc<State>) {
    let sel = s.win.selected_day();
    s.day_label.set_label(&crate::fmt::relative_day(sel, false).to_uppercase());
    s.day_title.set_label(&crate::fmt::date_long(sel));
    clear(&s.list);
    let list = store::instances_for_days(sel, sel);
    if list.is_empty() {
        let w = s.win.clone();
        s.list.append(&message_inline(t("Nothing on this day"), None, (t("New event"), Box::new(move || crate::ui::edit::new_event(&w, w.selected_day())))));
    }
    for e in list {
        s.list.append(&instance_row(&s.win, &e, sel));
    }
}
