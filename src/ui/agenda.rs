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

thread_local! {
    /// The Today ring on screen now.
    static RING: glib::WeakRef<gtk::DrawingArea> = glib::WeakRef::new();
}

struct State {
    win: Window,
    months: Cell<i64>,
    query: RefCell<String>,
    body: gtk::Box,
    pending: RefCell<Option<glib::SourceId>>,
}

/// Today inside one glowing ring that fills as the day goes by (PulseRingHero / CtrlHeroRing): 236 by
/// 236 with an 18 wide stroke, a sweep from the accent to a lighter tint and back over a soft glow,
/// filling up over 0.9 s; the day big inside with "Today" under it, today's events under the ring.
fn ring_hero(value: &str, label_text: &str, fraction: f64, line: &str) -> gtk::Widget {
    const SIZE: i32 = 236;
    const STROKE: f64 = 18.0;
    let area = gtk::DrawingArea::builder().content_width(SIZE).content_height(SIZE).halign(gtk::Align::Center).build();
    let shown = Rc::new(Cell::new(0.0f64));
    let target = fraction.clamp(0.0, 1.0);
    let sh = shown.clone();
    area.set_draw_func(move |_, cr, w, h| {
        let pal = crate::theme::palette();
        let size = w.min(h) as f64;
        let (cx, cy) = (w as f64 / 2.0, h as f64 / 2.0);
        let r = size / 2.0 - (STROKE / 2.0 + 8.0);
        let set = |c: crate::theme::Rgb, a: f64| cr.set_source_rgba(c.0 as f64, c.1 as f64, c.2 as f64, a);
        set(pal.ring_track, 1.0);
        cr.set_line_width(STROKE);
        cr.arc(cx, cy, r, 0.0, std::f64::consts::TAU);
        let _ = cr.stroke();
        let sweep = sh.get() * std::f64::consts::TAU;
        if sweep <= 0.0 {
            return;
        }
        let start = -std::f64::consts::FRAC_PI_2;
        // Drawn in short pieces so the colour runs along the ring: accent, lighter halfway round, accent.
        let light = pal.accent.lerp(crate::theme::Rgb(1.0, 1.0, 1.0), 0.45);
        cr.set_line_width(STROKE);
        let n = ((sweep / std::f64::consts::TAU) * 120.0).ceil().max(1.0) as usize;
        for i in 0..n {
            let a0 = start + sweep * i as f64 / n as f64;
            let a1 = start + sweep * (i + 1) as f64 / n as f64;
            let pos = ((a0 + a1) / 2.0 - start) / std::f64::consts::TAU;
            let f = 1.0 - (pos * 2.0 - 1.0).abs();
            set(pal.accent.lerp(light, f as f32), 1.0);
            cr.set_line_cap(if i > 0 && i + 1 < n { gtk::cairo::LineCap::Butt } else { gtk::cairo::LineCap::Round });
            cr.arc(cx, cy, r, a0, a1 + 0.002);
            let _ = cr.stroke();
        }
    });
    // The glow: a copy of the lit part at 55% (35% in light) under the ring, blurred 14 like Compose's
    // Modifier.blur(14.dp) (glow.rs).
    let sg = shown.clone();
    let glow = crate::ui::glow::Glow::new(&crate::ui::flat::Flat::new(&area), 14.0, move |cr, w, h| {
        let sweep = sg.get() * std::f64::consts::TAU;
        if sweep <= 0.0 {
            return;
        }
        let pal = crate::theme::palette();
        let (cx, cy) = (w as f64 / 2.0, h as f64 / 2.0);
        let r = w.min(h) as f64 / 2.0 - (STROKE / 2.0 + 8.0);
        let start = -std::f64::consts::FRAC_PI_2;
        let light = pal.accent.lerp(crate::theme::Rgb(1.0, 1.0, 1.0), 0.45);
        let alpha = if pal.dark { 0.55 } else { 0.35 };
        cr.set_line_width(STROKE);
        let n = ((sweep / std::f64::consts::TAU) * 120.0).ceil().max(1.0) as usize;
        for i in 0..n {
            let a0 = start + sweep * i as f64 / n as f64;
            let a1 = start + sweep * (i + 1) as f64 / n as f64;
            let f = 1.0 - (((a0 + a1) / 2.0 - start) / std::f64::consts::TAU * 2.0 - 1.0).abs();
            let c = pal.accent.lerp(light, f as f32);
            cr.set_source_rgba(c.0 as f64, c.1 as f64, c.2 as f64, alpha);
            cr.set_line_cap(if i > 0 && i + 1 < n { gtk::cairo::LineCap::Butt } else { gtk::cairo::LineCap::Round });
            cr.arc(cx, cy, r, a0, a1 + 0.002);
            let _ = cr.stroke();
        }
    });
    // Redrawn in the new colours when the palette changes (light or dark, the phone's accent).
    RING.with(|r| r.set(Some(&area)));
    // Fills up (900 ms) once it's on screen: a tick callback added to a hidden ring would keep the
    // frame clock running without ever being called.
    let started = std::rc::Rc::new(std::cell::Cell::new(false));
    area.connect_map(move |a| {
        if started.replace(true) {
            return;
        }
        let (a2, shown) = (a.clone(), shown.clone());
        let begin = std::time::Instant::now();
        a.add_tick_callback(move |_, _| {
            let p = (begin.elapsed().as_secs_f64() / 0.9).min(1.0);
            let eased = 1.0 - (1.0 - p).powi(3);
            shown.set(target * eased);
            a2.queue_draw();
            if p >= 1.0 { glib::ControlFlow::Break } else { glib::ControlFlow::Continue }
        });
    });
    let o = gtk::Overlay::new();
    o.set_child(Some(&glow));
    let inner = vbox(0);
    inner.set_halign(gtk::Align::Center);
    inner.set_valign(gtk::Align::Center);
    inner.set_margin_start(36);
    inner.set_margin_end(36);
    // The number shrinks to fit inside the ring when it's long (autoSize 56 down to 26).
    let num = gtk::Label::builder().label(value).css_classes(["ring-number"]).build();
    let mut px = 56;
    while px > 26 {
        let layout = num.create_pango_layout(Some(value));
        let mut fd = layout.context().font_description().unwrap_or_default();
        fd.set_absolute_size(px as f64 * gtk::pango::SCALE as f64);
        fd.set_weight(gtk::pango::Weight::Semibold);
        layout.set_font_description(Some(&fd));
        if layout.pixel_size().0 <= SIZE - 2 * 36 - 8 {
            break;
        }
        px -= 2;
    }
    let attrs = gtk::pango::AttrList::new();
    attrs.insert(gtk::pango::AttrSize::new_size_absolute(px * gtk::pango::SCALE));
    num.set_attributes(Some(&attrs));
    inner.append(&num);
    inner.append(&gtk::Label::builder().label(label_text).css_classes(["ring-label"]).justify(gtk::Justification::Center).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).build());
    o.add_overlay(&inner);
    let b = vbox(0);
    b.add_css_class("ring-hero");
    b.append(&o);
    let l = gtk::Label::builder().label(line).css_classes(["hero-line"]).justify(gtk::Justification::Center).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).build();
    b.append(&l);
    b.upcast()
}

pub fn view(win: &Window) -> gtk::Widget {
    let col = column();
    let quick_b = square_button("datectrl-bolt-symbolic", t("Quick add"), || {});
    let add_b = square_button("list-add-symbolic", t("New event"), || {});
    let (title_row, _, _) = crate::ui::home::tab_title(t("Agenda"), None, &[quick_b.clone(), add_b.clone()]);
    // (With the keyboard open on a phone on its side the search field stands at the top.)
    crate::ui::room::only_with(win.widget(), &title_row);
    col.append(&title_row);
    let search = gtk::SearchEntry::builder().placeholder_text(t("Search events")).css_classes(["search-field"]).build();
    crate::ui::hint::fits(&search);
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
    if let Ok(q) = crate::test_env("DATECTRL_SEARCH") {
        search.set_text(&q);
    }
    fill(&st);
    let s = st.clone();
    let again = crate::ui::widgets::gently(Rc::new(move || fill(&s)));
    for e in [Event::Data, Event::Settings] {
        let again = again.clone();
        events::on(e, &col, move || again());
    }
    crate::theme::on_change(|| {
        if let Some(a) = RING.with(|r| r.upgrade()) {
            a.queue_draw();
        }
    });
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
        s.body.append(&message_inline(t("No upcoming events"), Some(&f("Nothing in the next {n} months in the calendars you show.", &[("n", &months)])), (t("New event"), Box::new(move || crate::ui::edit::new_event(&w, Zone::local().today())))));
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
