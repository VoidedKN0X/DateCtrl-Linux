// SPDX-License-Identifier: GPL-3.0-only
//! Adding and changing an event (EditScreen.kt, EditExtras.kt): title, all day or start and end
//! time in the event's own time zone, repeat (simple or custom), calendar, place, description and
//! up to five reminders. Warns when the end is before the start and when it overlaps other events.
//! A repeating event is changed for one occurrence or the whole series.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use crate::cal::event::{self, Draft, Event, EventRef};
use crate::cal::repeat::{Freq, Repeat, RepeatRule, MAX_COUNT, MAX_INTERVAL};
use crate::cal::store;
use crate::cal::time::{Date, LocalDT, Zone, HOUR_MS, MINUTE_MS};
use crate::data::settings;
use crate::i18n::{f, plural, t};
use crate::ui::number;
use crate::ui::event::{repeat_label, repeat_rule_label};
use crate::ui::rows::{color_dot, default_calendar, writable, CALENDAR_COLORS};
use crate::ui::widgets::*;
use crate::ui::window::Window;

/// The reminders the editor offers.
const REMINDER_CHOICES: [i32; 16] = [0, 5, 10, 15, 20, 30, 45, 60, 90, 120, 180, 1440, 2880, 4320, 10080, 20160];
const MAX_REMINDERS: usize = 5;
const MAX_GUESTS: usize = 100;
/// Four weeks: the longest reminder the editor sets.
const MAX_REMINDER_MINUTES: i32 = 4 * 7 * 1440;

struct Ed {
    win: Window,
    original: Option<Event>,
    begin: i64,
    initial: Draft,
    d: RefCell<Draft>,
    repeat: Cell<Repeat>,
    original_repeat: Repeat,
    custom: Cell<Option<RepeatRule>>,
    original_custom: Option<RepeatRule>,
    saving: Cell<bool>,
    when_box: gtk::Box,
    cal_box: gtk::Box,
    rem_box: gtk::Box,
    guest_box: gtk::Box,
    save_btn: gtk::Button,
    page: RefCell<Option<adw::NavigationPage>>,
}

fn ldt(ms: i64, z: &Zone) -> LocalDT {
    z.local_at(ms)
}

impl Ed {
    fn is_exception(&self) -> bool {
        self.original.as_ref().is_some_and(|o| !o.r.rid.is_empty())
    }
    fn occurrence(&self) -> bool {
        self.original.as_ref().is_some_and(|o| o.repeating() && o.r.rid.is_empty() && self.begin > 0)
    }
    fn valid(&self) -> bool {
        let d = self.d.borrow();
        if d.all_day { d.end_date >= d.start_date } else { d.end >= d.start }
    }
    fn changed(&self) -> bool {
        *self.d.borrow() != self.initial || self.repeat.get() != self.original_repeat || (self.repeat.get() == Repeat::Custom && self.custom.get() != self.original_custom)
    }
    fn start_day(&self, d: &Draft) -> Date {
        if d.all_day { d.start_date } else { ldt(d.start, &d.zone()).date }
    }
    /// The rule written for "Custom": the one built in the custom sheet, or the event's own one.
    fn custom_rule(&self, d: &Draft) -> Option<String> {
        let own = self.original.as_ref().and_then(|o| o.rrule.clone()).or_else(|| self.initial.rrule.clone());
        let Some(r) = self.custom.get() else { return own };
        let built = r.build(self.start_day(d), d.all_day, &d.zone());
        // Unchanged: keep the event's own text, so an unchanged repeat isn't rewritten.
        if let Some(own) = own {
            if Some(r) == self.original_custom && RepeatRule::parse(Some(&own), &d.zone()) == Some(r) && self.repeat.get() == self.original_repeat {
                return Some(own);
            }
        }
        Some(built)
    }
    /// [d] with the rule of [r] (keeping the event's own rule text when it means the same).
    fn with_rule(&self, d: &Draft, r: Repeat) -> Draft {
        let custom = self.custom_rule(d);
        let rule = r.rule(self.start_day(d), custom.as_deref());
        if let (Some(c), Some(rule)) = (custom.as_deref(), rule.as_deref()) {
            if Repeat::of(Some(c)) == r {
                let mut a = crate::cal::rrule::parts(rule);
                let mut b = crate::cal::rrule::parts(c);
                a.remove("WKST");
                b.remove("WKST");
                if a == b || (!b.contains_key("BYDAY") && !b.contains_key("BYMONTHDAY") && a.get("FREQ") == b.get("FREQ")) {
                    return Draft { rrule: Some(c.to_string()), ..d.clone() };
                }
            }
        }
        Draft { rrule: rule, ..d.clone() }
    }
}

// ---------- Starting points ----------

/// A new event on [day] with the default calendar, length and reminder (newDraft).
pub fn new_draft(day: Date) -> Draft {
    let s = settings::load();
    let z = Zone::local();
    let start = crate::cal::event::new_start(day, &z);
    Draft {
        cal: default_calendar(&s, &store::calendars()).map(|c| c.uid).unwrap_or_default(),
        title: String::new(),
        location: String::new(),
        description: String::new(),
        all_day: false,
        start,
        end: start + s.default_duration as i64 * MINUTE_MS,
        start_date: day,
        end_date: day,
        rrule: None,
        tz: z.id().to_string(),
        reminders: if s.default_reminder >= 0 { vec![s.default_reminder] } else { vec![] },
        guests: vec![],
        me: String::new(),
    }
}

/// The editor's starting point for an existing event (or one occurrence of it).
fn draft_of(e: &Event, begin: i64) -> Draft {
    let b = if begin > 0 && e.r.rid.is_empty() { begin } else { e.start };
    let en = b + e.length();
    let local = Zone::local();
    let zone = if e.all_day || matches!(e.zone, Zone::Custom(..)) { local.clone() } else { e.zone.clone() };
    let mut d = Draft {
        cal: e.r.cal.clone(),
        title: e.title.clone(),
        location: e.location.clone(),
        description: e.description.clone(),
        all_day: e.all_day,
        start: b,
        end: en,
        start_date: local.today(),
        end_date: local.today(),
        rrule: e.rrule.clone(),
        tz: zone.id().to_string(),
        reminders: e.reminders.clone(),
        guests: event::invited(e, &store::calendar(&e.r.cal).map(|c| c.email).unwrap_or_default()),
        me: String::new(),
    };
    if e.all_day {
        let first = Date::from_utc_ms(b);
        let last = Date::from_utc_ms(en).add_days(-1).max(first);
        let s = local.to_ms(first.at(9, 0));
        d.start_date = first;
        d.end_date = last;
        d.start = s;
        d.end = s + HOUR_MS;
    } else {
        d.start_date = zone.local_at(b).date;
        d.end_date = zone.local_at(en).date;
    }
    d
}

pub fn new_event(win: &Window, day: Date) {
    open_editor(win, None, 0, new_draft(day));
}

/// "Add to calendar" from another app or the command line, with what it filled in.
pub fn add_from(win: &Window, m: &BTreeMap<String, String>) {
    let z = Zone::local();
    let all_day = m.get("allDay").is_some();
    let parse = |k: &str| -> Option<LocalDT> {
        let v = m.get(k)?.trim().to_string();
        let (d, tm) = v.split_once(['T', ' ']).map(|(a, b)| (a.to_string(), Some(b.to_string()))).unwrap_or((v.clone(), None));
        let date = Date::parse_iso(&d)?;
        let (h, mi) = tm.and_then(|tm| {
            let mut p = tm.split(':');
            Some((p.next()?.parse::<u32>().ok()?, p.next().and_then(|x| x.parse::<u32>().ok()).unwrap_or(0)))
        }).unwrap_or((9, 0));
        Some(date.at(h.min(23), mi.min(59)))
    };
    let start = parse("start");
    let mut d = new_draft(start.map(|s| s.date).unwrap_or_else(|| z.today()));
    let s = settings::load();
    let take = |k: &str, n: usize| m.get(k).map(|v| v.chars().take(n).collect::<String>()).unwrap_or_default();
    d.title = take("title", 500);
    d.location = take("location", 500);
    d.description = take("description", 10_000);
    d.rrule = m.get("rrule").filter(|r| !r.trim().is_empty()).map(|r| r.trim().to_uppercase());
    if let Some(c) = m.get("calendar").filter(|c| writable().iter().any(|w| &w.uid == *c)) {
        d.cal = c.clone();
    }
    if let Some(st) = start {
        if all_day {
            d.all_day = true;
            d.start_date = st.date;
            d.end_date = parse("end").map(|e| e.date).filter(|e| *e >= st.date).unwrap_or(st.date);
        } else {
            d.start = z.to_ms(st);
            d.end = parse("end").map(|e| z.to_ms(e)).filter(|e| *e >= d.start).unwrap_or(d.start + s.default_duration as i64 * MINUTE_MS);
            d.start_date = st.date;
            d.end_date = z.local_at(d.end).date;
        }
    } else if all_day {
        d.all_day = true;
    }
    open_editor(win, None, 0, d);
}

pub fn edit_event(win: &Window, r: EventRef, begin: i64) {
    let Some(e) = store::event(&r) else {
        win.toast(t("This event doesn't exist any more"));
        return;
    };
    if !store::calendar(&r.cal).is_some_and(|c| c.writable) {
        win.toast(t("This event doesn't exist any more"));
        return;
    }
    let d = draft_of(&e, begin);
    open_editor(win, Some(e), begin, d);
}

// ---------- The form ----------

pub fn open_editor(win: &Window, original: Option<Event>, begin: i64, initial: Draft) {
    open_editor_rc(win, original, begin, initial);
}

fn open_editor_rc(win: &Window, original: Option<Event>, begin: i64, initial: Draft) -> Rc<Ed> {
    let zone = initial.zone();
    let original_repeat = Repeat::of(initial.rrule.as_deref());
    let original_custom = RepeatRule::parse(initial.rrule.as_deref(), &zone);
    let col = column();
    let title_entry = gtk::Entry::builder().text(&initial.title).placeholder_text(t("Title")).primary_icon_name("insert-text-symbolic").max_length(500).css_classes(["form-entry"]).build();
    crate::ui::hint::fits(&title_entry);
    let save_btn = gtk::Button::builder().icon_name("object-select-symbolic").tooltip_text(t("Save")).css_classes(["square-button", "accent"]).valign(gtk::Align::Center).build();
    let ed = Rc::new(Ed {
        win: win.clone(),
        original,
        begin,
        initial: initial.clone(),
        d: RefCell::new(initial.clone()),
        repeat: Cell::new(original_repeat),
        original_repeat,
        custom: Cell::new(original_custom),
        original_custom,
        saving: Cell::new(false),
        when_box: vbox(8),
        cal_box: vbox(8),
        rem_box: vbox(8),
        guest_box: vbox(8),
        save_btn: save_btn.clone(),
        page: RefCell::new(None),
    });
    col.append(&title_entry);
    col.append(&ed.when_box);
    col.append(&ed.cal_box);
    let loc = gtk::Entry::builder().text(&initial.location).placeholder_text(t("Location")).primary_icon_name("mark-location-symbolic").max_length(500).css_classes(["form-entry"]).build();
    crate::ui::hint::fits(&loc);
    col.append(&loc);
    let desc_view = gtk::TextView::builder().wrap_mode(gtk::WrapMode::WordChar).accepts_tab(false).css_classes(["form-text"]).build();
    desc_view.buffer().set_text(&initial.description);
    let desc_frame = gtk::Box::builder().css_classes(["field"]).build();
    let desc_hint = gtk::Label::builder().label(t("Description")).css_classes(["dim-label"]).xalign(0.0).visible(initial.description.is_empty()).can_target(false).build();
    let ov = gtk::Overlay::new();
    desc_view.set_size_request(-1, 88);
    desc_view.set_hexpand(true);
    crate::ui::widgets::follows_cursor(&desc_view);
    ov.set_child(Some(&desc_view));
    desc_hint.set_valign(gtk::Align::Start);
    desc_hint.set_margin_top(2);
    ov.add_overlay(&desc_hint);
    let di = icon("text-x-generic-symbolic", 16, &[]);
    di.set_valign(gtk::Align::Start);
    di.set_margin_top(4);
    di.set_margin_end(10);
    desc_frame.append(&di);
    desc_frame.append(&ov);
    col.append(&desc_frame);
    col.append(&ed.guest_box);
    col.append(&ed.rem_box);
    {
        let e = ed.clone();
        title_entry.connect_changed(move |x| {
            e.d.borrow_mut().title = x.text().to_string();
        });
        let e = ed.clone();
        loc.connect_changed(move |x| {
            e.d.borrow_mut().location = x.text().to_string();
        });
        let (e, hint) = (ed.clone(), desc_hint.clone());
        desc_view.buffer().connect_changed(move |b| {
            let text: String = b.text(&b.start_iter(), &b.end_iter(), false).chars().take(10_000).collect();
            hint.set_visible(text.is_empty());
            e.d.borrow_mut().description = text;
        });
        // The buffer isn't a widget, so release.rs leaves its handler, which holds the editor (and
        // its page): it goes when the editor is closed, or every editor opened stayed in memory.
        let b = desc_view.buffer();
        crate::ui::release::on_close(&desc_view, move || {
            // SAFETY: a live GObject; drops its handlers (and the closures they hold).
            unsafe { gtk::glib::gobject_ffi::g_signal_handlers_destroy(b.as_ptr() as *mut gtk::glib::gobject_ffi::GObject) };
        });
    }
    // Header: Cancel and Save, no back arrow (Android's close and check).
    let tv = adw::ToolbarView::new();
    let title = if ed.original.is_none() { t("New event") } else { t("Edit event") };
    let bar = BackBar::with_icon(title, "window-close-symbolic", t("Cancel"), Some(Box::new(|| {})));
    let close = bar.back.clone();
    bar.pack_end(&save_btn);
    tv.add_top_bar(&bar.hb);
    tv.set_content(Some(&scrolled(&col)));
    let page = adw::NavigationPage::builder().title(title).child(&tv).can_pop(false).build();
    ed.page.replace(Some(page.clone()));
    {
        let e = ed.clone();
        close.connect_clicked(move |_| close_editor(&e));
        let e = ed.clone();
        save_btn.connect_clicked(move |_| try_save(&e));
        // Escape closes too (asking first when something changed).
        let keys = gtk::EventControllerKey::new();
        let e = ed.clone();
        keys.connect_key_pressed(move |_, k, _, _| {
            if k == gtk::gdk::Key::Escape {
                close_editor(&e);
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        page.add_controller(keys);
    }
    render(&ed);
    win.push(&page);
    // For checking on a device: DATECTRL_AUTOSAVE=1 saves the editor after 3 seconds.
    if crate::test_env_os("DATECTRL_AUTOSAVE").is_some() {
        let e = ed.clone();
        glib::timeout_add_local_once(std::time::Duration::from_secs(3), move || save(&e, true));
    }
    if ed.original.is_none() && initial.title.is_empty() {
        title_entry.grab_focus();
    }
    ed
}

fn finish(ed: &Rc<Ed>) {
    if let Some(p) = ed.page.borrow().as_ref() {
        let nav = ed.win.nav();
        if nav.visible_page().as_ref() == Some(p) {
            p.set_can_pop(true);
            nav.pop();
        } else {
            nav.remove(p);
        }
    }
}

fn close_editor(ed: &Rc<Ed>) {
    if ed.changed() && !ed.saving.get() {
        let e = ed.clone();
        confirm(ed.win.widget(), t("Discard changes?"), t("What you changed in this event isn't saved."), t("Discard"), true, move || finish(&e));
    } else {
        finish(ed);
    }
}

fn set_draft(ed: &Rc<Ed>, f: impl FnOnce(&mut Draft)) {
    f(&mut ed.d.borrow_mut());
    render(ed);
}

fn render(ed: &Rc<Ed>) {
    let d = ed.d.borrow().clone();
    let valid = ed.valid();
    ed.save_btn.set_sensitive(valid && !ed.saving.get());
    // ---- When ----
    clear(&ed.when_box);
    let g = group(Some(t("When")), None);
    let e = ed.clone();
    g.add(&switch_row(t("All day"), None, Some("weather-clear-symbolic"), d.all_day, move |on| {
        let dur = settings::load().default_duration;
        let e2 = e.clone();
        glib::idle_add_local_once(move || set_draft(&e2, |d| toggle_all_day(d, on, dur)));
    }));
    let z = d.zone();
    if d.all_day {
        let e = ed.clone();
        g.add(&value_row(t("Starts"), &crate::fmt::date_medium(d.start_date), Some("preferences-system-time-symbolic"), true, move || pick_date(&e, true)));
        let e = ed.clone();
        let r = value_row(t("Ends"), &crate::fmt::date_medium(d.end_date), None, valid, move || pick_date(&e, false));
        under_starts(&r);
        g.add(&r);
    } else {
        g.add(&date_time_row(ed, t("Starts"), d.start, true, &z, true));
        g.add(&date_time_row(ed, t("Ends"), d.end, valid, &z, false));
        let here = Zone::local();
        let sub = (z.offset_at(d.start) != here.offset_at(d.start)).then(|| f("On this phone: {start} – {end}", &[("start", &crate::fmt::time(d.start, &here)), ("end", &crate::fmt::time(d.end, &here))]));
        let e = ed.clone();
        // (Under the title, like Repeat: next to it the city's name was cut off at large text.)
        let zone = zone_label(&z, d.start);
        let r = action_row(t("Time zone"), Some(&sub.map_or(zone.clone(), |s| format!("{zone}\n{s}"))), Some("web-browser-symbolic"), move || pick_zone(&e));
        r.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
        g.add(&r);
    }
    if !ed.is_exception() {
        let rule = ed.repeat.get().rule(ed.start_day(&d), ed.custom_rule(&d).as_deref());
        let e = ed.clone();
        g.add(&nav_row(t("Repeat"), Some(&repeat_label(rule.as_deref(), &z)), Some("media-playlist-repeat-symbolic"), move || pick_repeat(&e)));
    }
    ed.when_box.append(&g);
    if !valid {
        ed.when_box.append(&warning(t("The end is before the start"), "preferences-system-time-symbolic"));
    } else if !d.all_day && d.end > d.start {
        // Other events at the same time (not all-day ones, not declined ones, not this one).
        let own = ed.original.as_ref().map(|o| o.r.uid.clone());
        let clashes: Vec<_> = store::instances(d.start - 1, d.end + 1).into_iter().filter(|i| !i.all_day && !i.declined && Some(&i.r.uid) != own.as_ref() && i.begin < d.end && i.end > d.start).collect();
        if !clashes.is_empty() {
            let here = Zone::local();
            let mut list: Vec<String> = clashes.iter().take(3).map(|i| format!("{} · {}–{}", if i.title.trim().is_empty() { t("(No title)") } else { i.title.as_str() }, crate::fmt::time(i.begin, &here), crate::fmt::time(i.end, &here))).collect();
            if clashes.len() > 3 {
                list.push(plural((clashes.len() - 3) as i64, "and {n} more", "and {n} more", &[]));
            }
            ed.when_box.append(&warning(&f("At the same time as:\n{list}", &[("list", &list.join("\n"))]), "appointment-missed-symbolic"));
        }
    }
    // ---- Calendar ----
    clear(&ed.cal_box);
    let ws = writable();
    let cal = ws.iter().find(|c| c.uid == d.cal).cloned();
    let g = group(None, None);
    let can_pick = ed.original.is_none() && ws.len() > 1;
    let sub = cal.as_ref().map(|c| c.name.clone()).or_else(|| ws.is_empty().then(|| t("My calendar (made on this phone)").to_string()));
    let r = if can_pick {
        let e = ed.clone();
        action_row(t("Calendar"), sub.as_deref(), Some("datectrl-layers-symbolic"), move || pick_calendar(&e))
    } else {
        row(t("Calendar"), sub.as_deref(), Some("datectrl-layers-symbolic"))
    };
    if let Some(c) = &cal {
        r.add_suffix(&color_dot(c.color, 14));
    }
    if can_pick {
        r.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
    }
    g.add(&r);
    ed.cal_box.append(&g);
    // ---- Guests ----
    clear(&ed.guest_box);
    // Inviting needs a calendar with an address of its own (one from an account).
    if event::can_invite(ed.original.as_ref(), cal.as_ref().map(|c| c.email.as_str()).unwrap_or("")) {
        let g = group(Some(t("Guests")), Some(t("Your calendar's server sends the invitations, changes and cancellations, when it offers that.")));
        for a in &d.guests {
            let named = !a.name.trim().is_empty();
            let mut sub: Vec<&str> = vec![];
            if named {
                sub.push(&a.email);
            }
            sub.extend(crate::ui::event::status_text(a));
            let r = row(if named { &a.name } else { &a.email }, (!sub.is_empty()).then(|| sub.join(" · ")).as_deref(), Some("system-users-symbolic"));
            let x = gtk::Button::builder().icon_name("window-close-symbolic").tooltip_text(t("Remove guest")).css_classes(["flat"]).valign(gtk::Align::Center).build();
            let (e, who) = (ed.clone(), a.clone());
            x.connect_clicked(move |_| set_draft(&e, |d| d.guests.retain(|g| *g != who)));
            r.add_suffix(&x);
            g.add(&r);
        }
        if d.guests.len() < MAX_GUESTS {
            let e = ed.clone();
            let r = action_row(t("Add guest"), None, Some("list-add-symbolic"), move || add_guest(&e));
            r.add_css_class("accent-row");
            g.add(&r);
        }
        ed.guest_box.append(&g);
    } else if ed.original.is_none() && !d.guests.is_empty() {
        ed.guest_box.append(&warning(t("This calendar can't invite guests: the guest list isn't saved with the event."), "system-users-symbolic"));
    }
    // ---- Reminders ----
    clear(&ed.rem_box);
    let g = group(Some(t("Reminders")), None);
    let mut rem = d.reminders.clone();
    rem.sort();
    for m in rem {
        let r = row(&crate::fmt::reminder_text(m), None, Some("preferences-system-notifications-symbolic"));
        let x = gtk::Button::builder().icon_name("window-close-symbolic").tooltip_text(t("Remove reminder")).css_classes(["flat"]).valign(gtk::Align::Center).build();
        let e = ed.clone();
        x.connect_clicked(move |_| set_draft(&e, |d| d.reminders.retain(|r| *r != m)));
        r.add_suffix(&x);
        g.add(&r);
    }
    if d.reminders.len() < MAX_REMINDERS {
        let e = ed.clone();
        let r = action_row(t("Add reminder"), None, Some("list-add-symbolic"), move || add_reminder(&e));
        r.add_css_class("accent-row");
        g.add(&r);
    }
    ed.rem_box.append(&g);
}

fn warning(text: &str, icon_name: &str) -> gtk::Box {
    let b = hbox(10);
    b.add_css_class("warning-card");
    b.append(&icon(icon_name, 16, &["warning-icon"]));
    b.append(&label(text, &[]));
    b
}

fn value_row(title: &str, value: &str, icon_name: Option<&str>, ok: bool, on: impl Fn() + 'static) -> adw::ActionRow {
    let r = action_row(title, None, icon_name, on);
    if !ok {
        r.add_css_class("error-row");
    }
    r.add_suffix(&gtk::Label::builder().label(value).css_classes(["row-value"]).build());
    r
}

/// "Ends" has no icon of its own: an empty place there, so that it stands under "Starts".
fn under_starts(r: &adw::ActionRow) {
    let i = crate::ui::widgets::row_tile("preferences-system-time-symbolic");
    i.set_opacity(0.0);
    r.add_prefix(&i);
}

/// A start or end row: the date and the time, each tappable.
fn date_time_row(ed: &Rc<Ed>, title: &str, ms: i64, ok: bool, z: &Zone, start: bool) -> adw::ActionRow {
    let r = row(title, None, start.then_some("preferences-system-time-symbolic"));
    if !start {
        under_starts(&r);
    }
    if !ok {
        r.add_css_class("error-row");
    }
    let t0 = z.local_at(ms);
    let db = gtk::Button::builder().label(crate::fmt::date_medium(t0.date)).css_classes(["flat", "snug"]).valign(gtk::Align::Center).build();
    let tb = gtk::Button::builder().label(crate::fmt::hm(t0.hour(), t0.minute())).css_classes(["flat", "accent", "snug"]).valign(gtk::Align::Center).build();
    // (A long date gets a little smaller in large text, beside the longest title: "Beginn".)
    if let Some(l) = db.child().and_downcast::<gtk::Label>() {
        crate::ui::fit::number(&l, 234);
    }
    let e = ed.clone();
    db.connect_clicked(move |_| pick_date(&e, start));
    let e = ed.clone();
    tb.connect_clicked(move |_| pick_time(&e, start));
    // The time goes under the date when they don't fit beside the title (large text).
    let both = adw::WrapBox::builder().align(1.0).wrap_policy(adw::WrapPolicy::Minimum).valign(gtk::Align::Center).build();
    both.append(&db);
    both.append(&tb);
    r.add_suffix(&both);
    // (The title keeps its word whole: broken into "En-de", it left the date and the time beside each other.)
    whole_title(r.upcast_ref());
    r
}

/// The title of a row goes on a second line only between words.
fn whole_title(w: &gtk::Widget) {
    if let Some(l) = w.downcast_ref::<gtk::Label>().filter(|l| l.has_css_class("title")) {
        l.set_wrap_mode(gtk::pango::WrapMode::Word);
    }
    let mut c = w.first_child();
    while let Some(x) = c {
        whole_title(&x);
        c = x.next_sibling();
    }
}

/// "Brussels · UTC+1" for the moment [at].
pub fn zone_label(z: &Zone, at: i64) -> String {
    let city = z.id().rsplit('/').next().unwrap_or(z.id()).replace('_', " ");
    let o = z.offset_at(at);
    let off = if o == 0 {
        String::new()
    } else {
        let a = o.abs();
        if a % 3600 == 0 { format!("{}{:02}:00", if o < 0 { '-' } else { '+' }, a / 3600) } else { format!("{}{:02}:{:02}", if o < 0 { '-' } else { '+' }, a / 3600, a % 3600 / 60) }
    };
    format!("{city} · UTC{off}")
}

// ---------- Changing times ----------

fn toggle_all_day(d: &mut Draft, on: bool, default_minutes: i32) {
    if on == d.all_day {
        return;
    }
    let z = d.zone();
    if on {
        let first = ldt(d.start, &z).date;
        let last = ldt((d.end - 1).max(d.start), &z).date.max(first);
        d.all_day = true;
        d.start_date = first;
        d.end_date = last;
    } else {
        let s = z.to_ms(LocalDT { date: d.start_date, secs: ldt(d.start, &z).secs });
        let end_on_last = z.to_ms(LocalDT { date: d.end_date, secs: ldt(d.end, &z).secs });
        d.all_day = false;
        d.start = s;
        d.end = if end_on_last > s { end_on_last } else { s + default_minutes as i64 * MINUTE_MS };
    }
}

fn set_start_date(d: &mut Draft, day: Date) {
    let z = d.zone();
    let len = (d.end_date.days() - d.start_date.days()).max(0);
    let dur = (d.end - d.start).max(0);
    let s = z.to_ms(LocalDT { date: day, secs: ldt(d.start, &z).secs });
    d.start_date = day;
    d.end_date = day.add_days(len);
    d.start = s;
    d.end = s + dur;
}

fn set_end_date(d: &mut Draft, day: Date) {
    let z = d.zone();
    d.end_date = day;
    d.end = z.to_ms(LocalDT { date: day, secs: ldt(d.end, &z).secs });
}

fn set_start_time(d: &mut Draft, secs: u32) {
    let z = d.zone();
    let dur = (d.end - d.start).max(0);
    let s = z.to_ms(LocalDT { date: ldt(d.start, &z).date, secs });
    d.start = s;
    d.end = s + dur;
}

fn set_end_time(d: &mut Draft, secs: u32) {
    let z = d.zone();
    let ed = ldt(d.end, &z).date;
    let mut e = z.to_ms(LocalDT { date: ed, secs });
    // An earlier time on the start's day usually means the next day (a late-night event).
    let st = ldt(d.start, &z);
    if e < d.start && ed == st.date && secs < st.secs {
        e = z.to_ms(LocalDT { date: ed.add_days(1), secs });
    }
    d.end = e;
}

/// Another zone keeps the times on the clock: 14:00 stays 14:00, now in [z].
fn change_zone(d: &mut Draft, z: &Zone) {
    let old = d.zone();
    d.start = z.to_ms(old.local_at(d.start));
    d.end = z.to_ms(old.local_at(d.end));
    d.tz = z.id().to_string();
}

// ---------- Pickers ----------

/// A date picker (DateDialog): a month at a time in the phone's language, starting on the week
/// start from Settings.
pub fn date_dialog(parent: &impl IsA<gtk::Widget>, initial: Date, on: impl Fn(Date) + 'static) {
    let picked = Rc::new(Cell::new(initial));
    let shown = Rc::new(Cell::new(initial.first_of_month()));
    let title = gtk::Label::builder().hexpand(true).css_classes(["title-4"]).build();
    let prev = gtk::Button::builder().icon_name("go-previous-symbolic").tooltip_text(t("Previous month")).css_classes(["flat"]).build();
    let next = gtk::Button::builder().icon_name("go-next-symbolic").tooltip_text(t("Next month")).css_classes(["flat"]).build();
    let head = hbox(4);
    head.append(&prev);
    head.append(&title);
    head.append(&next);
    let grid = gtk::Grid::builder().row_homogeneous(true).column_homogeneous(true).build();
    let content = vbox(6);
    content.append(&head);
    content.append(&grid);
    let fill: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::default();
    let f: Rc<dyn Fn()> = {
        let (picked, shown, title, grid, fill2) = (picked.clone(), shown.clone(), title.clone(), grid.clone(), fill.clone());
        Rc::new(move || {
            while let Some(c) = grid.first_child() {
                grid.remove(&c);
            }
            let m = shown.get();
            title.set_label(&format!("{} {}", crate::fmt::month_name(m.m), m.y));
            let first_wd = settings::load().week_start.first_day();
            for i in 0..7u32 {
                let wd = (first_wd - 1 + i) % 7 + 1;
                let l = gtk::Label::builder().label(crate::fmt::day_narrow(wd)).css_classes(["weekday"]).build();
                if wd >= 6 {
                    l.add_css_class("dim-label");
                }
                grid.attach(&l, i as i32, 0, 1, 1);
            }
            let start = m.add_days(-((m.weekday() as i64 - first_wd as i64).rem_euclid(7)));
            let today = Zone::local().today();
            for k in 0..42 {
                let day = start.add_days(k);
                let b = gtk::Button::builder().label(day.d.to_string()).css_classes(["month-cell", "picker-cell"]).build();
                if day.first_of_month() != m {
                    b.add_css_class("out");
                }
                if day == today {
                    b.add_css_class("today");
                }
                if day == picked.get() {
                    b.add_css_class("selected");
                }
                let (p2, s2, f3) = (picked.clone(), shown.clone(), fill2.clone());
                b.connect_clicked(move |_| {
                    p2.set(day);
                    s2.set(day.first_of_month());
                    if let Some(f) = f3.borrow().clone() {
                        f();
                    }
                });
                grid.attach(&b, (k % 7) as i32, (k / 7 + 1) as i32, 1, 1);
            }
        })
    };
    fill.replace(Some(f.clone()));
    // The fill closure holds this cell and the cell the closure: emptied once the dialog is
    // closed (release.rs), or the dialog stayed in memory.
    let fc = fill.clone();
    crate::ui::release::on_close(&grid, move || drop(fc.take()));
    f();
    for (b, delta) in [(prev, -1i64), (next, 1)] {
        let (shown, f) = (shown.clone(), f.clone());
        b.connect_clicked(move |_| {
            shown.set(shown.get().add_months(delta));
            f();
        });
    }
    let d = adw::AlertDialog::new(None, None);
    d.set_extra_child(Some(&content));
    d.add_responses(&[("cancel", t("Cancel")), ("ok", t("OK"))]);
    d.set_response_appearance("ok", adw::ResponseAppearance::Suggested);
    d.set_default_response(Some("ok"));
    d.set_close_response("cancel");
    d.connect_response(None, move |_, r| {
        if r == "ok" {
            on(picked.get());
        }
    });
    d.present(Some(parent));
}

/// A time picker (TimeDialog): hours and minutes.
fn time_dialog(parent: &impl IsA<gtk::Widget>, h: u32, m: u32, on: impl Fn(u32) + 'static) {
    let (hour, hs) = number::clock(0.0, 23.0, h as f64);
    let (minute, ms) = number::clock(0.0, 59.0, m as f64);
    for s in [&hour, &minute] {
        s.add_css_class("time-spin");
        // (GTK's own field opens no keyboard when it is tapped.)
        crate::ui::passing::by(s);
    }
    let b = hbox(8);
    b.set_halign(gtk::Align::Center);
    b.append(&hour);
    b.append(&gtk::Label::builder().label(":").css_classes(["title-1"]).build());
    b.append(&minute);
    // The time as the phone writes it with a 12-hour clock, or why it can't be taken.
    let below = gtk::Label::builder().css_classes(["dim-label"]).wrap(true).justify(gtk::Justification::Center).build();
    let content = vbox(10);
    content.append(&b);
    content.append(&below);
    let d = adw::AlertDialog::new(None, None);
    d.set_extra_child(Some(&content));
    d.add_responses(&[("cancel", t("Cancel")), ("ok", t("OK"))]);
    d.set_response_appearance("ok", adw::ResponseAppearance::Suggested);
    d.set_default_response(Some("ok"));
    d.set_close_response("cancel");
    let upd = {
        let (hs, ms, d) = (hs.clone(), ms.clone(), d.downgrade());
        Rc::new(move || {
            let time = number::time(&hs, &ms);
            match &time {
                Ok((h, m)) => {
                    below.set_label(&if crate::fmt::use_24h() { String::new() } else { crate::fmt::hm(*h, *m) });
                    below.remove_css_class("error");
                }
                Err(typed) => {
                    below.set_label(&f("There is no time {time}.", &[("time", typed)]));
                    below.add_css_class("error");
                }
            }
            if let Some(d) = d.upgrade() {
                d.set_response_enabled("ok", time.is_ok());
            }
        })
    };
    upd();
    for s in [&hs, &ms] {
        let u = upd.clone();
        s.on_change(move || u());
    }
    d.connect_response(None, move |_, r| {
        if let ("ok", Ok((h, m))) = (r, number::time(&hs, &ms)) {
            on(h * 3600 + m * 60);
        }
    });
    d.present(Some(parent));
}

fn pick_date(ed: &Rc<Ed>, start: bool) {
    let d = ed.d.borrow().clone();
    let z = d.zone();
    let initial = if d.all_day { if start { d.start_date } else { d.end_date } } else { ldt(if start { d.start } else { d.end }, &z).date };
    let e = ed.clone();
    date_dialog(ed.win.widget(), initial, move |day| set_draft(&e, |d| if start { set_start_date(d, day) } else { set_end_date(d, day) }));
}

fn pick_time(ed: &Rc<Ed>, start: bool) {
    let d = ed.d.borrow().clone();
    let t0 = ldt(if start { d.start } else { d.end }, &d.zone());
    let e = ed.clone();
    time_dialog(ed.win.widget(), t0.hour(), t0.minute(), move |secs| set_draft(&e, |d| if start { set_start_time(d, secs) } else { set_end_time(d, secs) }));
}

fn pick_calendar(ed: &Rc<Ed>) {
    let ws = writable();
    let cur = ed.d.borrow().cal.clone();
    let e = ed.clone();
    choice_sheet(ed.win.widget(), t("Calendar"), ws.iter().map(|c| (c.uid.clone(), c.name.clone())).collect(), Some(cur), move |uid| set_draft(&e, |d| d.cal = uid));
}

fn pick_repeat(ed: &Rc<Ed>) {
    let d = ed.d.borrow().clone();
    let day = ed.start_day(&d);
    // None stands for "Custom…", which opens the custom repeat sheet.
    let mut options: Vec<(Option<Repeat>, String)> = vec![
        (Some(Repeat::Never), t("Doesn't repeat").to_string()),
        (Some(Repeat::Daily), t("Every day").to_string()),
        (Some(Repeat::Weekly), f("Every week on {day}", &[("day", &crate::fmt::day_short(day.weekday()))])),
        (Some(Repeat::Monthly), f("Every month on day {n}", &[("n", &day.d)])),
        (Some(Repeat::Yearly), t("Every year").to_string()),
    ];
    if ed.original_repeat == Repeat::Custom && ed.original_custom.is_none() {
        options.push((Some(Repeat::Custom), t("Keep the custom repeat").to_string()));
    }
    options.push((None, t("Custom…").to_string()));
    let selected = if ed.repeat.get() == Repeat::Custom && ed.custom.get().is_some() { None } else { Some(ed.repeat.get()) };
    let e = ed.clone();
    choice_sheet(ed.win.widget(), t("Repeat"), options, Some(selected), move |r| match r {
        None => {
            let initial = e.custom.get().unwrap_or_else(|| {
                RepeatRule::new(match e.repeat.get() {
                    Repeat::Daily => Freq::Daily,
                    Repeat::Monthly => Freq::Monthly,
                    Repeat::Yearly => Freq::Yearly,
                    _ => Freq::Weekly,
                })
            });
            let e2 = e.clone();
            repeat_sheet(&e.win, initial, day, move |r| {
                e2.custom.set(Some(r));
                e2.repeat.set(Repeat::Custom);
                render(&e2);
            });
        }
        Some(r) => {
            e.repeat.set(r);
            if r == Repeat::Custom {
                e.custom.set(None);
            }
            render(&e);
        }
    });
}

/// Toggle chips (Chips): one of [options] is on.
fn chips<T: Copy + PartialEq + 'static>(options: &[(T, &str)], selected: T, on: impl Fn(T) + 'static) -> gtk::FlowBox {
    let fb = gtk::FlowBox::builder().selection_mode(gtk::SelectionMode::None).column_spacing(8).row_spacing(8).homogeneous(false).max_children_per_line(4).build();
    let on = Rc::new(on);
    // (Weak: every button's own handler holds this list.)
    let buttons: Rc<RefCell<Vec<(T, glib::WeakRef<gtk::ToggleButton>)>>> = Rc::default();
    for (v, l) in options {
        let b = gtk::ToggleButton::builder().label(*l).active(*v == selected).css_classes(["chip"]).build();
        crate::ui::fit::button(b.upcast_ref());
        if let Some(l) = b.child().and_downcast::<gtk::Label>() {
            l.set_justify(gtk::Justification::Center);
        }
        let (v, on, bs) = (*v, on.clone(), buttons.clone());
        b.connect_clicked(move |b| {
            if !b.is_active() {
                b.set_active(true);
                return;
            }
            for (x, o) in bs.borrow().iter() {
                if let Some(o) = o.upgrade().filter(|_| *x != v) {
                    o.set_active(false);
                }
            }
            on(v);
        });
        buttons.borrow_mut().push((v, b.downgrade()));
        fb.append(&b);
    }
    fb
}

#[derive(Clone, Copy, PartialEq)]
enum EndKind {
    Never,
    Until,
    Count,
}

/// Builds a repeat: every N days, weeks, months or years, ending never, on a date or after a
/// number of times (RepeatSheet).
fn repeat_sheet(win: &Window, initial: RepeatRule, start: Date, done: impl Fn(RepeatRule) + 'static) {
    let freq = Rc::new(Cell::new(initial.freq));
    let end = Rc::new(Cell::new(if initial.until.is_some() { EndKind::Until } else if initial.count.is_some() { EndKind::Count } else { EndKind::Never }));
    let until = Rc::new(Cell::new(initial.until.unwrap_or(start.add_months(3))));
    let body = vbox(12);
    body.set_margin_start(16);
    body.set_margin_end(16);
    body.set_margin_bottom(16);
    body.append(&ctrl_label(t("Every")));
    let every = gtk::SpinButton::with_range(1.0, MAX_INTERVAL as f64, 1.0);
    let every_n = number::guard(&every, 1);
    crate::ui::passing::by(&every);
    every.set_value(initial.interval as f64);
    every.set_width_chars(3);
    every.set_valign(gtk::Align::Start);
    let r1 = hbox(10);
    r1.append(&every);
    let hint = label("", &["dim-label", "caption"]);
    let summary = label("", &[]);
    let until_btn = gtk::Button::builder().css_classes(["flat", "accent"]).halign(gtk::Align::Start).build();
    let times = gtk::SpinButton::with_range(1.0, MAX_COUNT as f64, 1.0);
    let times_n = number::guard(&times, 1);
    crate::ui::passing::by(&times);
    times.set_value(initial.count.unwrap_or(10) as f64);
    times.set_width_chars(4);
    let count_row = hbox(10);
    count_row.append(&times);
    count_row.append(&gtk::Label::new(Some(t("times"))));
    let ok_cell: Rc<RefCell<Option<RepeatRule>>> = Rc::default();
    let dlg = adw::Dialog::builder().title(t("Custom repeat")).content_width(crate::ui::widgets::sheet_width(win.widget())).build();
    let ok_btn = gtk::Button::builder().label(t("OK")).css_classes(["suggested-action", "pill"]).build();
    // The sheet is as tall as its content at the sheet's real width: a scrolled window asks for the
    // height its child has at its natural width (chips on one row), so on a phone, where the chips
    // wrap, the buttons were cut off at the bottom until you scrolled. What the wrapped rows really
    // take is only known once they are laid out, so the height follows the last row's place, two
    // frames after the sheet opens or its content changes.
    let buttons = button_row();
    // (The fields and buttons in the sheet hold this and `update`, so these hold the sheet and what is in it only weakly.)
    let fit = glib::clone!(
        #[weak]
        dlg,
        #[weak]
        body,
        #[weak]
        buttons,
        move || {
            let ticks = Cell::new(0u8);
            body.add_tick_callback(move |body, _| {
                ticks.set(ticks.get() + 1);
                if ticks.get() < 2 {
                    return gtk::glib::ControlFlow::Continue;
                }
                if let Some(b) = buttons.compute_bounds(body) {
                    let bar = body.ancestor(adw::ToolbarView::static_type()).and_downcast::<adw::ToolbarView>().map_or(48, |t| t.top_bar_height());
                    let h = (b.y() + b.height()).ceil() as i32 + 16 + bar;
                    if b.height() > 0.0 && dlg.content_height() != h {
                        dlg.set_content_height(h);
                    }
                }
                gtk::glib::ControlFlow::Break
            });
        }
    );
    let fit: Rc<dyn Fn()> = Rc::new(fit);
    let fit2 = fit.clone();
    let update: Rc<dyn Fn()> = {
        let (freq, end, until, every, times, hint, summary, until_btn, count_row, ok_cell, ok_btn) = (freq.clone(), end.clone(), until.clone(), every_n.clone(), times_n.clone(), hint.downgrade(), summary.downgrade(), until_btn.downgrade(), count_row.downgrade(), ok_cell.clone(), ok_btn.downgrade());
        Rc::new(move || {
            let (Some(hint), Some(summary), Some(until_btn), Some(count_row), Some(ok_btn)) = (hint.upgrade(), summary.upgrade(), until_btn.upgrade(), count_row.upgrade(), ok_btn.upgrade()) else { return };
            hint.set_label(&match freq.get() {
                Freq::Weekly => f("On {day}, the weekday it starts on", &[("day", &crate::fmt::day_full(start.weekday()))]),
                Freq::Monthly => f("On day {n} of the month, the day it starts on", &[("n", &start.d)]),
                _ => String::new(),
            });
            hint.set_visible(matches!(freq.get(), Freq::Weekly | Freq::Monthly));
            let n = every.number().unwrap_or(0.0) as u32;
            let count = times.number().map(|n| n as u32);
            let u = until.get();
            let untilok = u >= start;
            until_btn.set_label(&f("Last time on or before {date}", &[("date", &crate::fmt::date_medium(u))]));
            if untilok {
                until_btn.remove_css_class("error");
            } else {
                until_btn.add_css_class("error");
            }
            until_btn.set_visible(end.get() == EndKind::Until);
            count_row.set_visible(end.get() == EndKind::Count);
            let rule = match end.get() {
                _ if !(1..=MAX_INTERVAL).contains(&n) => None,
                EndKind::Until if untilok => Some(RepeatRule { freq: freq.get(), interval: n, until: Some(u), count: None }),
                EndKind::Count if count.is_some() => Some(RepeatRule { freq: freq.get(), interval: n, until: None, count }),
                EndKind::Never => Some(RepeatRule { freq: freq.get(), interval: n, until: None, count: None }),
                _ => None,
            };
            match &rule {
                Some(r) => {
                    summary.set_label(&repeat_rule_label(r));
                    summary.remove_css_class("error");
                }
                None => {
                    summary.set_label(t("Every 1 to 99, at most 999 times, and an end date that isn't before the start."));
                    summary.add_css_class("error");
                }
            }
            ok_btn.set_sensitive(rule.is_some());
            ok_cell.replace(rule);
            fit();
        })
    };
    {
        let (freq, u) = (freq.clone(), update.clone());
        r1.append(&chips(&[(Freq::Daily, t("days")), (Freq::Weekly, t("weeks")), (Freq::Monthly, t("months")), (Freq::Yearly, t("years"))], initial.freq, move |v| {
            freq.set(v);
            u();
        }));
    }
    body.append(&r1);
    body.append(&hint);
    body.append(&ctrl_label(t("Ends")));
    {
        let (end, u) = (end.clone(), update.clone());
        body.append(&chips(&[(EndKind::Never, t("Never")), (EndKind::Until, t("On a date")), (EndKind::Count, t("After a number of times"))], end.get(), move |v| {
            end.set(v);
            u();
        }));
    }
    body.append(&until_btn);
    body.append(&count_row);
    body.append(&summary);
    let cancel = gtk::Button::builder().label(t("Cancel")).css_classes(["pill"]).build();
    buttons.append(&cancel);
    buttons.append(&ok_btn);
    body.append(&buttons);
    {
        let u = update.clone();
        every_n.on_change(move || u());
        let u = update.clone();
        times_n.on_change(move || u());
        let (until, u, w) = (until.clone(), update.clone(), win.clone());
        until_btn.connect_clicked(move |_| {
            let (until2, u2) = (until.clone(), u.clone());
            date_dialog(w.widget(), until.get(), move |d| {
                until2.set(d);
                u2();
            });
        });
        let d2 = dlg.downgrade();
        cancel.connect_clicked(move |_| {
            if let Some(d) = d2.upgrade() {
                d.close();
            }
        });
        let (d2, ok_cell) = (dlg.downgrade(), ok_cell.clone());
        ok_btn.connect_clicked(move |_| {
            // (Not borrowed any more when the sheet closes: a field that loses its cursor then says its number again.)
            let rule = *ok_cell.borrow();
            if let (Some(r), Some(d)) = (rule, d2.upgrade()) {
                d.close();
                done(r);
            }
        });
    }
    update();
    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&adw::HeaderBar::new());
    tv.set_content(Some(&gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).propagate_natural_height(true).child(&body).build()));
    dlg.set_child(Some(&tv));
    body.connect_map(move |_| fit2());
    dlg.present(Some(win.widget()));
}

/// Every time zone the phone knows, searchable; the phone's own first (ZoneSheet).
fn pick_zone(ed: &Rc<Ed>) {
    let d = ed.d.borrow().clone();
    let cur = d.zone();
    let at = d.start;
    let here = Zone::local();
    let mut ids = crate::cal::time::all_zone_ids();
    ids.retain(|z| z != here.id());
    ids.insert(0, here.id().to_string());
    let dlg = adw::Dialog::builder().title(t("Time zone")).content_width(480).content_height(640).build();
    let search = gtk::SearchEntry::builder().placeholder_text(t("City or region")).margin_start(12).margin_end(12).margin_bottom(8).build();
    crate::ui::hint::fits(&search);
    let list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).css_classes(["boxed-list"]).margin_start(12).margin_end(12).margin_bottom(16).valign(gtk::Align::Start).build();
    let fill = {
        let (list, ids, ed, dlg, here_id, cur_id) = (list.clone(), Rc::new(ids), ed.clone(), dlg.clone(), here.id().to_string(), cur.id().to_string());
        move |q: &str| {
            while let Some(c) = list.first_child() {
                list.remove(&c);
            }
            let q = q.trim().to_lowercase();
            let mut n = 0;
            for id in ids.iter() {
                let Some(z) = Zone::named(id) else { continue };
                let lab = zone_label(&z, at);
                if !q.is_empty() && !id.to_lowercase().replace('_', " ").contains(&q) && !lab.to_lowercase().contains(&q) {
                    continue;
                }
                n += 1;
                if n > 120 {
                    break;
                }
                let sub = if *id == here_id { f("{zone} · this phone", &[("zone", id)]) } else { id.clone() };
                let r = adw::ActionRow::builder().title(glib::markup_escape_text(&lab)).subtitle(glib::markup_escape_text(&sub)).activatable(true).build();
                if *id == cur_id {
                    r.add_css_class("accent-row");
                    r.add_suffix(&gtk::Image::from_icon_name("object-select-symbolic"));
                }
                let (e, d2, z2) = (ed.clone(), dlg.clone(), z.clone());
                r.connect_activated(move |_| {
                    d2.close();
                    let z3 = z2.clone();
                    set_draft(&e, |d| change_zone(d, &z3));
                });
                list.append(&r);
            }
        }
    };
    let fill = Rc::new(fill);
    fill("");
    let f2 = fill.clone();
    search.connect_search_changed(move |s| f2(&s.text()));
    let body = vbox(0);
    body.append(&search);
    body.append(&gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).child(&list).build());
    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&adw::HeaderBar::new());
    tv.set_content(Some(&body));
    dlg.set_child(Some(&tv));
    dlg.present(Some(ed.win.widget()));
}

fn add_reminder(ed: &Rc<Ed>) {
    let have = ed.d.borrow().reminders.clone();
    let mut options: Vec<(i32, String)> = REMINDER_CHOICES.iter().filter(|m| !have.contains(m)).map(|m| (*m, crate::fmt::reminder_text(*m))).collect();
    options.push((-1, t("Custom reminder…").to_string()));
    let e = ed.clone();
    choice_sheet(ed.win.widget(), t("Add reminder"), options, None, move |m| {
        if m == -1 {
            let e2 = e.clone();
            custom_reminder(&e.win, move |m| set_draft(&e2, |d| if !d.reminders.contains(&m) { d.reminders.push(m) }));
        } else {
            set_draft(&e, |d| if !d.reminders.contains(&m) { d.reminders.push(m) });
        }
    });
}

/// A reminder of any number of minutes, hours, days or weeks before (up to four weeks).
fn custom_reminder(win: &Window, on: impl Fn(i32) + 'static) {
    let amount = gtk::SpinButton::with_range(0.0, 9999.0, 1.0);
    let number = number::guard(&amount, 1);
    crate::ui::passing::by(&amount);
    amount.set_value(1.0);
    let unit = Rc::new(Cell::new(60));
    let hint = label(t("before the event"), &["dim-label", "caption"]);
    let content = vbox(10);
    content.append(&amount);
    let d = adw::AlertDialog::new(Some(t("Custom reminder…")), None);
    let check: Rc<dyn Fn()> = {
        let (number, unit, hint, d) = (number.clone(), unit.clone(), hint.clone(), d.downgrade());
        Rc::new(move || {
            let m = number.number().unwrap_or(0.0) as i32 * unit.get();
            let ok = (1..=MAX_REMINDER_MINUTES).contains(&m);
            hint.set_label(if ok { t("before the event") } else { t("From 1 minute to 4 weeks before.") });
            if ok {
                hint.remove_css_class("error");
            } else {
                hint.add_css_class("error");
            }
            if let Some(d) = d.upgrade() {
                d.set_response_enabled("ok", ok);
            }
        })
    };
    {
        let (unit, c) = (unit.clone(), check.clone());
        content.append(&chips(&[(1, t("minutes")), (60, t("hours")), (1440, t("days")), (10080, t("weeks"))], 60, move |v| {
            unit.set(v);
            c();
        }));
    }
    content.append(&hint);
    let c = check.clone();
    number.on_change(move || c());
    d.set_extra_child(Some(&content));
    d.add_responses(&[("cancel", t("Cancel")), ("ok", t("OK"))]);
    d.set_response_appearance("ok", adw::ResponseAppearance::Suggested);
    d.set_default_response(Some("ok"));
    d.set_close_response("cancel");
    check();
    d.connect_response(None, move |_, r| {
        if r == "ok" {
            on(number.number().unwrap_or(0.0) as i32 * unit.get());
        }
    });
    d.present(Some(win.widget()));
}

/// Asks for one address; "Alice <alice@example.org>" keeps the name.
fn add_guest(ed: &Rc<Ed>) {
    let entry = gtk::Entry::builder().placeholder_text("alice@example.org").input_purpose(gtk::InputPurpose::Email).max_length(400).activates_default(true).css_classes(["form-entry"]).build();
    crate::ui::hint::fits(&entry);
    entry.update_property(&[gtk::accessible::Property::Label(t("E-mail address"))]);
    let hint = label("", &["dim-label", "caption"]);
    let content = vbox(10);
    content.append(&entry);
    content.append(&hint);
    let d = adw::AlertDialog::new(Some(t("Add guest")), None);
    d.set_extra_child(Some(&content));
    d.add_responses(&[("cancel", t("Cancel")), ("ok", t("Add"))]);
    d.set_response_appearance("ok", adw::ResponseAppearance::Suggested);
    d.set_default_response(Some("ok"));
    d.set_close_response("cancel");
    let check: Rc<dyn Fn()> = {
        let (e, entry, d, hint) = (ed.clone(), entry.clone(), d.clone(), hint.clone());
        Rc::new(move || {
            let new = event::guest_address(&entry.text());
            let dr = e.d.borrow();
            let own = store::calendar(&dr.cal).map(|c| c.email).unwrap_or_default();
            let there = new.as_ref().is_some_and(|n| n.email.eq_ignore_ascii_case(&own) || dr.guests.iter().any(|g| g.email.eq_ignore_ascii_case(&n.email)));
            hint.set_label(if there { t("Already on the guest list") } else { t("Their e-mail address") });
            d.set_response_enabled("ok", new.is_some() && !there);
        })
    };
    check();
    entry.connect_changed(move |_| check());
    let (e, en) = (ed.clone(), entry.clone());
    d.connect_response(None, move |_, r| {
        if let (true, Some(a)) = (r == "ok", event::guest_address(&en.text())) {
            set_draft(&e, |d| d.guests.push(a));
        }
    });
    d.present(Some(ed.win.widget()));
    entry.grab_focus();
}

// ---------- Saving ----------

/// Changing "all events" from one occurrence: the series moves by as much as that one moved.
fn series_draft(series: &Event, begin: i64, d: &Draft) -> Draft {
    if d.all_day != series.all_day {
        return d.clone();
    }
    let mut x = d.clone();
    if d.all_day {
        let inst_day = Date::from_utc_ms(begin);
        let first = Date::from_utc_ms(series.start);
        let shift = d.start_date.days() - inst_day.days();
        let len = d.end_date.days() - d.start_date.days();
        let s = first.add_days(shift);
        x.start_date = s;
        x.end_date = s.add_days(len);
    } else {
        let s = series.start + (d.start - begin);
        x.start = s;
        x.end = s + (d.end - d.start);
    }
    x
}

fn try_save(ed: &Rc<Ed>) {
    if !ed.valid() || ed.saving.get() {
        return;
    }
    // Changing the repeat only makes sense for the whole series.
    if ed.occurrence() && ed.repeat.get() == ed.original_repeat && (ed.repeat.get() != Repeat::Custom || ed.custom.get() == ed.original_custom) {
        let e = ed.clone();
        choice_sheet(ed.win.widget(), t("Change a repeating event"), vec![(false, t("Only this event").to_string()), (true, t("All events in the series").to_string())], None, move |all| save(&e, all));
    } else {
        save(ed, true);
    }
}

fn save(ed: &Rc<Ed>, all: bool) {
    if ed.saving.replace(true) {
        return;
    }
    ed.save_btn.set_sensitive(false);
    let e = ed.clone();
    glib::MainContext::default().spawn_local(async move {
        let mut d = e.d.borrow().clone();
        d.title = d.title.trim().to_string();
        d.location = d.location.trim().to_string();
        d.description = d.description.trim().to_string();
        if e.original.is_none() && !writable().iter().any(|c| c.uid == d.cal) {
            let made = match writable().first() {
                Some(c) => Some(c.uid.clone()),
                None => store::create_local(t("My calendar"), CALENDAR_COLORS[0]).await,
            };
            match made {
                Some(uid) => d.cal = uid,
                None => {
                    e.saving.set(false);
                    e.save_btn.set_sensitive(true);
                    e.win.toast(t("Couldn't save it"));
                    return;
                }
            }
        }
        // (Picked another calendar meanwhile: it invites from that one's address, or not at all.)
        d.me = store::calendar(&d.cal).map(|c| c.email).unwrap_or_default();
        let ok = match &e.original {
            None => crate::cal::ops::insert(&e.with_rule(&d, e.repeat.get())).await.is_some(),
            Some(o) if e.occurrence() && !all => crate::cal::ops::update_occurrence(o, e.begin, &Draft { rrule: None, ..d.clone() }).await,
            Some(o) if e.occurrence() => {
                let sd = series_draft(o, e.begin, &d);
                crate::cal::ops::update(o, &e.with_rule(&sd, e.repeat.get())).await
            }
            Some(o) => {
                let r = if e.is_exception() { Repeat::Never } else { e.repeat.get() };
                crate::cal::ops::update(o, &e.with_rule(&d, r)).await
            }
        };
        e.saving.set(false);
        if ok {
            crate::reminders::invalidate();
            finish(&e);
        } else {
            e.save_btn.set_sensitive(true);
            e.win.toast(t("Couldn't save it"));
        }
    });
}

/// For checking the editor's sheets on a device (DATECTRL_PAGE=editor:<what>): a new event with
/// the repeat, custom repeat, time zone, reminder, custom reminder, date or time picker open.
pub fn test_dialog(win: &Window, what: &str) {
    let ed = open_editor_rc(win, None, 0, new_draft(Zone::local().today()));
    let e = ed.clone();
    let what = what.to_string();
    glib::timeout_add_local_once(std::time::Duration::from_millis(500), move || match what.as_str() {
        "repeat" => pick_repeat(&e),
        "custom" => {
            let day = e.start_day(&e.d.borrow());
            repeat_sheet(&e.win, RepeatRule::new(Freq::Weekly), day, |_| {});
        }
        "zone" => pick_zone(&e),
        "reminder" => add_reminder(&e),
        "customreminder" => custom_reminder(&e.win, |_| {}),
        "date" => pick_date(&e, true),
        "time" => pick_time(&e, true),
        _ => {}
    });
}
