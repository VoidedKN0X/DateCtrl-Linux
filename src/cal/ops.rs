// SPDX-License-Identifier: GPL-3.0-only
//! Saving and deleting events (CalendarRepository.kt's writing half) on top of [store].

use crate::cal::event::{self, Draft, Event, EventRef};
use crate::cal::store;

/// Adds a new event; returns it, or None when the calendar refused it.
pub async fn insert(d: &Draft) -> Option<EventRef> {
    let c = event::build(d);
    let uid = c.value("UID").unwrap_or_default().to_string();
    let r = store::create(&d.cal, &[c]).await.ok()?;
    Some(EventRef { cal: d.cal.clone(), uid: r.into_iter().next().unwrap_or(uid), rid: String::new() })
}

/// Changes a whole event (every occurrence of a repeating one), or one changed occurrence.
pub async fn update(old: &Event, d: &Draft) -> bool {
    let mut c = old.comp.clone();
    event::apply(&mut c, d, old.rrule.as_deref());
    let scope = if old.r.rid.is_empty() { "all" } else { "this" };
    store::modify(&old.r.cal, &[c], scope).await.is_ok()
}

/// Changes one occurrence of a repeating event: its own VEVENT replaces the occurrence starting at
/// [occurrence] (Android's "exception").
pub async fn update_occurrence(series: &Event, occurrence: i64, d: &Draft) -> bool {
    let c = event::build_override(series, occurrence, d);
    store::modify(&series.r.cal, &[c], "this").await.is_ok()
}

/// Deletes a whole event (every occurrence).
pub async fn delete(e: &Event) -> bool {
    let ok = store::remove(&e.r.cal, vec![(e.r.uid.clone(), String::new())], "all").await.is_ok();
    if ok {
        crate::reminders::cancel_event(&e.r.cal, &e.r.uid, None);
    }
    ok
}

/// Removes one occurrence of a repeating event ([rid]: its RECURRENCE-ID), or a changed
/// occurrence (the occurrence stays away: EDS skips it in the series).
pub async fn delete_occurrence(cal: &str, uid: &str, rid: &str) -> bool {
    let ok = store::remove(cal, vec![(uid.to_string(), rid.to_string())], "this").await.is_ok();
    if ok {
        crate::reminders::cancel_event(cal, uid, Some(rid));
    }
    ok
}
