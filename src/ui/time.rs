// SPDX-License-Identifier: GPL-3.0-only
//! The week and the day with their hours (TimeScreen.kt), in the first tab beside the month: swipe or
//! the arrows for others, a tap on an event opens it, a tap on an empty hour starts a new one there.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use crate::cal::daylayout::{self, Block};
use crate::cal::event::Instance;
use crate::cal::store;
use crate::cal::time::{Date, Zone, MINUTE_MS, now_ms};
use crate::data::settings::{self, View};
use crate::events::{self, Event};
use crate::i18n::{f, t};
use crate::ui::rows::color_class;
use crate::ui::timegrid::{Clip, Name, TimeGrid};
use crate::ui::widgets::*;
use crate::ui::window::Window;

/// Rows of whole-day events above the hours of a week; the rest is behind "+2".
const MOST_ABOVE: usize = 3;

struct Page {
    root: gtk::Widget,
    grid: TimeGrid,
    adj: gtk::Adjustment,
}

struct State {
    win: Window,
    week: Cell<bool>,
    /// The first day shown.
    shown: Cell<Date>,
    carousel: adw::Carousel,
    pages: RefCell<Vec<Page>>,
    title: gtk::Label,
    label: gtk::Label,
    prev: gtk::Button,
    next: gtk::Button,
    rebuilding: Cell<bool>,
    /// Something changed while another view was shown.
    dirty: Cell<bool>,
    /// The hour at the top, kept from page to page; None until the view is first shown.
    top: Cell<Option<f64>>,
}

/// How much larger the phone's text is than normal.
pub fn scale() -> f64 {
    gtk::Settings::default().map_or(1.0, |s| (s.gtk_xft_dpi() as f64 / 1024.0 / 96.0).clamp(0.5, 4.0))
}

/// Month, Week or Day: what the first tab shows. Remembered.
pub fn view_switch() -> gtk::Box {
    let b = gtk::Box::builder().css_classes(["view-switch"]).hexpand(true).valign(gtk::Align::Center).build();
    let buttons: Rc<Vec<(View, gtk::ToggleButton)>> = Rc::new(
        [(View::Month, t("Month")), (View::Week, t("Week")), (View::Day, t("Day"))]
            .into_iter()
            .map(|(v, name)| {
                let l = gtk::Label::builder().label(name).ellipsize(gtk::pango::EllipsizeMode::End).build();
                let tb = gtk::ToggleButton::builder().child(&l).css_classes(["view-choice"]).hexpand(true).build();
                tb.update_property(&[gtk::accessible::Property::Label(name)]);
                (v, tb)
            })
            .collect(),
    );
    let show: Rc<dyn Fn()> = {
        let buttons = buttons.clone();
        Rc::new(move || {
            let now = settings::load().view;
            for (v, tb) in buttons.iter() {
                tb.set_active(*v == now);
            }
        })
    };
    show();
    for (v, tb) in buttons.iter() {
        let (v, show) = (*v, show.clone());
        tb.connect_clicked(move |_| {
            set_view(v);
            // Tapping the one that is on leaves it on.
            show();
        });
        b.append(tb);
    }
    events::on(Event::Settings, &b, move || show());
    b
}

pub fn set_view(v: View) {
    if settings::load().view != v {
        settings::update(|s| s.view = v);
        events::emit(Event::Settings);
    }
}

fn start_of(d: Date, week: bool) -> Date {
    if !week {
        return d;
    }
    let first = settings::load().week_start.first_day() as i64;
    d.add_days(-((d.weekday() as i64 - first).rem_euclid(7)))
}

impl State {
    fn span(&self) -> i64 {
        if self.week.get() { 7 } else { 1 }
    }
    fn active(&self) -> bool {
        settings::load().view != View::Month
    }
}

/// The week and day views, and what picking a day does there.
pub fn view(win: &Window) -> (gtk::Widget, Rc<dyn Fn(Date)>) {
    let today = square_button("datectrl-today-symbolic", t("Today"), || {});
    let quick = square_button("datectrl-bolt-symbolic", t("Quick add"), || {});
    let add = square_button("list-add-symbolic", t("New event"), || {});
    let (title_row, title, label) = crate::ui::home::tab_title("", Some(""), &[today.clone(), quick.clone(), add.clone()]);
    title_row.set_hexpand(true);
    let controls = hbox(8);
    controls.set_margin_bottom(8);
    controls.append(&view_switch());
    let prev = square_button("go-previous-symbolic", t("Previous week"), || {});
    let next = square_button("go-next-symbolic", t("Next week"), || {});
    controls.append(&prev);
    controls.append(&next);
    let head = gtk::Box::builder().orientation(gtk::Orientation::Vertical).margin_start(20).margin_end(20).build();
    head.append(&title_row);
    head.append(&controls);
    let carousel = adw::Carousel::builder().allow_long_swipes(false).allow_scroll_wheel(false).vexpand(true).build();
    let col = vbox(0);
    col.append(&adw::Clamp::builder().maximum_size(900).child(&head).build());
    col.append(&carousel);

    let week = settings::load().view == View::Week;
    let st = Rc::new(State {
        win: win.clone(),
        week: Cell::new(week),
        shown: Cell::new(start_of(win.selected_day(), week)),
        carousel,
        pages: RefCell::new(vec![]),
        title,
        label: label.unwrap(),
        prev: prev.clone(),
        next: next.clone(),
        rebuilding: Cell::new(false),
        dirty: Cell::new(true),
        top: Cell::new(None),
    });
    let w = win.clone();
    today.connect_clicked(move |_| w.pick_day(Zone::local().today()));
    let w = win.clone();
    quick.connect_clicked(move |_| crate::ui::quick::open(&w, Some(w.selected_day())));
    let w = win.clone();
    add.connect_clicked(move |_| crate::ui::edit::new_event(&w, w.selected_day()));
    for (b, dir) in [(prev, -1), (next, 1)] {
        let s = st.clone();
        b.connect_clicked(move |_| s.win.pick_day(s.win.selected_day().add_days(dir * s.span())));
    }
    let s = st.clone();
    st.carousel.connect_page_changed(move |c, idx| {
        // While the pages are being replaced, only the middle one coming into view counts.
        if s.rebuilding.get() {
            if idx == 1 {
                s.rebuilding.set(false);
            }
            return;
        }
        if idx == 1 || !c.is_mapped() {
            return;
        }
        let s2 = s.clone();
        // Swiped to the one before or after: the same weekday there, and it becomes the middle.
        glib::idle_add_local_once(move || s2.win.pick_day(s2.win.selected_day().add_days(if idx == 0 { -s2.span() } else { s2.span() })));
    });
    let s = st.clone();
    st.carousel.connect_position_notify(move |c| {
        // The neighbours come into view: at the same hour as the page being left.
        if !s.rebuilding.get() && (c.position() - 1.0).abs() > 0.001 && let Some(top) = s.top.get() {
            for p in s.pages.borrow().iter() {
                if (p.adj.value() - top).abs() > 0.5 {
                    p.adj.set_value(top);
                }
            }
        }
    });
    let s = st.clone();
    let timer: Rc<RefCell<Option<glib::SourceId>>> = Default::default();
    let t2 = timer.clone();
    st.carousel.connect_map(move |c| {
        if s.dirty.get() || s.pages.borrow().is_empty() {
            rebuild(&s);
        } else if s.rebuilding.get() && let Some(p) = s.pages.borrow().get(1) {
            // Built while hidden (under the lock screen): the middle page is scrolled to once shown.
            c.scroll_to(&p.root, false);
        }
        // The line for now moves every minute, only while it can be seen.
        let (s2, day) = (s.clone(), Cell::new(Zone::local().today()));
        let id = glib::timeout_add_seconds_local(60, move || {
            let today = Zone::local().today();
            if day.replace(today) != today {
                rebuild(&s2);
            }
            for p in s2.pages.borrow().iter() {
                p.grid.queue_allocate();
            }
            glib::ControlFlow::Continue
        });
        if let Some(old) = t2.replace(Some(id)) {
            old.remove();
        }
    });
    st.carousel.connect_unmap(move |_| {
        if let Some(id) = timer.take() {
            id.remove();
        }
    });
    for e in [Event::Data, Event::Settings] {
        let s = st.clone();
        events::on(e, &col, move || {
            let v = settings::load().view;
            if v != View::Month && s.week.replace(v == View::Week) != (v == View::Week) {
                s.top.set(None);
            }
            changed(&s);
        });
    }
    // Low (a phone on its side): the title and the switch share one row, so the hours keep their place.
    let bin = adw::BreakpointBin::builder().width_request(280).height_request(200).child(&col).build();
    let low = adw::Breakpoint::new(adw::BreakpointCondition::new_length(adw::BreakpointConditionLengthType::MaxHeight, 460.0, adw::LengthUnit::Px));
    low.add_setter(&head, "orientation", Some(&gtk::Orientation::Horizontal.to_value()));
    low.add_setter(&head, "spacing", Some(&12.to_value()));
    bin.add_breakpoint(low);
    let s = st.clone();
    let pick: Rc<dyn Fn(Date)> = Rc::new(move |_| {
        if !s.active() || s.shown.get() != start_of(s.win.selected_day(), s.week.get()) {
            changed(&s);
        }
    });
    (bin.upcast(), pick)
}

fn changed(s: &Rc<State>) {
    s.dirty.set(true);
    if s.active() && s.carousel.is_mapped() {
        rebuild(s);
    }
}

/// "December 2026", or "December 2026 – January 2027" for a week in two months.
fn week_title(start: Date) -> String {
    let end = start.add_days(6);
    let (a, b) = (crate::fmt::month_name(start.m), crate::fmt::month_name(end.m));
    if start.m == end.m {
        format!("{a} {}", start.y)
    } else if start.y == end.y {
        format!("{a} – {b} {}", end.y)
    } else {
        format!("{a} {} – {b} {}", start.y, end.y)
    }
}

fn rebuild(s: &Rc<State>) {
    s.dirty.set(false);
    let week = s.week.get();
    let start = start_of(s.win.selected_day(), week);
    s.shown.set(start);
    s.title.set_label(&if week { week_title(start) } else { crate::fmt::date_long(start) });
    // A whole date is long: smaller, so it leaves the hours their place at large text.
    if week {
        s.title.remove_css_class("day-title");
    } else {
        s.title.add_css_class("day-title");
    }
    s.label.set_label(&if week { f("Week {n}", &[("n", &start.add_days(3).iso_week())]) } else { crate::fmt::relative_day(start, false) }.to_uppercase());
    for (b, text) in [(&s.prev, if week { t("Previous week") } else { t("Previous day") }), (&s.next, if week { t("Next week") } else { t("Next day") })] {
        b.set_tooltip_text(Some(text));
        b.update_property(&[gtk::accessible::Property::Label(text)]);
    }
    if s.top.get().is_none() {
        // Where the day is: two hours before now, or at seven on other days.
        let (z, hour) = (Zone::local(), hour_height() as f64);
        let today = z.today();
        let from = if today >= start && today < start.add_days(s.span()) { (z.local_at(now_ms()).hour() as i32 - 2).clamp(0, 16) } else { 7 };
        s.top.set(Some(from as f64 * hour));
    }
    s.rebuilding.set(true);
    for p in s.pages.borrow_mut().drain(..) {
        s.carousel.remove(&p.root);
        crate::ui::release::removed(&p.root);
    }
    let all = store::instances_for_days(start.add_days(-s.span()), start.add_days(2 * s.span() - 1));
    for k in [-1, 0, 1] {
        let p = page(s, start.add_days(k * s.span()), &all, k == 0);
        s.carousel.append(&p.root);
        s.pages.borrow_mut().push(p);
    }
    let middle = |s: &State| {
        if let Some(p) = s.pages.borrow().get(1) {
            s.carousel.scroll_to(&p.root, false);
        }
    };
    middle(s);
    let s2 = s.clone();
    glib::idle_add_local_once(move || {
        middle(&s2);
        if (s2.carousel.position() - 1.0).abs() < 0.01 {
            s2.rebuilding.set(false);
        }
    });
}

fn hour_height() -> i32 {
    (34.0 * scale()).max(56.0) as i32
}

fn page(s: &Rc<State>, start: Date, all: &[Instance], middle: bool) -> Page {
    let days = s.span() as i32;
    let (z, hour) = (Zone::local(), hour_height());
    let today = z.today();
    let gutter = (44.0 * scale()).clamp(44.0, 72.0) as i32;
    let dates: Vec<Date> = (0..days).map(|i| start.add_days(i as i64)).collect();
    let col = vbox(0);
    col.set_margin_start(6);
    col.set_margin_end(16);
    let day_view = |d: Date| {
        let w = s.win.clone();
        move || {
            w.set_selected(d);
            set_view(View::Day);
        }
    };
    if days > 1 {
        let row = gtk::Box::builder().homogeneous(true).margin_start(gutter).build();
        for d in &dates {
            let c = vbox(0);
            c.append(&Clip::new(&gtk::Label::builder().label(crate::fmt::day_short(d.weekday()).trim_end_matches('.')).css_classes(["day-name"]).build(), 0));
            c.append(&gtk::Label::builder().label(d.d.to_string()).css_classes(["day-number"]).build());
            let b = gtk::Button::builder().child(&c).css_classes(["day-head"]).build();
            if *d == today {
                b.add_css_class("today");
            }
            b.update_property(&[gtk::accessible::Property::Label(&crate::fmt::date_long(*d))]);
            let open = day_view(*d);
            b.connect_clicked(move |_| open());
            row.append(&b);
        }
        col.append(&row);
    }
    let above: Vec<Vec<&Instance>> = dates.iter().map(|d| all.iter().filter(|e| daylayout::fills_day(e, *d, &z)).collect()).collect();
    if above.iter().any(|l| !l.is_empty()) {
        let row = gtk::Box::builder().homogeneous(true).margin_start(gutter).margin_top(2).margin_bottom(6).build();
        for (list, d) in above.iter().zip(&dates) {
            let c = vbox(2);
            c.set_margin_start(1);
            c.set_margin_end(1);
            let most = if days > 1 && list.len() > MOST_ABOVE { MOST_ABOVE - 1 } else { list.len() };
            for e in list.iter().take(most) {
                c.append(&event_box(s, e, *d, days > 1, if days > 1 { 22 } else { 40 }));
            }
            if list.len() > most {
                let b = gtk::Button::builder().label(format!("+{}", list.len() - most)).css_classes(["more-above"]).build();
                b.update_property(&[gtk::accessible::Property::Label(&format!("+{}, {}", list.len() - most, crate::fmt::date_long(*d)))]);
                let open = day_view(*d);
                b.connect_clicked(move |_| open());
                c.append(&b);
            }
            row.append(&c);
        }
        // Many of them on one day don't push the hours off the screen.
        col.append(&gtk::ScrolledWindow::builder().child(&row).hscrollbar_policy(gtk::PolicyType::Never).propagate_natural_height(true).max_content_height(150).build());
    }
    let grid = TimeGrid::new(days, hour, gutter);
    for (i, d) in dates.iter().enumerate() {
        for b in daylayout::of(all, *d, &z) {
            let Block { from, to, index, .. } = b;
            grid.add(&event_box(s, &all[index], *d, days > 1, (to - from) * hour / 60 - 2), i as i32, b);
        }
        if *d == today {
            grid.show_now(i as i32);
        }
    }
    let tap = gtk::GestureClick::new();
    let (w, g) = (s.win.clone(), grid.clone());
    tap.connect_released(move |_, _, x, y| {
        if let Some((day, minute)) = g.at(x, y) {
            new_at(&w, start.add_days(day as i64), minute);
        }
    });
    grid.add_controller(tap);
    grid.set_margin_top(8);
    // The last hours stay clear of the floating tab bar.
    grid.set_margin_bottom(104);
    let sc = gtk::ScrolledWindow::builder().child(&grid).hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).build();
    col.append(&sc);
    let adj = sc.vadjustment();
    let top = s.top.get().unwrap_or(0.0);
    // Before the page has its height: it keeps a place it already has.
    adj.configure(top, 0.0, top + 100_000.0, 1.0, 1.0, 1.0);
    if middle {
        let s = s.clone();
        adj.connect_value_changed(move |a| s.top.set(Some(a.value())));
    }
    let root = adw::Clamp::builder().maximum_size(900).child(&col).hexpand(true).build();
    Page { root: root.upcast(), grid, adj }
}

/// A new event on [day] in the half hour of [minute].
fn new_at(win: &Window, day: Date, minute: i32) {
    let set = settings::load();
    let mut d = crate::ui::edit::new_draft(day);
    d.start = Zone::local().to_ms(day.at((minute / 60) as u32, if minute % 60 >= 30 { 30 } else { 0 }));
    d.end = d.start + set.default_duration as i64 * MINUTE_MS;
    crate::ui::edit::open_editor(win, None, 0, d);
}

/// One event: its colour at the side, on a tint of it. The name is read whole by a screen reader,
/// however little of it fits.
fn event_box(s: &Rc<State>, e: &Instance, day: Date, narrow: bool, height: i32) -> gtk::Button {
    let title = if e.title.trim().is_empty() { t("(No title)").to_string() } else { e.title.trim().to_string() };
    let times = crate::fmt::day_times(e.begin, e.end, e.all_day, day);
    // Whole lines only.
    let line = (if narrow { 12.0 } else { 20.0 } * scale()).ceil() as i32;
    let lines = ((height - if narrow { 2 } else { 6 }) / line).max(1);
    let with_time = !narrow && !e.all_day && lines >= 2;
    let shown = if with_time { (lines - 1).min(3) } else { lines.min(8) };
    let lines = if narrow { lines.min(12) } else { lines };
    let inside: gtk::Widget = if narrow {
        Name::new(&title, e.declined, line, lines).upcast()
    } else {
        let l = gtk::Label::builder().label(&title).xalign(0.0).wrap(lines > 1).wrap_mode(gtk::pango::WrapMode::WordChar).css_classes(["time-text"]).lines(shown).ellipsize(gtk::pango::EllipsizeMode::End).build();
        let attrs = gtk::pango::AttrList::new();
        attrs.insert(gtk::pango::AttrInt::new_insert_hyphens(false));
        if e.declined {
            attrs.insert(gtk::pango::AttrInt::new_strikethrough(true));
            l.add_css_class("declined");
        }
        l.set_attributes(Some(&attrs));
        let c = vbox(0);
        c.append(&l);
        if with_time {
            let more = [times.as_str(), e.location.trim()].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ");
            c.append(&gtk::Label::builder().label(&more).xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["mono", "dim-label", "time-when"]).build());
        }
        Clip::new(&c, lines * line).upcast()
    };
    let b = gtk::Button::builder().child(&inside).css_classes(["time-event", color_class(e.color).as_str()]).build();
    if narrow {
        b.add_css_class("narrow");
    }
    if e.declined {
        b.add_css_class("faded");
    }
    if e.all_day || !narrow {
        b.set_size_request(-1, if e.all_day { height } else { -1 });
    }
    b.update_property(&[gtk::accessible::Property::Label(&format!("{title}, {times}"))]);
    let (w, r, begin, end) = (s.win.clone(), e.r.clone(), e.begin, e.end);
    b.connect_clicked(move |_| w.push(&crate::ui::event::page(&w, r.clone(), begin, end)));
    b
}
