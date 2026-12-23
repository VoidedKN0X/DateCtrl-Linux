// SPDX-License-Identifier: GPL-3.0-only
//! The phone's calendar storage (CalendarRepository.kt): Evolution Data Server over D-Bus. Its
//! source registry lists the calendars (on this phone, and from accounts that sync through GNOME
//! Online Accounts or other apps); its calendar factory reads and writes their events. DateCtrl
//! keeps no copy of events of its own: it holds what EDS hands out in memory and reloads a
//! calendar whenever EDS says it changed (an edit here, a sync, another app).
//!
//! Main thread only. DATECTRL_EDS_BUS points it at another bus (a private EDS for testing).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gtk::gio;
use gtk::glib;
use gtk::prelude::*;

use crate::cal::event::{self, CalendarInfo, Event, EventRef, Instance, Zones, DEFAULT_COLOR};
use crate::cal::ics;
use crate::cal::time::{Date, VTimezone, Zone};
use crate::events::{emit, Event as Ev};

const SOURCES_DEFAULT: &str = "org.gnome.evolution.dataserver.Sources5";
const CALENDAR_DEFAULT: &str = "org.gnome.evolution.dataserver.Calendar8";
const SM_PATH: &str = "/org/gnome/evolution/dataserver/SourceManager";
const FACTORY_PATH: &str = "/org/gnome/evolution/dataserver/CalendarFactory";
const CAL_IFACE: &str = "org.gnome.evolution.dataserver.Calendar";
const SRC_IFACE: &str = "org.gnome.evolution.dataserver.Source";
const TIMEOUT: i32 = 60_000;

/// One source from the registry.
#[derive(Clone, Debug)]
struct Source {
    path: String,
    uid: String,
    data: String,
    writable: bool,
    removable: bool,
}

struct Cal {
    info: CalendarInfo,
    source_path: String,
    data: String,
    can_write_source: bool,
    removable: bool,
    obj: Option<(String, String)>,
    events: Rc<Vec<Event>>,
    vtz: HashMap<String, VTimezone>,
    _watch: Option<gio::SignalSubscription>,
    reload: Option<glib::SourceId>,
}

#[derive(Default)]
struct State {
    conn: Option<gio::DBusConnection>,
    sources_bus: String,
    calendar_bus: String,
    cals: Vec<Cal>,
    sources: Vec<Source>,
    started: bool,
    ready: bool,
    error: bool,
    _watches: Vec<gio::SignalSubscription>,
    sources_reload: Option<glib::SourceId>,
}

thread_local! {
    static S: RefCell<State> = RefCell::new(State::default());
}

fn conn() -> Option<gio::DBusConnection> {
    S.with(|s| s.borrow().conn.clone())
}

async fn call(bus: &str, path: &str, iface: &str, method: &str, args: Option<glib::Variant>) -> Result<glib::Variant, glib::Error> {
    let Some(c) = conn() else { return Err(glib::Error::new(gio::IOErrorEnum::NotConnected, "no bus")) };
    c.call_future(Some(bus), path, iface, method, args.as_ref(), None, gio::DBusCallFlags::NONE, TIMEOUT).await
}

/// The newest "<prefix>N" name on the bus (activatable or running), or [default].
async fn newest_name(prefix: &str, default: &str) -> String {
    let mut best: Option<(u32, String)> = None;
    for m in ["ListActivatableNames", "ListNames"] {
        if let Ok(v) = call("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", m, None).await {
            if let Some((names,)) = v.get::<(Vec<String>,)>() {
                for n in names {
                    if let Some(num) = n.strip_prefix(prefix).and_then(|x| x.parse::<u32>().ok()) {
                        if best.as_ref().is_none_or(|(b, _)| num > *b) {
                            best = Some((num, n));
                        }
                    }
                }
            }
        }
    }
    best.map(|(_, n)| n).unwrap_or_else(|| default.to_string())
}

pub fn ready() -> bool {
    S.with(|s| s.borrow().ready)
}

/// EDS couldn't be reached at all.
pub fn failed() -> bool {
    S.with(|s| s.borrow().error)
}

/// Connects and loads every calendar (once). Calls [done] when the first load finished.
pub fn start(done: impl FnOnce() + 'static) {
    if S.with(|s| std::mem::replace(&mut s.borrow_mut().started, true)) {
        done();
        return;
    }
    glib::MainContext::default().spawn_local(async move {
        let c = match crate::test_env("DATECTRL_EDS_BUS") {
            Ok(addr) => gio::DBusConnection::for_address_future(&addr, gio::DBusConnectionFlags::AUTHENTICATION_CLIENT | gio::DBusConnectionFlags::MESSAGE_BUS_CONNECTION, None).await,
            Err(_) => gio::bus_get_future(gio::BusType::Session).await,
        };
        match c {
            Ok(c) => S.with(|s| s.borrow_mut().conn = Some(c)),
            Err(_) => {
                S.with(|s| {
                    let mut s = s.borrow_mut();
                    s.error = true;
                    s.ready = true;
                });
                emit(Ev::Data);
                done();
                return;
            }
        }
        let sb = newest_name("org.gnome.evolution.dataserver.Sources", SOURCES_DEFAULT).await;
        let cb = newest_name("org.gnome.evolution.dataserver.Calendar", CALENDAR_DEFAULT).await;
        S.with(|s| {
            let mut s = s.borrow_mut();
            s.sources_bus = sb.clone();
            s.calendar_bus = cb;
        });
        watch_sources(&sb);
        let ok = reload_sources().await;
        S.with(|s| {
            let mut s = s.borrow_mut();
            s.ready = true;
            s.error = !ok;
        });
        emit(Ev::Data);
        done();
    });
}

fn watch_sources(bus: &str) {
    let Some(c) = conn() else { return };
    let mut w = vec![];
    for member in ["InterfacesAdded", "InterfacesRemoved"] {
        w.push(c.subscribe_to_signal(Some(bus), Some("org.freedesktop.DBus.ObjectManager"), Some(member), Some(SM_PATH), None, gio::DBusSignalFlags::NONE, |_| schedule_sources()));
    }
    // A source's Data changed (renamed, recoloured, shown or hidden, here or elsewhere).
    w.push(c.subscribe_to_signal(Some(bus), Some("org.freedesktop.DBus.Properties"), Some("PropertiesChanged"), None, None, gio::DBusSignalFlags::NONE, |s| {
        if s.object_path.starts_with(SM_PATH) {
            schedule_sources();
        }
    }));
    S.with(|s| s.borrow_mut()._watches = w);
}

fn schedule_sources() {
    S.with(|s| {
        let mut s = s.borrow_mut();
        if let Some(id) = s.sources_reload.take() {
            id.remove();
        }
        s.sources_reload = Some(glib::timeout_add_local_once(std::time::Duration::from_millis(300), || {
            S.with(|s| s.borrow_mut().sources_reload = None);
            glib::MainContext::default().spawn_local(async {
                reload_sources().await;
                emit(Ev::Data);
            });
        }));
    });
}

fn keyfile(data: &str) -> glib::KeyFile {
    let k = glib::KeyFile::new();
    let _ = k.load_from_data(data, glib::KeyFileFlags::KEEP_TRANSLATIONS);
    k
}

fn kstr(k: &glib::KeyFile, g: &str, key: &str) -> Option<String> {
    k.string(g, key).ok().map(|s| s.to_string())
}

fn display_name(k: &glib::KeyFile) -> String {
    k.locale_string("Data Source", "DisplayName", None).ok().map(|s| s.to_string()).unwrap_or_default()
}

fn parse_color(s: &str) -> Option<u32> {
    let h = s.trim().trim_start_matches('#');
    match h.len() {
        6 => u32::from_str_radix(h, 16).ok(),
        12 => {
            // #rrrrggggbbbb
            let r = u32::from_str_radix(&h[0..2], 16).ok()?;
            let g = u32::from_str_radix(&h[4..6], 16).ok()?;
            let b = u32::from_str_radix(&h[8..10], 16).ok()?;
            Some(r << 16 | g << 8 | b)
        }
        3 => {
            let v = u32::from_str_radix(h, 16).ok()?;
            let (r, g, b) = ((v >> 8) & 0xf, (v >> 4) & 0xf, v & 0xf);
            Some((r * 17) << 16 | (g * 17) << 8 | b * 17)
        }
        _ => None,
    }
}

pub fn color_text(c: u32) -> String {
    format!("#{:06x}", c & 0xFFFFFF)
}

/// Reads the registry and opens calendars that are new; drops ones that went.
async fn reload_sources() -> bool {
    let bus = S.with(|s| s.borrow().sources_bus.clone());
    let Ok(v) = call(&bus, SM_PATH, "org.freedesktop.DBus.ObjectManager", "GetManagedObjects", None).await else { return false };
    let mut sources = vec![];
    // a{oa{sa{sv}}}
    let objs = v.child_value(0);
    for i in 0..objs.n_children() {
        let entry = objs.child_value(i);
        let path = entry.child_value(0).str().unwrap_or_default().to_string();
        let ifaces = entry.child_value(1);
        let mut uid = None;
        let mut data = None;
        let mut writable = false;
        let mut removable = false;
        for j in 0..ifaces.n_children() {
            let ie = ifaces.child_value(j);
            let name = ie.child_value(0).str().unwrap_or_default().to_string();
            match name.as_str() {
                SRC_IFACE => {
                    let props = ie.child_value(1);
                    let dict = glib::VariantDict::new(Some(&props));
                    uid = dict.lookup::<String>("UID").ok().flatten();
                    data = dict.lookup::<String>("Data").ok().flatten();
                }
                "org.gnome.evolution.dataserver.Source.Writable" => writable = true,
                "org.gnome.evolution.dataserver.Source.Removable" => removable = true,
                _ => {}
            }
        }
        if let (Some(uid), Some(data)) = (uid, data) {
            sources.push(Source { path, uid, data, writable, removable });
        }
    }
    let by_uid: HashMap<String, Source> = sources.iter().map(|s| (s.uid.clone(), s.clone())).collect();
    let mut infos: Vec<(CalendarInfo, Source)> = vec![];
    for s in &sources {
        let k = keyfile(&s.data);
        if !k.has_group("Calendar") {
            continue;
        }
        if k.boolean("Data Source", "Enabled").ok() == Some(false) {
            continue;
        }
        let parent_uid = kstr(&k, "Data Source", "Parent").unwrap_or_default();
        let parent = by_uid.get(&parent_uid);
        if let Some(p) = parent {
            if keyfile(&p.data).boolean("Data Source", "Enabled").ok() == Some(false) {
                continue;
            }
        }
        let backend = kstr(&k, "Calendar", "BackendName").unwrap_or_default();
        let local = backend == "local" && (parent_uid == "local-stub" || parent_uid.is_empty());
        let account = if local { String::new() } else { parent.map(|p| display_name(&keyfile(&p.data))).filter(|n| !n.is_empty()).unwrap_or_else(|| backend.clone()) };
        let name = Some(display_name(&k)).filter(|n| !n.is_empty()).unwrap_or_else(|| account.clone());
        let color = kstr(&k, "Calendar", "Color").and_then(|c| parse_color(&c)).unwrap_or(DEFAULT_COLOR);
        let visible = k.boolean("Calendar", "Selected").unwrap_or(true);
        infos.push((CalendarInfo { uid: s.uid.clone(), name, account, local, color, visible, writable: false, backend, email: String::new() }, s.clone()));
    }
    infos.sort_by(|a, b| a.0.account.to_lowercase().cmp(&b.0.account.to_lowercase()).then(a.0.name.to_lowercase().cmp(&b.0.name.to_lowercase())));
    let mut to_open = vec![];
    S.with(|st| {
        let mut st = st.borrow_mut();
        st.sources = sources;
        let mut old: HashMap<String, Cal> = st.cals.drain(..).map(|c| (c.info.uid.clone(), c)).collect();
        for (info, src) in infos {
            match old.remove(&info.uid) {
                Some(mut c) => {
                    let (writable, email) = (c.info.writable, c.info.email.clone());
                    c.info = CalendarInfo { writable, email, ..info };
                    c.data = src.data;
                    c.source_path = src.path;
                    c.can_write_source = src.writable;
                    c.removable = src.removable;
                    st.cals.push(c);
                }
                None => {
                    to_open.push(info.uid.clone());
                    st.cals.push(Cal { info, source_path: src.path, data: src.data, can_write_source: src.writable, removable: src.removable, obj: None, events: Rc::new(vec![]), vtz: HashMap::new(), _watch: None, reload: None });
                }
            }
        }
    });
    // Opened side by side: a calendar whose account is slow to answer doesn't hold up the others.
    // After 8 seconds the rest come in as they finish.
    let n = to_open.len();
    let (tx, rx) = async_channel::unbounded::<()>();
    for uid in to_open {
        let tx = tx.clone();
        glib::MainContext::default().spawn_local(async move {
            open(&uid).await;
            if tx.send(()).await.is_err() {
                emit(Ev::Data);
            }
        });
    }
    drop(tx);
    let all = async {
        for _ in 0..n {
            let _ = rx.recv().await;
        }
    };
    let _ = futures_util::future::select(Box::pin(all), Box::pin(glib::timeout_future_seconds(8))).await;
    true
}

/// Opens one calendar in the factory and loads its events.
async fn open(uid: &str) {
    let cb = S.with(|s| s.borrow().calendar_bus.clone());
    let Ok(v) = call(&cb, FACTORY_PATH, "org.gnome.evolution.dataserver.CalendarFactory", "OpenCalendar", Some((uid,).to_variant())).await else { return };
    let Some((path, bus)) = v.get::<(String, String)>() else { return };
    if call(&bus, &path, CAL_IFACE, "Open", None).await.is_err() {
        return;
    }
    let uid2 = uid.to_string();
    let watch = conn().map(|c| {
        c.subscribe_to_signal(Some(&bus), Some("org.freedesktop.DBus.Properties"), Some("PropertiesChanged"), Some(&path), None, gio::DBusSignalFlags::NONE, move |_| schedule_reload(&uid2))
    });
    S.with(|s| {
        if let Some(c) = s.borrow_mut().cals.iter_mut().find(|c| c.info.uid == uid) {
            c.obj = Some((path.clone(), bus.clone()));
            c._watch = watch;
        }
    });
    load(uid).await;
}

fn schedule_reload(uid: &str) {
    let uid = uid.to_string();
    S.with(|s| {
        let mut s = s.borrow_mut();
        let Some(c) = s.cals.iter_mut().find(|c| c.info.uid == uid) else { return };
        if let Some(id) = c.reload.take() {
            id.remove();
        }
        let u = uid.clone();
        c.reload = Some(glib::timeout_add_local_once(std::time::Duration::from_millis(300), move || {
            S.with(|s| {
                if let Some(c) = s.borrow_mut().cals.iter_mut().find(|c| c.info.uid == u) {
                    c.reload = None;
                }
            });
            glib::MainContext::default().spawn_local(async move {
                load(&u).await;
                emit(Ev::Data);
            });
        }));
    });
}

/// (Re)reads a calendar's properties and events.
async fn load(uid: &str) {
    let Some((path, bus)) = S.with(|s| s.borrow().cals.iter().find(|c| c.info.uid == uid).and_then(|c| c.obj.clone())) else { return };
    let props = call(&bus, &path, "org.freedesktop.DBus.Properties", "GetAll", Some((CAL_IFACE,).to_variant())).await.ok();
    let (writable, email) = props
        .map(|p| {
            let d = glib::VariantDict::new(Some(&p.child_value(0)));
            (d.lookup::<bool>("Writable").ok().flatten().unwrap_or(false), d.lookup::<String>("CalEmailAddress").ok().flatten().unwrap_or_default())
        })
        .unwrap_or((false, String::new()));
    // Test builds: the calendar on this phone gets an address, as an account's calendar has.
    let email = crate::test_env_os("DATECTRL_TEST_EMAIL").and_then(|v| v.into_string().ok()).unwrap_or(email);
    let Ok(v) = call(&bus, &path, CAL_IFACE, "GetObjectList", Some(("#t",).to_variant())).await else { return };
    let Some((objects,)) = v.get::<(Vec<String>,)>() else { return };
    let comps: Vec<ics::Component> = objects.iter().filter_map(|o| ics::parse_one(o)).flat_map(|c| if c.name == "VCALENDAR" { c.children } else { vec![c] }).filter(|c| c.name == "VEVENT").collect();
    // Time zones the phone doesn't know by name: ask the calendar for its VTIMEZONE.
    let mut vtz = S.with(|s| s.borrow().cals.iter().find(|c| c.info.uid == uid).map(|c| c.vtz.clone()).unwrap_or_default());
    let mut tzids: Vec<String> = comps.iter().flat_map(|c| c.props.iter().filter_map(|p| p.param("TZID").map(str::to_string))).collect();
    tzids.sort();
    tzids.dedup();
    for t in tzids {
        if vtz.contains_key(&t) || crate::cal::time::known(&t).is_some() {
            continue;
        }
        if let Ok(r) = call(&bus, &path, CAL_IFACE, "GetTimezone", Some((t.as_str(),).to_variant())).await {
            if let Some((text,)) = r.get::<(String,)>() {
                if let Some(v) = ics::parse_one(&text).and_then(|c| VTimezone::from_component(&c)) {
                    vtz.insert(t.clone(), v);
                }
            }
        }
    }
    let zones = Zones { vtz: &vtz, local: Zone::local() };
    let events: Vec<Event> = comps.into_iter().filter_map(|c| event::read(uid, c, &zones)).collect();
    S.with(|s| {
        if let Some(c) = s.borrow_mut().cals.iter_mut().find(|c| c.info.uid == uid) {
            c.info.writable = writable && c.info.backend != "contacts" && c.info.backend != "weather";
            c.info.email = email;
            c.events = Rc::new(events);
            c.vtz = vtz;
        }
    });
}

/// Reloads everything now (pull to refresh, "Try again").
pub async fn refresh() {
    reload_sources().await;
    let uids: Vec<String> = S.with(|s| s.borrow().cals.iter().map(|c| c.info.uid.clone()).collect());
    for u in uids {
        let opened = S.with(|s| s.borrow().cals.iter().any(|c| c.info.uid == u && c.obj.is_some()));
        if opened {
            load(&u).await;
        } else {
            open(&u).await;
        }
    }
    emit(Ev::Data);
}

// ---------- Reading ----------

pub fn calendars() -> Vec<CalendarInfo> {
    S.with(|s| s.borrow().cals.iter().map(|c| c.info.clone()).collect())
}

pub fn calendar(uid: &str) -> Option<CalendarInfo> {
    S.with(|s| s.borrow().cals.iter().find(|c| c.info.uid == uid).map(|c| c.info.clone()))
}

/// The events of one calendar (all of them).
pub fn events_of(uid: &str) -> Rc<Vec<Event>> {
    S.with(|s| s.borrow().cals.iter().find(|c| c.info.uid == uid).map(|c| c.events.clone()).unwrap_or_default())
}

/// Every occurrence between [from] and [to] in visible calendars, sorted by start.
pub fn instances(from: i64, to: i64) -> Vec<Instance> {
    instances_in(from, to, true)
}

pub fn instances_in(from: i64, to: i64, visible_only: bool) -> Vec<Instance> {
    let cals: Vec<(CalendarInfo, Rc<Vec<Event>>)> = S.with(|s| s.borrow().cals.iter().filter(|c| c.info.visible || !visible_only).map(|c| (c.info.clone(), c.events.clone())).collect());
    let mut out = vec![];
    for (info, evs) in cals {
        event::instances(&evs, &info, from, to, &mut out);
    }
    event::sort(&mut out);
    out
}

/// Occurrences on the days [first] ..= [last] in the phone's zone (all-day events by their date).
pub fn instances_for_days(first: Date, last: Date) -> Vec<Instance> {
    let z = Zone::local();
    let from = z.to_ms(first.add_days(-1).start());
    let to = z.to_ms(last.add_days(2).start());
    instances(from, to).into_iter().filter(|i| i.last_day(&z) >= first && i.first_day(&z) <= last).collect()
}

/// Events in visible calendars whose title, place or description contains [q] (any case), from
/// any time. Newest start first, at most [limit].
pub fn search(q: &str, limit: usize) -> Vec<Instance> {
    let q = q.trim().to_lowercase();
    if q.is_empty() {
        return vec![];
    }
    let cals: Vec<(CalendarInfo, Rc<Vec<Event>>)> = S.with(|s| s.borrow().cals.iter().filter(|c| c.info.visible).map(|c| (c.info.clone(), c.events.clone())).collect());
    let mut out = vec![];
    for (info, evs) in cals {
        for e in evs.iter() {
            if e.cancelled {
                continue;
            }
            if e.title.to_lowercase().contains(&q) || e.location.to_lowercase().contains(&q) || e.description.to_lowercase().contains(&q) {
                out.push(Instance {
                    r: e.r.clone(),
                    begin: e.start,
                    end: e.end,
                    title: e.title.clone(),
                    location: e.location.clone(),
                    all_day: e.all_day,
                    color: info.color,
                    declined: event::declined(e, &info.email),
                    repeating: e.repeating(),
                });
            }
        }
    }
    out.sort_by(|a, b| b.begin.cmp(&a.begin));
    out.truncate(limit);
    out
}

pub fn event(r: &EventRef) -> Option<Event> {
    S.with(|s| s.borrow().cals.iter().find(|c| c.info.uid == r.cal).and_then(|c| c.events.iter().find(|e| e.r.uid == r.uid && e.r.rid == r.rid).cloned()))
}

/// Where the occurrence of [r] at [begin] is now ([crate::cal::event::now_at]).
pub fn now_at(r: &EventRef, begin: i64) -> Option<(EventRef, i64, i64)> {
    S.with(|s| s.borrow().cals.iter().find(|c| c.info.uid == r.cal).map(|c| crate::cal::event::now_at(&c.events, &c.info, r, begin)))
}

/// The series of a changed occurrence (or the event itself).
pub fn series(r: &EventRef) -> Option<Event> {
    event(&EventRef { rid: String::new(), ..r.clone() })
}

/// How many events a calendar has (for "Delete calendar").
pub fn event_count(uid: &str) -> usize {
    events_of(uid).iter().filter(|e| e.r.rid.is_empty()).count()
}

// ---------- Writing events ----------

fn cal_obj(uid: &str) -> Option<(String, String)> {
    S.with(|s| s.borrow().cals.iter().find(|c| c.info.uid == uid).and_then(|c| c.obj.clone()))
}

/// Adds the VTIMEZONEs a component needs (zones from the phone's tz database).
async fn add_zones(cal: &str, c: &ics::Component) {
    let Some((path, bus)) = cal_obj(cal) else { return };
    let mut ids: Vec<String> = c.props.iter().filter_map(|p| p.param("TZID").map(str::to_string)).collect();
    ids.sort();
    ids.dedup();
    for id in ids {
        if let Some(vt) = crate::cal::icsfile::vtimezone(&id, 1970) {
            let _ = call(&bus, &path, CAL_IFACE, "AddTimezone", Some((vt.to_ical(),).to_variant())).await;
        }
    }
}

/// Adds events; returns their UIDs.
pub async fn create(cal: &str, comps: &[ics::Component]) -> Result<Vec<String>, glib::Error> {
    let Some((path, bus)) = cal_obj(cal) else { return Err(glib::Error::new(gio::IOErrorEnum::NotFound, "calendar")) };
    for c in comps {
        add_zones(cal, c).await;
    }
    let texts: Vec<String> = comps.iter().map(|c| c.to_ical()).collect();
    let r = call(&bus, &path, CAL_IFACE, "CreateObjects", Some((texts, 0u32).to_variant())).await?;
    load(cal).await;
    emit(Ev::Data);
    Ok(r.get::<(Vec<String>,)>().map(|(v,)| v).unwrap_or_default())
}

/// Imports one event with its changed occurrences, without reloading (call [finish_import]).
pub async fn import_one(cal: &str, master: &ics::Component, overrides: &[ics::Component]) -> bool {
    let Some((path, bus)) = cal_obj(cal) else { return false };
    add_zones(cal, master).await;
    if call(&bus, &path, CAL_IFACE, "CreateObjects", Some((vec![master.to_ical()], 0u32).to_variant())).await.is_err() {
        return false;
    }
    for o in overrides {
        let _ = call(&bus, &path, CAL_IFACE, "ModifyObjects", Some((vec![o.to_ical()], "this", 0u32).to_variant())).await;
    }
    true
}

pub async fn finish_import(cal: &str) {
    load(cal).await;
    emit(Ev::Data);
}

/// Changes events; [scope] "all" (the whole series) or "this" (one occurrence).
pub async fn modify(cal: &str, comps: &[ics::Component], scope: &str) -> Result<(), glib::Error> {
    let Some((path, bus)) = cal_obj(cal) else { return Err(glib::Error::new(gio::IOErrorEnum::NotFound, "calendar")) };
    for c in comps {
        add_zones(cal, c).await;
    }
    let texts: Vec<String> = comps.iter().map(|c| c.to_ical()).collect();
    call(&bus, &path, CAL_IFACE, "ModifyObjects", Some((texts, scope, 0u32).to_variant())).await?;
    load(cal).await;
    emit(Ev::Data);
    Ok(())
}

/// Removes events: (uid, rid) pairs; [scope] "all" or "this".
pub async fn remove(cal: &str, ids: Vec<(String, String)>, scope: &str) -> Result<(), glib::Error> {
    let Some((path, bus)) = cal_obj(cal) else { return Err(glib::Error::new(gio::IOErrorEnum::NotFound, "calendar")) };
    call(&bus, &path, CAL_IFACE, "RemoveObjects", Some((ids, scope, 0u32).to_variant())).await?;
    load(cal).await;
    emit(Ev::Data);
    Ok(())
}

// ---------- Calendars ----------

/// Shows or hides a calendar (its "Selected" flag, shared with GNOME Calendar).
pub fn set_visible(uid: &str, visible: bool) {
    let Some((path, data, ok)) = S.with(|s| {
        let mut s = s.borrow_mut();
        let c = s.cals.iter_mut().find(|c| c.info.uid == uid)?;
        c.info.visible = visible;
        Some((c.source_path.clone(), c.data.clone(), c.can_write_source))
    }) else {
        return;
    };
    emit(Ev::Data);
    if !ok {
        return;
    }
    let k = keyfile(&data);
    k.set_boolean("Calendar", "Selected", visible);
    let text = k.to_data().to_string();
    glib::MainContext::default().spawn_local(async move {
        let bus = S.with(|s| s.borrow().sources_bus.clone());
        let _ = call(&bus, &path, "org.gnome.evolution.dataserver.Source.Writable", "Write", Some((text,).to_variant())).await;
    });
}

fn new_source_uid() -> String {
    use rand::RngCore;
    let mut b = [0u8; 10];
    rand::thread_rng().fill_bytes(&mut b);
    format!("datectrl-{}", b.iter().map(|x| format!("{x:02x}")).collect::<String>())
}

async fn create_source(uid: &str, data: String) -> bool {
    let bus = S.with(|s| s.borrow().sources_bus.clone());
    let map: HashMap<String, String> = HashMap::from([(uid.to_string(), data)]);
    if call(&bus, SM_PATH, "org.gnome.evolution.dataserver.SourceManager", "CreateSources", Some((map,).to_variant())).await.is_err() {
        return false;
    }
    // The registry announces it; wait for it to show up here, opened.
    for _ in 0..50 {
        reload_sources().await;
        if S.with(|s| s.borrow().cals.iter().any(|c| c.info.uid == uid && c.obj.is_some())) {
            emit(Ev::Data);
            return true;
        }
        glib::timeout_future(std::time::Duration::from_millis(100)).await;
    }
    emit(Ev::Data);
    S.with(|s| s.borrow().cals.iter().any(|c| c.info.uid == uid))
}

/// A new calendar only on this phone. Returns its UID.
pub async fn create_local(name: &str, color: u32) -> Option<String> {
    let uid = new_source_uid();
    let k = glib::KeyFile::new();
    k.set_string("Data Source", "DisplayName", name);
    k.set_boolean("Data Source", "Enabled", true);
    k.set_string("Data Source", "Parent", "local-stub");
    k.set_string("Calendar", "BackendName", "local");
    k.set_string("Calendar", "Color", &color_text(color));
    k.set_boolean("Calendar", "Selected", true);
    create_source(&uid, k.to_data().to_string()).await.then_some(uid)
}

/// Subscribes to a calendar on the web (a webcal/https .ics link). EDS downloads and refreshes it;
/// DateCtrl itself never goes online.
pub async fn subscribe(url: &str, name: &str, color: u32) -> Option<String> {
    let u = url.trim();
    let u = u.strip_prefix("webcals://").map(|r| format!("https://{r}")).or_else(|| u.strip_prefix("webcal://").map(|r| format!("https://{r}"))).unwrap_or_else(|| u.to_string());
    let parsed = glib::Uri::parse(&u, glib::UriFlags::NONE).ok()?;
    let scheme = parsed.scheme().to_lowercase();
    if scheme != "https" && scheme != "http" {
        return None;
    }
    let host = parsed.host()?.to_string();
    let port = if parsed.port() > 0 { parsed.port() } else if scheme == "https" { 443 } else { 80 };
    let uid = new_source_uid();
    let k = glib::KeyFile::new();
    k.set_string("Data Source", "DisplayName", name);
    k.set_boolean("Data Source", "Enabled", true);
    k.set_string("Data Source", "Parent", "webcal-stub");
    k.set_string("Calendar", "BackendName", "webcal");
    k.set_string("Calendar", "Color", &color_text(color));
    k.set_boolean("Calendar", "Selected", true);
    k.set_string("Authentication", "Host", &host);
    k.set_string("Authentication", "Method", "none");
    k.set_integer("Authentication", "Port", port);
    k.set_string("Authentication", "User", "");
    k.set_string("Security", "Method", if scheme == "https" { "tls" } else { "none" });
    k.set_string("WebDAV Backend", "ResourcePath", parsed.path().as_str());
    k.set_string("WebDAV Backend", "ResourceQuery", parsed.query().map(|q| q.to_string()).unwrap_or_default().as_str());
    k.set_boolean("Refresh", "Enabled", true);
    k.set_integer("Refresh", "IntervalMinutes", 60);
    k.set_boolean("Offline", "StaySynchronized", true);
    create_source(&uid, k.to_data().to_string()).await.then_some(uid)
}

/// Renames or recolours a calendar on this phone.
pub async fn change_local(uid: &str, name: &str, color: u32) -> bool {
    let Some((path, data, ok)) = S.with(|s| s.borrow().cals.iter().find(|c| c.info.uid == uid).map(|c| (c.source_path.clone(), c.data.clone(), c.can_write_source))) else { return false };
    if !ok {
        return false;
    }
    let k = keyfile(&data);
    // Translated names of built-in calendars would win over the new one.
    if let Ok(keys) = k.keys("Data Source") {
        for key in keys.iter() {
            if key.as_str().starts_with("DisplayName[") {
                let _ = k.remove_key("Data Source", key.as_str());
            }
        }
    }
    k.set_string("Data Source", "DisplayName", name);
    k.set_string("Calendar", "Color", &color_text(color));
    let bus = S.with(|s| s.borrow().sources_bus.clone());
    let r = call(&bus, &path, "org.gnome.evolution.dataserver.Source.Writable", "Write", Some((k.to_data().to_string(),).to_variant())).await.is_ok();
    reload_sources().await;
    emit(Ev::Data);
    r
}

/// Whether a calendar can be deleted here (calendars on this phone, and web subscriptions).
pub fn removable(uid: &str) -> bool {
    S.with(|s| s.borrow().cals.iter().any(|c| c.info.uid == uid && c.removable))
}

/// Deletes a calendar with all its events.
pub async fn delete_calendar(uid: &str) -> bool {
    let Some(path) = S.with(|s| s.borrow().cals.iter().find(|c| c.info.uid == uid && c.removable).map(|c| c.source_path.clone())) else { return false };
    let bus = S.with(|s| s.borrow().sources_bus.clone());
    let r = call(&bus, &path, "org.gnome.evolution.dataserver.Source.Removable", "Remove", None).await.is_ok();
    if r {
        S.with(|s| s.borrow_mut().cals.retain(|c| c.info.uid != uid));
    }
    reload_sources().await;
    emit(Ev::Data);
    r
}

