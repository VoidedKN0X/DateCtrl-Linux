// SPDX-License-Identifier: GPL-3.0-only
//! The hours of a week or a day: lines, the time beside each, the events as children at their own
//! place, and a line for now. GTK has no such grid.

use std::cell::{Cell, RefCell};

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, graphene, pango};

use crate::cal::daylayout::{Block, DAY_MINUTES};

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct TimeGrid {
        pub days: Cell<i32>,
        /// Height of an hour, and the width of the times on the left.
        pub hour: Cell<i32>,
        pub gutter: Cell<i32>,
        pub times: RefCell<Vec<pango::Layout>>,
        pub blocks: RefCell<Vec<(gtk::Widget, i32, Block)>>,
        /// The line for now, and the day it is on.
        pub now: RefCell<Option<(gtk::Widget, i32)>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for TimeGrid {
        const NAME: &'static str = "DateTimeGrid";
        type Type = super::TimeGrid;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for TimeGrid {
        fn dispose(&self) {
            while let Some(c) = self.obj().first_child() {
                c.unparent();
            }
        }
    }

    impl WidgetImpl for TimeGrid {
        fn measure(&self, orientation: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            // The children have no say in the size, but GTK wants them measured before they get a place.
            for (w, _, _) in self.blocks.borrow().iter() {
                w.measure(orientation, -1);
            }
            if let Some((w, _)) = self.now.borrow().as_ref() {
                w.measure(orientation, -1);
            }
            let n = if orientation == gtk::Orientation::Vertical { self.hour.get() * 24 + 1 } else { self.gutter.get() + self.days.get() * 24 };
            (n, n, -1, -1)
        }

        fn size_allocate(&self, width: i32, _: i32, _: i32) {
            let y = |minutes: i32| minutes * self.hour.get() / 60;
            let place = |w: &gtk::Widget, x: i32, y: i32, width: i32, height: i32| {
                let min = (w.measure(gtk::Orientation::Horizontal, -1).0, w.measure(gtk::Orientation::Vertical, -1).0);
                w.size_allocate(&gtk::Allocation::new(x, y, width.max(min.0), height.max(min.1)), -1);
            };
            for (w, day, b) in self.blocks.borrow().iter() {
                let (left, right) = (self.x(*day, width), self.x(day + 1, width));
                let part = |c: usize| left + ((right - left) as i64 * c as i64 / b.columns as i64) as i32;
                let (x0, x1) = (part(b.column), part(b.column + 1));
                place(w, x0 + 1, y(b.from) + 1, x1 - x0 - 2, y(b.to) - y(b.from) - 2);
            }
            if let Some((w, day)) = self.now.borrow().as_ref() {
                let now = crate::cal::time::Zone::local().local_at(crate::cal::time::now_ms());
                let at = y((now.hour() * 60 + now.minute()) as i32);
                place(w, self.x(*day, width) - 4, at - 4, self.x(day + 1, width) - self.x(*day, width) + 4, 8);
            }
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let obj = self.obj();
            let (width, hour) = (obj.width(), self.hour.get());
            let mut line = obj.color();
            line.set_alpha(0.12);
            let left = self.gutter.get();
            for h in 0..=24 {
                snapshot.append_color(&line, &graphene::Rect::new(left as f32, (h * hour) as f32, (width - left) as f32, 1.0));
            }
            if self.days.get() > 1 {
                for d in 0..=self.days.get() {
                    snapshot.append_color(&line, &graphene::Rect::new((self.x(d, width) - (d == self.days.get()) as i32) as f32, 0.0, 1.0, (hour * 24) as f32));
                }
            }
            let mut text: gdk::RGBA = obj.color();
            text.set_alpha(0.62);
            for (i, l) in self.times.borrow().iter().enumerate() {
                let (w, h) = l.pixel_size();
                snapshot.save();
                snapshot.translate(&graphene::Point::new((left - 6 - w) as f32, ((i as i32 + 1) * hour - h / 2) as f32));
                snapshot.append_layout(l, &text);
                snapshot.restore();
            }
            self.parent_snapshot(snapshot);
        }
    }

    impl TimeGrid {
        /// Where day [d] starts.
        pub fn x(&self, d: i32, width: i32) -> i32 {
            let left = self.gutter.get();
            left + (width - left) * d / self.days.get().max(1)
        }
    }
}

glib::wrapper! {
    pub struct TimeGrid(ObjectSubclass<imp::TimeGrid>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl TimeGrid {
    pub fn new(days: i32, hour: i32, gutter: i32) -> TimeGrid {
        let g: TimeGrid = glib::Object::new();
        g.set_css_classes(&["time-grid"]);
        let i = g.imp();
        i.days.set(days);
        i.hour.set(hour);
        i.gutter.set(gutter);
        i.times.replace(
            (1..24)
                .map(|h| {
                    let l = g.create_pango_layout(Some(&crate::fmt::hour(h)));
                    let mut font = pango::FontDescription::from_string("monospace");
                    // It grows with the text size only as far as its place allows.
                    font.set_absolute_size((10.0 * super::time::scale()).min(15.0) * pango::SCALE as f64);
                    l.set_font_description(Some(&font));
                    l
                })
                .collect(),
        );
        g
    }

    /// Puts [w] at [b] on day [day].
    pub fn add(&self, w: &impl IsA<gtk::Widget>, day: i32, b: Block) {
        w.set_parent(self);
        self.imp().blocks.borrow_mut().push((w.clone().upcast(), day, b));
    }

    /// The line for now, on day [day]; it moves with every allocation.
    pub fn show_now(&self, day: i32) {
        let row = gtk::Box::builder().css_classes(["now-line"]).can_target(false).build();
        row.append(&gtk::Box::builder().css_classes(["now-dot"]).valign(gtk::Align::Center).build());
        row.append(&gtk::Box::builder().css_classes(["now-rule"]).valign(gtk::Align::Center).hexpand(true).build());
        row.set_parent(self);
        self.imp().now.replace(Some((row.upcast(), day)));
    }

    /// The day and the minute at a point.
    pub fn at(&self, x: f64, y: f64) -> Option<(i32, i32)> {
        let i = self.imp();
        let left = i.gutter.get() as f64;
        if x < left || x >= self.width() as f64 {
            return None;
        }
        let day = ((x - left) * i.days.get() as f64 / (self.width() as f64 - left)) as i32;
        Some((day.clamp(0, i.days.get() - 1), ((y * 60.0 / i.hour.get() as f64) as i32).clamp(0, DAY_MINUTES - 1)))
    }
}

mod clip {
    use super::*;

    /// Gives its child all the room it wants and shows what fits: text in a narrow event is cut at the
    /// edge, not refused.
    #[derive(Default)]
    pub struct Clip {
        /// Not higher than this (whole lines of text), 0 for no limit.
        pub height: Cell<i32>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Clip {
        const NAME: &'static str = "DateClip";
        type Type = super::Clip;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Clip {
        fn dispose(&self) {
            while let Some(c) = self.obj().first_child() {
                c.unparent();
            }
        }
    }

    impl WidgetImpl for Clip {
        fn measure(&self, orientation: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            let nat = self.obj().first_child().map_or(0, |c| c.measure(orientation, -1).1);
            let nat = if orientation == gtk::Orientation::Vertical && self.height.get() > 0 { self.height.get() } else { nat };
            (0, nat, -1, -1)
        }

        fn size_allocate(&self, width: i32, _: i32, _: i32) {
            if let Some(c) = self.obj().first_child() {
                let w = c.measure(gtk::Orientation::Horizontal, -1).0.max(width);
                let h = c.measure(gtk::Orientation::Vertical, w).1;
                c.size_allocate(&gtk::Allocation::new(0, 0, w, h), -1);
            }
        }
    }
}

glib::wrapper! {
    pub struct Clip(ObjectSubclass<clip::Clip>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Clip {
    pub fn new(child: &impl IsA<gtk::Widget>, height: i32) -> Clip {
        let c: Clip = glib::Object::new();
        c.imp().height.set(height);
        c.set_overflow(gtk::Overflow::Hidden);
        c.set_valign(gtk::Align::Start);
        child.set_parent(&c);
        c
    }
}

mod name {
    use super::*;
    use crate::cal::wordfit;

    /// An event's name in a narrow column: drawn for the width it gets (wordfit.rs), in letters a
    /// little smaller when that keeps a word whole.
    #[derive(Default)]
    pub struct Name {
        pub text: RefCell<String>,
        pub declined: Cell<bool>,
        /// Height of a line, and how many there is room for.
        pub line: Cell<i32>,
        pub most: Cell<i32>,
        /// The lines, laid out for a width and a font (the text size may change).
        pub laid: RefCell<Option<((i32, Option<pango::FontDescription>), Vec<pango::Layout>)>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Name {
        const NAME: &'static str = "DateEventName";
        type Type = super::Name;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Name {}

    impl WidgetImpl for Name {
        fn measure(&self, orientation: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            let n = if orientation == gtk::Orientation::Vertical { self.line.get() * self.most.get() } else { 0 };
            (0, n, -1, -1)
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let obj = self.obj();
            let width = obj.width();
            let key = (width, obj.pango_context().font_description());
            if self.laid.borrow().as_ref().is_none_or(|(k, _)| *k != key) {
                self.laid.replace(Some((key, self.lay_out(width))));
            }
            let laid = self.laid.borrow();
            let Some((_, lines)) = laid.as_ref() else { return };
            let (line, color) = (self.line.get(), obj.color());
            for (i, l) in lines.iter().enumerate() {
                snapshot.save();
                snapshot.translate(&graphene::Point::new(0.0, (i as i32 * line + (line - l.pixel_size().1) / 2) as f32));
                snapshot.append_layout(l, &color);
                snapshot.restore();
            }
        }
    }

    impl Name {
        fn lay_out(&self, width: i32) -> Vec<pango::Layout> {
            let obj = self.obj();
            let text = self.text.borrow();
            let probe = obj.create_pango_layout(None);
            let measure = |s: &str| {
                probe.set_text(s);
                probe.pixel_size().0
            };
            let one = self.most.get() <= 1;
            let mut font = obj.pango_context().font_description().unwrap_or_default();
            let size = font.size() as f64;
            let px = if font.is_size_absolute() { size } else { size * 96.0 / 72.0 } / pango::SCALE as f64;
            // Down to four fifths, but never smaller than nine pixels.
            let least = (9.0 / px.max(1.0)).clamp(0.8, 1.0);
            let by = wordfit::shrink(&text, width, one, least, &measure);
            if by < 1.0 {
                font.set_absolute_size((px * by * pango::SCALE as f64).floor());
                probe.set_font_description(Some(&font));
            }
            let lines = if one { vec![wordfit::cut(&text, width, &measure)] } else { wordfit::lines(&text, width, self.most.get() as usize, &measure) };
            lines
                .iter()
                .map(|s| {
                    let l = obj.create_pango_layout(Some(s));
                    if by < 1.0 {
                        l.set_font_description(Some(&font));
                    }
                    if self.declined.get() {
                        let a = pango::AttrList::new();
                        a.insert(pango::AttrInt::new_strikethrough(true));
                        l.set_attributes(Some(&a));
                    }
                    l
                })
                .collect()
        }
    }
}

glib::wrapper! {
    pub struct Name(ObjectSubclass<name::Name>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Name {
    pub fn new(text: &str, declined: bool, line: i32, most: i32) -> Name {
        let n: Name = glib::Object::new();
        let i = n.imp();
        i.text.replace(text.to_string());
        i.declined.set(declined);
        i.line.set(line);
        i.most.set(most);
        n.add_css_class("time-text-narrow");
        if declined {
            n.add_css_class("declined");
        }
        n.set_overflow(gtk::Overflow::Hidden);
        n.set_valign(gtk::Align::Start);
        n
    }
}
