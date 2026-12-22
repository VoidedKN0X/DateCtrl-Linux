// SPDX-License-Identifier: GPL-3.0-only
//! A check of the calendar storage code against a private Evolution Data Server, without a window:
//! `DATECTRL_EDS_BUS=<private bus> datectrl --selftest <calendar uid>`. It refuses to run on the
//! session bus, so it can never touch your real calendars.

use gtk::glib;

use crate::cal::event::Draft;
use crate::cal::time::{Zone, HOUR_MS};
use crate::cal::{icsfile, ops, store};

fn check(name: &str, ok: bool) -> bool {
    println!("{} {name}", if ok { "ok  " } else { "FAIL" });
    ok
}

pub fn run(cal: String) -> glib::ExitCode {
    if crate::test_env_os("DATECTRL_EDS_BUS").is_none() {
        eprintln!("--selftest only runs on a private bus (DATECTRL_EDS_BUS)");
        return glib::ExitCode::FAILURE;
    }
    let ml = glib::MainLoop::new(None, false);
    let ml2 = ml.clone();
    let result = std::rc::Rc::new(std::cell::Cell::new(true));
    let r2 = result.clone();
    store::start(move || {
        glib::MainContext::default().spawn_local(async move {
            let ok = steps(&cal).await;
            r2.set(ok);
            ml2.quit();
        });
    });
    ml.run();
    if result.get() { glib::ExitCode::SUCCESS } else { glib::ExitCode::FAILURE }
}

async fn steps(cal: &str) -> bool {
    let mut all = true;
    let cals = store::calendars();
    for c in &cals {
        println!("calendar {} | {} | account '{}' | local {} | writable {} | visible {} | #{:06x}", c.uid, c.name, c.account, c.local, c.writable, c.visible, c.color);
    }
    if cal == "-" {
        // Only list what's there (to check what the app saved).
        for i in store::instances(crate::cal::time::now_ms() - 2 * 86_400_000, crate::cal::time::now_ms() + 60 * 86_400_000) {
            let e = store::event(&i.r);
            println!("  {} | {} | {} | rem {:?} | rule {:?}", crate::fmt::time_range(i.begin, i.end, i.all_day), i.title, i.location, e.as_ref().map(|e| e.reminders.clone()), e.as_ref().and_then(|e| e.rrule.clone()));
        }
        return true;
    }
    all &= check("test calendar is there and writable", cals.iter().any(|c| c.uid == cal && c.writable));
    let z = Zone::local();
    let today = z.today();
    let list = store::instances_for_days(today, today.add_days(14));
    for i in &list {
        println!("  {} {} – {}", crate::fmt::time_range(i.begin, i.end, i.all_day), i.title, i.location);
    }
    // A new repeating event.
    let start = z.to_ms(today.add_days(2).at(10, 0));
    let d = Draft { cal: cal.to_string(), title: "Selftest series".into(), location: "Room 1".into(), description: "line one\nline two, with; marks".into(), all_day: false, start, end: start + HOUR_MS, start_date: today.add_days(2), end_date: today.add_days(2), rrule: Some("FREQ=DAILY;COUNT=5".into()), tz: z.id().to_string(), reminders: vec![10, 60], guests: vec![], me: String::new() };
    let Some(r) = ops::insert(&d).await else {
        check("insert", false);
        return false;
    };
    let e = store::event(&r);
    all &= check("insert: read back with title, notes, rule and reminders", e.as_ref().is_some_and(|e| e.title == d.title && e.description == d.description && e.rrule.as_deref() == Some("FREQ=DAILY;COUNT=5") && e.reminders == vec![10, 60] && e.start == start));
    let occ = |r: &crate::cal::event::EventRef| store::instances(start - HOUR_MS, start + 10 * 24 * HOUR_MS).into_iter().filter(|i| i.r.uid == r.uid).collect::<Vec<_>>();
    all &= check("five occurrences", occ(&r).len() == 5);
    let e = e.unwrap();
    // Change one occurrence (the third) only.
    let third = start + 2 * 24 * HOUR_MS;
    let mut d3 = d.clone();
    d3.title = "Moved one".into();
    d3.start = third + 2 * HOUR_MS;
    d3.end = d3.start + HOUR_MS;
    all &= check("change one occurrence", ops::update_occurrence(&e, third, &d3).await);
    let o = occ(&r);
    all &= check("still five, one changed and moved", o.len() == 5 && o.iter().filter(|i| i.title == "Moved one" && i.begin == third + 2 * HOUR_MS).count() == 1);
    // Delete the fourth occurrence.
    let fourth = start + 3 * 24 * HOUR_MS;
    all &= check("delete one occurrence", ops::delete_occurrence(cal, &r.uid, &crate::cal::event::rid_string(&e, fourth)).await);
    all &= check("four left", occ(&r).len() == 4);
    // Change the whole series: a new title, the changed occurrence keeps its own.
    let e = store::event(&r).unwrap();
    let mut da = d.clone();
    da.title = "Selftest renamed".into();
    da.reminders = vec![5];
    all &= check("change the series", ops::update(&e, &da).await);
    let e2 = store::event(&r).unwrap();
    all &= check("series renamed, reminders replaced, rule kept as written", e2.title == "Selftest renamed" && e2.reminders == vec![5] && e2.rrule.as_deref() == Some("FREQ=DAILY;COUNT=5"));
    // Export and import into the same calendar: everything is already there.
    let evs = crate::ui::export::ics_events(cal, None, Some(&r.uid));
    let text = icsfile::write(&evs);
    let parsed = icsfile::parse(&text).ok();
    all &= check("export: one series with its changed occurrence and skipped date", parsed.as_ref().is_some_and(|p| p.events.len() == 1 && p.events[0].overrides.len() == 1 && p.events[0].exdates.len() == 1));
    // Import a file with a new event.
    let file = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:selftest-import-1\r\nDTSTART;VALUE=DATE:20270105\r\nDTEND;VALUE=DATE:20270107\r\nSUMMARY:Imported trip\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
    let p = icsfile::parse(file).unwrap();
    let st = icsfile::stamp();
    let master = icsfile::vevent(&p.events[0], None, &st);
    all &= check("import", store::import_one(cal, &master, &[]).await);
    store::finish_import(cal).await;
    let imported = store::events_of(cal).iter().find(|e| e.r.uid == "selftest-import-1").cloned();
    all &= check("imported all-day event over two days", imported.as_ref().is_some_and(|e| e.all_day && e.end - e.start == 2 * 24 * HOUR_MS));
    // Clean up what the test added.
    let e = store::event(&r).unwrap();
    all &= check("delete the series", ops::delete(&e).await);
    all &= check("series gone", store::event(&r).is_none() && occ(&r).is_empty());
    if let Some(i) = imported {
        all &= check("delete the imported event", ops::delete(&i).await);
    }
    // A calendar on this phone: create, rename, delete.
    let uid = store::create_local("Selftest calendar", 0x2BB673).await;
    all &= check("create a calendar", uid.is_some());
    if let Some(u) = uid {
        all &= check("rename and recolour it", store::change_local(&u, "Selftest renamed", 0xF2704D).await);
        all &= check("renamed", store::calendar(&u).is_some_and(|c| c.name == "Selftest renamed" && c.color == 0xF2704D));
        store::set_visible(&u, false);
        all &= check("hidden", store::calendar(&u).is_some_and(|c| !c.visible));
        all &= check("delete it", store::delete_calendar(&u).await);
        all &= check("gone", store::calendar(&u).is_none());
    }
    // Search.
    all &= check("search finds the dentist by place", store::search("ghent", 10).iter().any(|i| i.title == "Dentist"));
    // The default calendar app, only with a throwaway config folder.
    if std::env::var("XDG_CONFIG_HOME").is_ok_and(|c| c.starts_with("/tmp/")) {
        let before = crate::ui::settings::is_default();
        all &= check("make DateCtrl the default calendar app", crate::ui::settings::make_default());
        all &= check(&format!("now the default (was {before})"), crate::ui::settings::is_default());
    }
    println!("{}", if all { "ALL OK" } else { "SOME FAILED" });
    all
}
