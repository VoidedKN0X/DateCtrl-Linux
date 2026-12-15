// SPDX-License-Identifier: GPL-3.0-only
//! Import events (ImportScreen.kt): the events in an .ics file (picked, or opened from another
//! app) into a calendar you pick, after seeing what's in it. Events already in that calendar
//! (same event and start) are skipped; nothing in your calendars is changed or deleted.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use crate::cal::icsfile::{self, Existing, IcsEvent, ParseResult};
use crate::cal::ics::{limits, ParseError};
use crate::cal::store;
use crate::data::settings;
use crate::i18n::{f, plural, t};
use crate::ui::rows::{calendar_label, default_calendar, spinner, writable};
use crate::ui::widgets::*;
use crate::ui::window::Window;

/// How many events are listed before "and N more".
const PREVIEW: usize = 50;

enum Loaded {
    Failed(&'static str),
    Ready(ParseResult),
}

fn read(path: &PathBuf) -> Loaded {
    let Ok(md) = std::fs::metadata(path) else { return Loaded::Failed(t("The file couldn't be opened. It may have been moved or deleted.")) };
    if md.len() as usize > limits::MAX_BYTES {
        return Loaded::Failed(t("The file is larger than 8 MB. Split it into smaller files and import them one at a time."));
    }
    let Ok(bytes) = std::fs::read(path) else { return Loaded::Failed(t("The file couldn't be opened. It may have been moved or deleted.")) };
    let text = String::from_utf8_lossy(&bytes);
    match icsfile::parse(&text) {
        Ok(r) => Loaded::Ready(r),
        Err(ParseError::TooBig) => Loaded::Failed(t("The file is larger than 8 MB. Split it into smaller files and import them one at a time.")),
        Err(ParseError::NotICalendar) => Loaded::Failed(t("This isn't an iCalendar (.ics) file.")),
    }
}

fn existing(cal: &str) -> Existing {
    Existing::of(store::events_of(cal).iter().map(|e| (Some(e.r.uid.clone()), e.start, e.title.clone())).collect::<Vec<_>>().into_iter())
}

pub fn page(win: &Window, path: PathBuf) -> adw::NavigationPage {
    let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
    holder.append(&spinner());
    let page = sub_page(t("Import events"), "import", &holder, vec![]);
    let w = win.clone();
    let h = holder.clone();
    crate::rt::spawn(
        move || {
            let r = read(&path);
            match r {
                Loaded::Failed(m) => Err(m),
                Loaded::Ready(r) => Ok(r),
            }
        },
        move |r| {
            clear(&h);
            match r {
                Err(m) => {
                    h.append(&message_view("dialog-error-symbolic", t("Couldn't read this file"), Some(m), None));
                }
                Ok(r) if r.events.is_empty() => {
                    h.append(&message_view("appointment-missed-symbolic", t("No events in this file"), Some(t("The file has no events DateCtrl can add (tasks and other entries are left out).")), None));
                }
                Ok(r) => ready(&w, &h, Rc::new(r)),
            }
        },
    );
    page
}

fn ready(win: &Window, holder: &gtk::Box, r: Rc<ParseResult>) {
    let s = settings::load();
    let target = Rc::new(RefCell::new(default_calendar(&s, &store::calendars()).map(|c| c.uid).unwrap_or_default()));
    let importing = Rc::new(Cell::new(false));
    let render: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::default();
    let f: Rc<dyn Fn()> = {
        let (w, holder, r, target, importing, render2) = (win.clone(), holder.clone(), r.clone(), target.clone(), importing.clone(), render.clone());
        Rc::new(move || {
            if importing.get() {
                return;
            }
            clear(&holder);
            let col = column();
            let ws = writable();
            if !ws.iter().any(|c| *c.uid == *target.borrow()) {
                target.replace(ws.first().map(|c| c.uid.clone()).unwrap_or_default());
            }
            let ex = existing(&target.borrow());
            let events = &r.events;
            let duplicates = events.iter().filter(|e| ex.contains(e)).count();
            let to_add = events.len() - duplicates;
            let mut notes = vec![t("Events already in the calendar (same event and start) are skipped. Nothing in your calendars is changed or deleted.").to_string()];
            if r.skipped > 0 {
                notes.push(plural(r.skipped as i64, "{n} entry in the file couldn't be read and is left out.", "{n} entries in the file couldn't be read and are left out.", &[]));
            }
            if r.truncated {
                notes.push(plural(limits::MAX_EVENTS as i64, "Only the first {n} event of this file is imported.", "Only the first {n} events of this file are imported.", &[]));
            }
            let g = group(Some(&plural(events.len() as i64, "{n} event in this file", "{n} events in this file", &[])), Some(&notes.join(" ")));
            if ws.is_empty() {
                g.add(&row(t("No calendar you can add events to"), Some(t("Add a calendar on this phone in the Calendars tab, then import again.")), Some("datectrl-layers-symbolic")));
            } else {
                let cur = ws.iter().find(|c| *c.uid == *target.borrow()).map(calendar_label);
                let (w2, target2, rr) = (w.clone(), target.clone(), render2.clone());
                let opts: Vec<(String, String)> = ws.iter().map(|c| (c.uid.clone(), calendar_label(c))).collect();
                let sel = target.borrow().clone();
                g.add(&nav_row(t("Add to"), cur.as_deref(), Some("datectrl-layers-symbolic"), move || {
                    let (t3, rr2) = (target2.clone(), rr.clone());
                    choice_sheet(w2.widget(), t("Add to"), opts.clone(), Some(sel.clone()), move |u| {
                        t3.replace(u);
                        if let Some(f) = rr2.borrow().clone() {
                            f();
                        }
                    });
                }));
            }
            col.append(&g);
            let progress = gtk::ProgressBar::builder().visible(false).build();
            let progress_text = label("", &["dim-label", "caption"]);
            progress_text.set_visible(false);
            let btn_text = if to_add > 0 { plural(to_add as i64, "Import {n} event", "Import {n} events", &[]) } else { t("Everything is already in this calendar").to_string() };
            let (w2, r2, target2, importing2, holder2, progress2, ptext2) = (w.clone(), r.clone(), target.clone(), importing.clone(), holder.clone(), progress.clone(), progress_text.clone());
            let btn = wide_button("document-open-symbolic", &btn_text, true, move || {
                let cal = target2.borrow().clone();
                if cal.is_empty() || importing2.replace(true) {
                    return;
                }
                let (w3, r3, holder3, progress3, ptext3, importing3) = (w2.clone(), r2.clone(), holder2.clone(), progress2.clone(), ptext2.clone(), importing2.clone());
                progress3.set_visible(true);
                ptext3.set_visible(true);
                glib::MainContext::default().spawn_local(async move {
                    let (added, skipped, failed) = import(&cal, &r3.events, |i, n| {
                        progress3.set_fraction(i as f64 / n.max(1) as f64);
                        ptext3.set_label(&f("Adding {i} of {n}…", &[("i", &i), ("n", &n)]));
                    })
                    .await;
                    importing3.set(false);
                    clear(&holder3);
                    let mut body = vec![];
                    if skipped > 0 {
                        body.push(plural(skipped as i64, "{n} was already in the calendar and was skipped.", "{n} were already in the calendar and were skipped.", &[]));
                    }
                    if failed > 0 {
                        body.push(plural(failed as i64, "{n} couldn't be added.", "{n} couldn't be added.", &[]));
                    }
                    let body = body.join("\n");
                    let w4 = w3.clone();
                    holder3.append(&message_view("object-select-symbolic", &plural(added as i64, "{n} event added", "{n} events added", &[]), (!body.is_empty()).then_some(body.as_str()), Some((t("Done"), Box::new(move || w4.pop())))));
                });
            });
            btn.set_sensitive(!ws.is_empty() && to_add > 0);
            col.append(&btn);
            col.append(&progress);
            col.append(&progress_text);
            if duplicates > 0 {
                col.append(&note(&plural(duplicates as i64, "{n} event is already in this calendar and will be skipped.", "{n} events are already in this calendar and will be skipped.", &[])));
            }
            let g = group(Some(t("In the file")), None);
            for e in events.iter().take(PREVIEW) {
                let time = crate::fmt::time_range(e.start, e.end, e.all_day);
                let sub = if e.repeating() { format!("{time} · {}", crate::ui::event::repeat_label(e.rrule.as_deref(), &crate::cal::time::Zone::local())) } else { time };
                let rr = row(if e.title.trim().is_empty() { t("(No title)") } else { &e.title }, Some(&sub), None);
                if ex.contains(e) {
                    rr.add_suffix(&gtk::Label::builder().label(t("Already there")).css_classes(["row-value", "dim-label"]).build());
                }
                g.add(&rr);
            }
            if events.len() > PREVIEW {
                g.add(&row(&plural((events.len() - PREVIEW) as i64, "And {n} more event", "And {n} more events", &[]), None, None));
            }
            col.append(&g);
            holder.append(&scrolled(&col));
        })
    };
    render.replace(Some(f.clone()));
    // The render closure holds this cell and the cell the closure: emptied once the screen is
    // closed (release.rs), or the screen stayed in memory.
    let rc = render.clone();
    crate::ui::release::on_close(holder, move || drop(rc.take()));
    f();
}

/// Adds the events that aren't there yet; (added, skipped, failed).
async fn import(cal: &str, events: &[IcsEvent], progress: impl Fn(usize, usize)) -> (usize, usize, usize) {
    let mut ex = existing(cal);
    let uids: std::collections::HashSet<String> = store::events_of(cal).iter().map(|e| e.r.uid.clone()).collect();
    let (mut added, mut skipped, mut failed) = (0, 0, 0);
    let st = icsfile::stamp();
    let n = events.len();
    for (i, e) in events.iter().enumerate() {
        progress(i + 1, n);
        if ex.contains(e) {
            skipped += 1;
            continue;
        }
        // Another event in the calendar already has this UID: this one gets its own.
        let mut e2 = e.clone();
        if uids.contains(&e.uid) {
            e2.uid = crate::cal::event::new_uid();
        }
        let master = icsfile::vevent(&e2, None, &st);
        let overrides: Vec<_> = e2.overrides.iter().map(|o| icsfile::vevent(&IcsEvent { uid: e2.uid.clone(), ..o.clone() }, Some(&e2), &st)).collect();
        if store::import_one(cal, &master, &overrides).await {
            added += 1;
            ex.add(e);
        } else {
            failed += 1;
        }
    }
    store::finish_import(cal).await;
    (added, skipped, failed)
}
