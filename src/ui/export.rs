// SPDX-License-Identifier: GPL-3.0-only
//! Export events (ExportScreen.kt): a whole calendar, or the part of it in a date range, as an
//! .ics file where you choose. A repeating event with an occurrence in the range is saved with all
//! its occurrences. Also the saving behind "Share event".

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gtk::gio;

use crate::cal::event::{self, Event};
use crate::cal::icsfile::IcsEvent;
use crate::cal::store;
use crate::cal::time::Zone;
use crate::i18n::{plural, t};
use crate::ui::rows::calendar_label;
use crate::ui::widgets::*;
use crate::ui::window::Window;

/// A safe file name from a calendar or event title: "Work.ics".
pub fn file_name(name: &str) -> String {
    let s: String = name.chars().filter(|c| c.is_alphanumeric() || " ._-".contains(*c)).collect();
    let s = s.trim();
    let s: String = if s.is_empty() { "calendar".to_string() } else { s.chars().take(60).collect() };
    format!("{s}.ics")
}

fn to_ics(e: &Event) -> IcsEvent {
    let tz = if e.all_day { "UTC".to_string() } else if matches!(e.zone, Zone::Custom(..)) { Zone::local().id().to_string() } else { e.zone.id().to_string() };
    IcsEvent {
        uid: e.r.uid.clone(),
        title: e.title.clone(),
        location: e.location.clone(),
        description: e.description.clone(),
        all_day: e.all_day,
        start: e.start,
        end: e.end,
        tz,
        rrule: e.rrule.clone(),
        exdates: e.exdates.clone(),
        reminders: e.reminders.clone(),
        recurrence_id: e.rid_ms,
        overrides: vec![],
    }
}

/// The events of a calendar as file events: each series with its changed occurrences; only
/// those with an occurrence in [range]; only [uid] when given.
pub fn ics_events(cal: &str, range: Option<(i64, i64)>, uid: Option<&str>) -> Vec<IcsEvent> {
    let evs = store::events_of(cal);
    let Some(info) = store::calendar(cal) else { return vec![] };
    let mut out = vec![];
    for m in evs.iter().filter(|e| e.r.rid.is_empty() && uid.is_none_or(|u| u == e.r.uid)) {
        let group: Vec<Event> = evs.iter().filter(|e| e.r.uid == m.r.uid).cloned().collect();
        if let Some((from, to)) = range {
            let mut inst = vec![];
            event::instances(&group, &info, from, to, &mut inst);
            if !inst.iter().any(|i| i.begin < to && i.end > from) {
                continue;
            }
        }
        let mut x = to_ics(m);
        for o in group.iter().filter(|e| !e.r.rid.is_empty()) {
            if o.cancelled {
                if let Some(r) = o.rid_ms {
                    x.exdates.push(r);
                }
            } else {
                x.overrides.push(to_ics(o));
            }
        }
        out.push(x);
    }
    // Changed occurrences without their series go on their own.
    for o in evs.iter().filter(|e| !e.r.rid.is_empty() && !e.cancelled && uid.is_none_or(|u| u == e.r.uid)) {
        if !evs.iter().any(|m| m.r.rid.is_empty() && m.r.uid == o.r.uid) && range.is_none_or(|(f, t)| o.start < t && o.end > f) {
            out.push(IcsEvent { recurrence_id: None, uid: format!("{}-{}", o.r.uid, o.rid_ms.unwrap_or(0)), ..to_ics(o) });
        }
    }
    out.sort_by_key(|e| e.start);
    out
}

/// Asks where to save [text] and writes it there; [done] gets whether it worked.
pub fn save_text(win: &Window, title: &str, name: &str, text: String, done: impl Fn(&Window, bool) + 'static) {
    crate::data::lock::expect_return();
    let filter = gtk::FileFilter::new();
    filter.set_name(Some(t("Calendar files (.ics)")));
    filter.add_suffix("ics");
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    let dlg = gtk::FileDialog::builder().title(title).modal(true).initial_name(name).filters(&filters).build();
    let w = win.clone();
    dlg.save(Some(win.widget()), gio::Cancellable::NONE, move |r| {
        let Ok(file) = r else { return };
        let ok = file.replace_contents(text.as_bytes(), None, false, gio::FileCreateFlags::PRIVATE | gio::FileCreateFlags::REPLACE_DESTINATION, gio::Cancellable::NONE).is_ok();
        done(&w, ok);
    });
}

pub fn page(win: &Window, initial: Option<String>) -> adw::NavigationPage {
    let cals = store::calendars();
    let today = Zone::local().today();
    let cal = Rc::new(RefCell::new(initial.filter(|u| cals.iter().any(|c| &c.uid == u)).or_else(|| cals.iter().find(|c| c.visible).or(cals.first()).map(|c| c.uid.clone())).unwrap_or_default()));
    let ranged = Rc::new(Cell::new(false));
    let from = Rc::new(Cell::new(today));
    let to = Rc::new(Cell::new(today.add_months(3)));
    let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let page = sub_page(t("Export events"), "export", &holder, vec![]);
    let render: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::default();
    let r: Rc<dyn Fn()> = {
        let (w, holder, cal, ranged, from, to, render2) = (win.clone(), holder.clone(), cal.clone(), ranged.clone(), from.clone(), to.clone(), render.clone());
        Rc::new(move || {
            clear(&holder);
            let col = column();
            let g = group(None, Some(t("Saves an iCalendar (.ics) file that other calendar apps can import. A repeating event with an occurrence in the range is saved with all its occurrences.")));
            let cals = store::calendars();
            let cur = cals.iter().find(|c| *c.uid == *cal.borrow()).cloned();
            {
                let (w2, cal2, rr) = (w.clone(), cal.clone(), render2.clone());
                let opts: Vec<(String, String)> = cals.iter().map(|c| (c.uid.clone(), calendar_label(c))).collect();
                let sel = cal.borrow().clone();
                g.add(&nav_row(t("Calendar"), cur.as_ref().map(calendar_label).as_deref(), Some("datectrl-layers-symbolic"), move || {
                    let (cal3, rr2) = (cal2.clone(), rr.clone());
                    choice_sheet(w2.widget(), t("Calendar"), opts.clone(), Some(sel.clone()), move |u| {
                        cal3.replace(u);
                        if let Some(f) = rr2.borrow().clone() {
                            f();
                        }
                    });
                }));
            }
            {
                let (w2, ranged2, rr) = (w.clone(), ranged.clone(), render2.clone());
                let cur_v = ranged.get();
                g.add(&nav_row(t("Events"), Some(if cur_v { t("Only a date range") } else { t("The whole calendar") }), Some("x-office-calendar-symbolic"), move || {
                    let (r3, rr2) = (ranged2.clone(), rr.clone());
                    choice_sheet(w2.widget(), t("Events"), vec![(false, t("The whole calendar").to_string()), (true, t("Only a date range").to_string())], Some(cur_v), move |v| {
                        r3.set(v);
                        if let Some(f) = rr2.borrow().clone() {
                            f();
                        }
                    });
                }));
            }
            if ranged.get() {
                for (title, cell) in [(t("From"), from.clone()), (t("Until"), to.clone())] {
                    let (w2, rr, c2) = (w.clone(), render2.clone(), cell.clone());
                    g.add(&nav_row(title, Some(&crate::fmt::date_medium(cell.get())), Some("appointment-new-symbolic"), move || {
                        let (c3, rr2) = (c2.clone(), rr.clone());
                        crate::ui::edit::date_dialog(w2.widget(), c2.get(), move |d| {
                            c3.set(d);
                            if let Some(f) = rr2.borrow().clone() {
                                f();
                            }
                        });
                    }));
                }
            }
            col.append(&g);
            let valid = !ranged.get() || to.get() >= from.get();
            if !valid {
                col.append(&label(t("The end is before the start"), &["error", "caption"]));
            }
            let (w2, cal2, ranged2, from2, to2, holder2) = (w.clone(), cal.clone(), ranged.clone(), from.clone(), to.clone(), holder.clone());
            let btn = wide_button("document-save-symbolic", t("Export"), true, move || {
                let uid = cal2.borrow().clone();
                let Some(c) = store::calendar(&uid) else { return };
                let z = Zone::local();
                let range = ranged2.get().then(|| (z.to_ms(from2.get().start()), z.to_ms(to2.get().add_days(1).start())));
                let events = ics_events(&uid, range, None);
                if events.is_empty() {
                    w2.toast(t("No events to export"));
                    return;
                }
                let n = events.len() as i64;
                let text = crate::cal::icsfile::write(&events);
                let holder3 = holder2.clone();
                save_text(&w2, t("Export events"), &file_name(&c.name), text, move |w, ok| {
                    if !ok {
                        w.toast(t("Couldn't save the file"));
                        return;
                    }
                    clear(&holder3);
                    let w3 = w.clone();
                    holder3.append(&message_view("object-select-symbolic", &plural(n, "{n} event exported", "{n} events exported", &[]), Some(t("The file is where you saved it. It holds your events as they are, so keep it somewhere private.")), Some((t("Done"), Box::new(move || w3.pop())))));
                });
            });
            btn.set_sensitive(cur.is_some() && valid);
            col.append(&btn);
            holder.append(&scrolled(&col));
        })
    };
    render.replace(Some(r.clone()));
    // The render closure holds this cell and the cell the closure: emptied once the screen is
    // closed (release.rs), or the screen stayed in memory.
    let rc = render.clone();
    crate::ui::release::on_close(&holder, move || drop(rc.take()));
    r();
    page
}
