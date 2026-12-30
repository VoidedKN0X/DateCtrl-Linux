// SPDX-License-Identifier: GPL-3.0-only
//! Quick add (QuickAddSheet.kt): type an event the way you'd say it and see what was understood;
//! Continue opens the editor filled in, so nothing is saved before you check it. Read on the
//! phone only.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;

use crate::cal::quickadd::{self, QuickEvent};
use crate::cal::time::{Date, Zone, MINUTE_MS};
use crate::data::settings;
use crate::i18n::{f, t};
use crate::ui::widgets::*;
use crate::ui::window::Window;

/// [day]: the day picked in the month view, for sentences without a day of their own.
pub fn open(win: &Window, day: Option<Date>) {
    let body = vbox(10);
    body.set_margin_start(16);
    body.set_margin_end(16);
    body.set_margin_bottom(16);
    let entry = gtk::Entry::builder().placeholder_text(t("dentist friday 14:00")).primary_icon_name("datectrl-bolt-symbolic").max_length(200).css_classes(["form-entry"]).build();
    crate::ui::hint::fits(&entry);
    body.append(&entry);
    let preview = label(t("Type an event the way you'd say it, in English, Dutch, French or German: \"lunch with Anna tomorrow 12:30-13:30\", \"tandarts vrijdag om 14u\", \"dentiste vendredi à 14h30\", \"Zahnarzt Freitag um 14 Uhr\". It's read on this phone; nothing is sent anywhere."), &["dim-label"]);
    body.append(&preview);
    let buttons = button_row();
    let cancel = gtk::Button::builder().label(t("Cancel")).css_classes(["pill"]).build();
    let go = gtk::Button::builder().label(t("Continue")).css_classes(["pill", "suggested-action"]).sensitive(false).build();
    buttons.append(&cancel);
    buttons.append(&go);
    body.append(&buttons);
    let dlg = adw::Dialog::builder().title(t("Quick add")).content_width(crate::ui::widgets::sheet_width(win.widget())).build();
    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&adw::HeaderBar::new());
    // (Large text, on its side or with the keyboard open: the text scrolls, instead of pushing the field off the screen.)
    tv.set_content(Some(&gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).propagate_natural_height(true).child(&body).build()));
    dlg.set_child(Some(&tv));
    let parsed: Rc<RefCell<Option<QuickEvent>>> = Rc::default();
    {
        let (p, preview, go) = (parsed.clone(), preview.clone(), go.clone());
        entry.connect_changed(move |e| {
            let z = Zone::local();
            let today = z.today();
            let now = z.local_at(crate::cal::time::now_ms());
            let q = quickadd::parse(&e.text(), today, Some(now.secs / 60)).map(|q| {
                // Without a day of its own: the day picked in the month view.
                match day {
                    Some(d) if !q.date_given && d != today => QuickEvent { date: d, ..q },
                    _ => q,
                }
            });
            match &q {
                None => {
                    preview.set_label(t("Type an event the way you'd say it, in English, Dutch, French or German: \"lunch with Anna tomorrow 12:30-13:30\", \"tandarts vrijdag om 14u\", \"dentiste vendredi à 14h30\", \"Zahnarzt Freitag um 14 Uhr\". It's read on this phone; nothing is sent anywhere."));
                    preview.add_css_class("dim-label");
                }
                Some(q) => {
                    let when = match q.start {
                        None => f("{day} · all day", &[("day", &crate::fmt::relative_day(q.date, true))]),
                        Some(s) => {
                            let end = q.end.map(|e| format!("–{}", crate::fmt::hm(e / 60, e % 60))).unwrap_or_default();
                            format!("{} · {}{end}", crate::fmt::relative_day(q.date, true), crate::fmt::hm(s / 60, s % 60))
                        }
                    };
                    let title = if q.title.is_empty() { t("(No title)").to_string() } else { q.title.clone() };
                    preview.set_label(&format!("{title}\n{when}"));
                    preview.remove_css_class("dim-label");
                }
            }
            go.set_sensitive(q.is_some());
            p.replace(q);
        });
    }
    let run = {
        let (p, w, d) = (parsed.clone(), win.clone(), dlg.clone());
        Rc::new(move || {
            let Some(q) = p.borrow().clone() else { return };
            d.close();
            crate::ui::edit::open_editor(&w, None, 0, draft_of(&q));
        })
    };
    let r = run.clone();
    go.connect_clicked(move |_| r());
    entry.connect_activate(move |_| run());
    let d2 = dlg.clone();
    cancel.connect_clicked(move |_| {
        d2.close();
    });
    dlg.present(Some(win.widget()));
    entry.grab_focus();
}

/// The editor's starting point for what the sentence said, with the default calendar, length and
/// reminder.
fn draft_of(q: &QuickEvent) -> crate::cal::event::Draft {
    let mut d = crate::ui::edit::new_draft(q.date);
    let z = Zone::local();
    d.title = q.title.chars().take(500).collect();
    let Some(start) = q.start else {
        d.all_day = true;
        d.start_date = q.date;
        d.end_date = q.date;
        return d;
    };
    let s = z.to_ms(q.date.at(start / 60, start % 60));
    let dur = settings::load().default_duration as i64 * MINUTE_MS;
    let mut end = q.end.map(|e| z.to_ms(q.date.at(e / 60, e % 60))).unwrap_or(s + dur);
    // "22:00-01:00" ends the next day.
    if let Some(e) = q.end {
        if end <= s {
            end = z.to_ms(q.date.add_days(1).at(e / 60, e % 60));
        }
    }
    d.all_day = false;
    d.start = s;
    d.end = end;
    d.start_date = q.date;
    d.end_date = z.local_at(end).date;
    d
}
