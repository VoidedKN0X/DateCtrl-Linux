// SPDX-License-Identifier: GPL-3.0-only
//! Settings (SettingsScreen.kt, BackupSection.kt), opened from the You page: the month view, new
//! events, reminders, the default calendar app, the settings file, appearance, and privacy and
//! security with the app lock.

use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};

use crate::cal::store;
use crate::data::{fprint, lock};
use crate::data::settings::{self, WeekStart, LOCK_TIMEOUTS};
use crate::events::{self, Event};
use crate::i18n::{f, t};
use crate::rt;
use crate::ui::rows::default_calendar;
use crate::ui::widgets::*;
use crate::ui::window::Window;

const DESKTOP_ID: &str = "com.vknxworks.DateCtrl.desktop";
/// What GNOME Settings' "Default Apps" sets for Calendar, and the links DateCtrl subscribes to.
const CALENDAR_TYPES: [&str; 3] = ["text/calendar", "x-scheme-handler/webcal", "x-scheme-handler/webcals"];

pub fn page(win: &Window) -> adw::NavigationPage {
    let col = column();
    build(win, &col);
    let page = sub_page(t("Settings"), "settings", &scrolled(&col), vec![]);
    // Rebuilt when coming back from a PIN screen, and when the settings change.
    let (w, c) = (win.clone(), col.clone());
    page.connect_showing(move |_| {
        clear(&c);
        build(&w, &c);
    });
    let (w, c) = (win.clone(), col.clone());
    let again = crate::ui::widgets::gently(Rc::new(move || {
        let sc = c.ancestor(gtk::ScrolledWindow::static_type()).and_downcast::<gtk::ScrolledWindow>();
        let v = sc.as_ref().map(|s| s.vadjustment().value());
        clear(&c);
        build(&w, &c);
        if let (Some(s), Some(v)) = (sc, v) {
            glib::idle_add_local_once(move || s.vadjustment().set_value(v));
        }
    }));
    events::on(Event::Settings, &col, move || again());
    page
}

/// A row that shows its current choice and picks another in a bottom sheet (GroupChoice).
fn choice<T: Clone + PartialEq + 'static>(win: &Window, title: &str, icon_name: &str, options: Vec<(T, String)>, selected: T, fallback: Option<String>, on: impl Fn(T) + 'static) -> adw::ActionRow {
    let current = options.iter().find(|(v, _)| *v == selected).map(|(_, n)| n.clone()).or(fallback).unwrap_or_default();
    let (w, title2) = (win.clone(), title.to_string());
    let on = Rc::new(on);
    nav_row(title, Some(&current), Some(icon_name), move || {
        let on = on.clone();
        choice_sheet(w.widget(), &title2, options.clone(), Some(selected.clone()), move |v| on(v));
    })
}

fn set(f: impl FnOnce(&mut settings::Settings)) {
    settings::update(f);
    events::emit(Event::Settings);
}

pub fn theme_name(k: &str) -> &'static str {
    match k {
        "light" => t("Light"),
        "dark" => t("Dark"),
        "black" => t("Pure black"),
        _ => t("Follow system"),
    }
}

pub fn lock_timeout_label(s: i64) -> &'static str {
    match s {
        0 => t("As soon as you leave the app"),
        60 => t("After 1 minute away"),
        300 => t("After 5 minutes away"),
        900 => t("After 15 minutes away"),
        3600 => t("After 1 hour away"),
        _ => t("Only when the app restarts"),
    }
}

fn week_name(w: WeekStart) -> &'static str {
    match w {
        WeekStart::Phone => t("Phone's setting"),
        WeekStart::Monday => t("Monday"),
        WeekStart::Saturday => t("Saturday"),
        WeekStart::Sunday => t("Sunday"),
    }
}

/// DateCtrl is the default app for calendar files (what GNOME Settings shows as Calendar).
pub fn is_default() -> bool {
    gio::AppInfo::default_for_type(CALENDAR_TYPES[0], false).map(|a| a.id().map(|i| i.as_str() == DESKTOP_ID).unwrap_or(false)).unwrap_or(false)
}

pub fn make_default() -> bool {
    let Some(app) = gio::AppInfo::all().into_iter().find(|a| a.id().is_some_and(|i| i.as_str() == DESKTOP_ID)) else { return false };
    CALENDAR_TYPES.iter().all(|ty| app.set_as_default_for_type(ty).is_ok())
}

fn build(win: &Window, col: &gtk::Box) {
    let s = settings::load();

    let g = group(Some(t("Month")), None);
    g.add(&choice(win, t("Week starts on"), "view-continuous-symbolic", WeekStart::ALL.iter().map(|w| (*w, week_name(*w).to_string())).collect(), s.week_start, None, |w| set(|s| s.week_start = w)));
    g.add(&switch_row(t("Week numbers"), Some(t("Show the week of the year next to each row")), Some("view-list-ordered-symbolic"), s.week_numbers, |on| set(|s| s.week_numbers = on)));
    col.append(&g);

    let g = group(Some(t("New events")), None);
    let cals = store::calendars();
    let ws: Vec<_> = cals.iter().filter(|c| c.writable).cloned().collect();
    if !ws.is_empty() {
        let cur = default_calendar(&s, &cals).map(|c| c.uid).unwrap_or_default();
        g.add(&choice(win, t("Calendar"), "datectrl-layers-symbolic", ws.iter().map(|c| (c.uid.clone(), c.name.clone())).collect(), cur, None, |u| set(|s| s.default_calendar = u)));
    }
    g.add(&choice(win, t("Length"), "alarm-symbolic", [15, 30, 45, 60, 90, 120].iter().map(|m| (*m, crate::fmt::length_text(*m))).collect(), s.default_duration, Some(crate::fmt::length_text(s.default_duration)), |m| set(|s| s.default_duration = m)));
    let mut rem: Vec<(i32, String)> = vec![(-1, t("No reminder").to_string())];
    rem.extend([0, 5, 10, 15, 30, 60, 1440].iter().map(|m| (*m, crate::fmt::reminder_text(*m))));
    g.add(&choice(win, t("Reminder"), "preferences-system-notifications-symbolic", rem, s.default_reminder, Some(crate::fmt::reminder_text(s.default_reminder)), |m| set(|s| s.default_reminder = m)));
    col.append(&g);

    let mut footer = t("If another calendar app is still installed, turn its reminders off so you don't get each one twice.").to_string();
    if crate::reminders::other_notifier_running() {
        footer.push(' ');
        footer.push_str(t("Evolution's reminder service is running on this phone and shows these reminders, so DateCtrl leaves them to it."));
    }
    let g = group(Some(t("Reminders")), Some(&footer));
    if crate::reminders::unsaved() {
        let r = adw::ActionRow::builder().title(t("Snoozed reminders can't be saved")).subtitle(t("Is this phone's storage full? Until there is room, a snoozed reminder only comes back while DateCtrl keeps running.")).build();
        r.add_prefix(&crate::ui::widgets::row_tile("dialog-warning-symbolic"));
        g.add(&r);
    }
    g.add(&switch_row(t("Show reminders"), Some(t("Notifications when an event's reminder is due, with Snooze (10 minutes) and Dismiss")), Some("preferences-system-notifications-symbolic"), s.reminders, |on| {
        set(|s| s.reminders = on);
        crate::bg::update();
    }));
    g.add(&switch_row(
        t("Run in the background"),
        Some(t("DateCtrl starts with your phone (without a window) and shows reminders while it's closed. Off: reminders only show while DateCtrl is open.")),
        Some("system-run-symbolic"),
        s.run_in_background,
        |on| {
            set(|s| s.run_in_background = on);
            crate::bg::update();
        },
    ));
    let w = win.clone();
    g.add(&nav_row(t("Reminder sound and pop-up"), Some(t("In the phone's notification settings")), Some("preferences-system-symbolic"), move || {
        crate::data::lock::expect_return();
        let ok = gio::AppInfo::create_from_commandline("gnome-control-center notifications", None::<&str>, gio::AppInfoCreateFlags::NONE).ok().map(|a| a.launch(&[], None::<&gio::AppLaunchContext>).is_ok()).unwrap_or(false);
        if !ok {
            w.toast(t("No app on this phone can open that"));
        }
    }));
    col.append(&g);

    let g = group(Some(t("Default calendar app")), Some(t("The calendar app other apps use: DateCtrl then opens .ics files and webcal links. The same setting as Default Apps in the phone's settings.")));
    let def = is_default();
    let w = win.clone();
    let r = switch_row(t("Use as default calendar"), Some(if def { t("DateCtrl is your default calendar app") } else { t("Another app is your default calendar app") }), Some("x-office-calendar-symbolic"), def, move |on| {
        if on {
            if !make_default() {
                w.toast(t("Couldn't change the default app"));
            }
        } else {
            w.toast(t("Pick another calendar app in Default Apps in the phone's settings"));
        }
        events::emit(Event::Settings);
    });
    g.add(&r);
    col.append(&g);

    backup_group(win, col);

    let g = group(Some(t("Appearance")), None);
    g.add(&choice(win, t("Theme"), "weather-clear-night-symbolic", crate::theme::CHOICES.iter().map(|(k, _)| (k.to_string(), theme_name(k).to_string())).collect(), s.theme.clone(), None, |c| {
        set(|s| s.theme = c.clone());
        crate::theme::apply(&c);
    }));
    g.add(&switch_row(t("Colour from wallpaper"), Some(t("Use your wallpaper's colour as the accent instead of this app's own")), Some("preferences-color-symbolic"), s.wallpaper_colour, |on| {
        let s = settings::update(|s| s.wallpaper_colour = on);
        crate::theme::set_options(s.wallpaper_colour, s.reduce_transparency);
    }));
    g.add(&switch_row(t("Reduce transparency"), Some(t("Solid panels instead of glass, nothing blurred")), Some("view-restore-symbolic"), s.reduce_transparency, |on| {
        let s = settings::update(|s| s.reduce_transparency = on);
        crate::theme::set_options(s.wallpaper_colour, s.reduce_transparency);
    }));
    col.append(&g);

    // Privacy and security: the shared Ctrl series app lock.
    let g = group(Some(t("Privacy and security")), Some(t("DateCtrl works fully offline: it has no internet permission, analytics or tracking. Your events stay in your phone's calendar storage; calendars from accounts sync only through their own apps.")));
    let w = win.clone();
    g.add(&switch_row(t("App lock"), Some(t("Ask for an app PIN (and optionally your fingerprint) when opening DateCtrl. Reminders still show, without the event on the lock screen if your phone hides private notification content.")), Some("system-lock-screen-symbolic"), lock::enabled(), move |on| {
        if on {
            crate::ui::lock::enable(&w);
        } else {
            crate::ui::lock::disable(&w);
        }
    }));
    if lock::enabled() {
        let w = win.clone();
        g.add(&nav_row(t("Change app PIN"), Some(&f("At least {n} digits, separate from your phone's PIN", &[("n", &lock::PIN_MIN)])), Some("dialog-password-symbolic"), move || crate::ui::lock::change(&w)));
        let fp_on = lock::fingerprint_enabled();
        let fp = switch_row(t("Unlock with fingerprint"), Some(t("Your fingerprint, checked by the phone itself. The PIN is still needed after a restart and every 72 hours.")), Some("auth-fingerprint-symbolic"), fp_on, {
            let w = win.clone();
            move |on| {
                if !on {
                    rt::spawn_local(async { rt::run(lock::disable_fingerprint()).await });
                    return;
                }
                // (Left without the PIN: this page is built again, with the row off.)
                let w2 = w.clone();
                crate::ui::lock::before_fingerprint(&w, std::rc::Rc::new(move |at| {
                    if lock::locks() != at {
                        return;
                    }
                    // Confirm your fingerprint once before it can unlock.
                    let w = w2.clone();
                    w.toast(t("Touch the fingerprint sensor"));
                    rt::spawn_local(async move {
                        let front = w.widget().clone();
                        let stays = crate::ui::lock::page_stays(&w);
                        let matched = fprint::ask(None, || lock::locks() == at && front.is_active() && stays()).await == fprint::Answer::Match;
                        let fingers = if matched { fprint::fingers().await } else { None };
                        let ok = lock::locks() == at && rt::run(lock::enable_fingerprint(fingers)).await;
                        if lock::locks() != at {
                            return;
                        }
                        if !ok {
                            w.toast(t("Couldn't set up fingerprint unlock"));
                        }
                        events::emit(Event::Settings);
                    });
                }));
            }
        });
        if !fp_on {
            let fp2 = fp.clone();
            fp.set_sensitive(false);
            rt::spawn_local(async move {
                let have = fprint::available().await;
                fp2.set_sensitive(have);
                if !have {
                    fp2.set_subtitle(t("Set up a fingerprint on this phone first"));
                }
            });
        }
        g.add(&fp);
        g.add(&choice(win, t("Lock again"), "alarm-symbolic", LOCK_TIMEOUTS.iter().map(|s| (*s, lock_timeout_label(*s).to_string())).collect(), s.lock_timeout, None, |v| set(|s| s.lock_timeout = v)));
    }
    col.append(&g);
}

/// Export and import of DateCtrl's settings as a file you pick (never events or the app lock).
fn backup_group(win: &Window, col: &gtk::Box) {
    let g = group(Some(t("Export and import")), Some(t("A settings file holds the month view, new-event defaults and reminder settings. It never holds events (export those as an .ics file), the default calendar, the app lock or its PIN.")));
    let w = win.clone();
    g.add(&action_row(t("Export settings"), Some(t("Save them to a file you pick")), Some("document-save-symbolic"), move || {
        crate::data::lock::expect_return();
        let now = glib::DateTime::now_local().ok().and_then(|d| d.format_iso8601().ok()).map(|s| s.to_string()).unwrap_or_default();
        let text = settings::backup_of(&settings::load(), &now);
        let dlg = gtk::FileDialog::builder().title(t("Export settings")).modal(true).initial_name(format!("datectrl-settings-{}.json", crate::fmt::today_iso())).build();
        let w2 = w.clone();
        dlg.save(Some(w.widget()), gio::Cancellable::NONE, move |r| {
            let Ok(file) = r else { return };
            let ok = file.replace_contents(text.as_bytes(), None, false, gio::FileCreateFlags::PRIVATE | gio::FileCreateFlags::REPLACE_DESTINATION, gio::Cancellable::NONE).is_ok();
            w2.toast(if ok { t("Settings saved to the file") } else { t("Couldn't save the file") });
        });
    }));
    let w = win.clone();
    g.add(&action_row(t("Import settings"), Some(t("From a DateCtrl settings file")), Some("document-open-symbolic"), move || {
        crate::data::lock::expect_return();
        let dlg = gtk::FileDialog::builder().title(t("Import settings")).modal(true).build();
        let w2 = w.clone();
        dlg.open(Some(w.widget()), gio::Cancellable::NONE, move |r| {
            let Ok(file) = r else { return };
            let text = file.load_contents(gio::Cancellable::NONE).ok().map(|(b, _)| b.to_vec()).filter(|b| b.len() <= settings::BACKUP_MAX_BYTES).and_then(|b| String::from_utf8(b).ok());
            match text.as_deref().map(settings::parse_backup) {
                Some(Ok(b)) => confirm_restore(&w2, b),
                Some(Err(settings::BackupError::TooNew)) => w2.toast(t("This file is from a newer DateCtrl. Update DateCtrl first.")),
                _ => w2.toast(t("This isn't a DateCtrl settings file, or it's damaged.")),
            }
        });
    }));
    col.append(&g);
}

fn confirm_restore(win: &Window, b: settings::Backup) {
    let date: String = b.created_at.clone().unwrap_or_else(|| "?".into()).chars().take(10).collect();
    let w = win.clone();
    confirm(win.widget(), t("Import settings?"), &f("The settings from the file of {date} replace these settings here: first day of the week, week numbers, default length and reminder for new events, and reminder notifications. Hide in screenshots and Hide in recent apps are only turned on, never off. Your events, calendars, default calendar and app lock stay as they are.", &[("date", &date)]), t("Import"), false, move || {
        let ok = settings::change(|s| settings::apply_backup(&b, s)).1;
        crate::bg::update();
        events::emit(Event::Settings);
        if ok {
            w.toast(t("Settings imported"));
        }
    });
}
