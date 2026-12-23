// SPDX-License-Identifier: GPL-3.0-only
//! Where events stand in the week and day views (DayLayout.kt): minutes from midnight, side by side
//! where they overlap.

use crate::cal::event::Instance;
use crate::cal::time::{Date, Zone};

pub const DAY_MINUTES: i32 = 24 * 60;
/// Shorter events are drawn this long, so there's something to read and tap.
pub const SHORTEST: i32 = 30;

/// An event's place in one day: minutes from midnight, and its column among events at the same time.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    /// Its place in the list the layout was made from.
    pub index: usize,
    pub from: i32,
    pub to: i32,
    pub column: usize,
    pub columns: usize,
}

fn is_on(e: &Instance, day: Date, z: &Zone) -> bool {
    e.first_day(z) <= day && e.last_day(z) >= day
}

/// Whether [e] fills all of [day]: it goes above the hours instead of between them.
pub fn fills_day(e: &Instance, day: Date, z: &Zone) -> bool {
    is_on(e, day, z) && (e.all_day || (e.begin <= z.to_ms(day.start()) && e.end >= z.to_ms(day.add_days(1).start())))
}

/// Minutes from midnight on the clock (so 9:00 stands at 9:00 too on days when the clock changes).
fn minute_of(ms: i64, day: Date, z: &Zone) -> i32 {
    let t = z.local_at(ms);
    match t.date.cmp(&day) {
        std::cmp::Ordering::Less => 0,
        std::cmp::Ordering::Greater => DAY_MINUTES,
        std::cmp::Ordering::Equal => (t.hour() * 60 + t.minute()) as i32,
    }
}

/// The timed events of [day]: each group of events that touch gets as many columns as it needs, and an
/// event takes the first column that's free.
pub fn of(events: &[Instance], day: Date, z: &Zone) -> Vec<Block> {
    let mut out: Vec<Block> = events
        .iter()
        .enumerate()
        .filter(|(_, e)| !e.all_day && is_on(e, day, z) && !fills_day(e, day, z))
        .map(|(index, e)| {
            let from = minute_of(e.begin, day, z).min(DAY_MINUTES - SHORTEST);
            Block { index, from, to: minute_of(e.end, day, z).clamp(from + SHORTEST, DAY_MINUTES), column: 0, columns: 1 }
        })
        .collect();
    out.sort_by_key(|b| (b.from, -b.to, b.index));
    let (mut group, mut ends) = (0, Vec::<i32>::new());
    for i in 0..=out.len() {
        let from = out.get(i).map(|b| b.from);
        if from.is_none_or(|f| ends.iter().all(|e| *e <= f)) {
            for b in &mut out[group..i] {
                b.columns = ends.len();
            }
            group = i;
            ends.clear();
        }
        let Some(from) = from else { break };
        let to = out[i].to;
        out[i].column = match ends.iter().position(|e| *e <= from) {
            Some(c) => {
                ends[c] = to;
                c
            }
            None => {
                ends.push(to);
                ends.len() - 1
            }
        };
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cal::event::EventRef;

    fn z() -> Zone {
        Zone::named("Europe/Brussels").unwrap()
    }
    fn day() -> Date {
        Date::new(2026, 11, 4).unwrap()
    }
    fn at(d: Date, h: u32, m: u32) -> i64 {
        z().to_ms(d.at(h, m))
    }
    fn ev(begin: i64, end: i64, all_day: bool) -> Instance {
        Instance { r: EventRef::from_key("a\u{1f}b\u{1f}").unwrap_or_else(|| panic!("key")), begin, end, title: "E".into(), location: String::new(), all_day, color: 0, declined: false, repeating: false }
    }
    fn times(b: &[Block]) -> Vec<(i32, i32)> {
        b.iter().map(|b| (b.from, b.to)).collect()
    }

    #[test]
    fn events_apart_keep_the_full_width() {
        let b = of(&[ev(at(day(), 9, 0), at(day(), 10, 0), false), ev(at(day(), 10, 0), at(day(), 11, 0), false)], day(), &z());
        assert_eq!(times(&b), [(540, 600), (600, 660)]);
        assert!(b.iter().all(|b| b.column == 0 && b.columns == 1));
    }

    #[test]
    fn overlapping_events_stand_side_by_side_and_reuse_a_free_column() {
        let d = day();
        let b = of(&[ev(at(d, 9, 0), at(d, 12, 0), false), ev(at(d, 9, 30), at(d, 10, 0), false), ev(at(d, 10, 0), at(d, 11, 0), false), ev(at(d, 14, 0), at(d, 15, 0), false)], d, &z());
        assert_eq!(b.iter().map(|b| (b.column, b.columns)).collect::<Vec<_>>(), [(0, 2), (1, 2), (1, 2), (0, 1)]);
    }

    #[test]
    fn a_short_event_is_at_least_half_an_hour_also_just_before_midnight() {
        let d = day();
        assert_eq!(times(&of(&[ev(at(d, 10, 0), at(d, 10, 5), false)], d, &z())), [(600, 630)]);
        assert_eq!(times(&of(&[ev(at(d, 23, 55), at(d, 23, 58), false)], d, &z())), [(1410, 1440)]);
    }

    #[test]
    fn an_event_across_midnight_goes_on_the_next_day() {
        let night = [ev(at(day(), 22, 0), at(day().add_days(1), 2, 0), false)];
        assert_eq!(times(&of(&night, day(), &z())), [(1320, 1440)]);
        assert_eq!(times(&of(&night, day().add_days(1), &z())), [(0, 120)]);
    }

    #[test]
    fn whole_days_go_above_the_hours() {
        let trip = ev(at(day().add_days(-1), 12, 0), at(day().add_days(1), 12, 0), false);
        let holiday = ev(day().utc_ms(), day().add_days(1).utc_ms(), true);
        assert!(of(&[trip.clone(), holiday.clone()], day(), &z()).is_empty());
        assert!(fills_day(&trip, day(), &z()) && fills_day(&holiday, day(), &z()));
        assert!(!fills_day(&trip, day().add_days(1), &z()) && !fills_day(&holiday, day().add_days(1), &z()));
    }

    #[test]
    fn the_clocks_own_time_counts_on_the_day_it_changes() {
        let d = Date::new(2026, 3, 29).unwrap();
        assert_eq!(times(&of(&[ev(at(d, 9, 0), at(d, 10, 0), false)], d, &z())), [(540, 600)]);
    }
}
