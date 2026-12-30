// SPDX-License-Identifier: GPL-3.0-only
//! The Ctrl building blocks (Ctrl.kt, Ui.kt): grouped rows, switches, choices, cards, chips,
//! dialogs and bottom sheets, on libadwaita.

use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use crate::i18n::t;

pub fn label(text: &str, classes: &[&str]) -> gtk::Label {
    let l = gtk::Label::builder().label(text).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).xalign(0.0).build();
    for c in classes {
        l.add_css_class(c);
    }
    l
}

thread_local! {
    static WAITING: std::cell::RefCell<Vec<std::rc::Weak<dyn Fn()>>> = const { std::cell::RefCell::new(vec![]) };
    static PRESSED: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
    static ASKS_AGAIN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Sees when a finger or a mouse button goes down on the window and up again, and takes nothing.
pub fn watch_press(win: &impl IsA<gtk::Widget>) {
    use gtk::gdk::EventType::*;
    let c = gtk::EventControllerLegacy::new();
    c.set_propagation_phase(gtk::PropagationPhase::Capture);
    c.connect_event(|_, e| {
        match e.event_type() {
            ButtonPress | TouchBegin => PRESSED.set(Some(std::time::Instant::now())),
            ButtonRelease | TouchEnd | TouchCancel => {
                PRESSED.set(None);
                draw_waiting();
            }
            _ => {}
        }
        glib::Propagation::Proceed
    });
    win.add_controller(c);
}

/// What waited for the finger, once the click itself is dealt with. That takes a moment: a switch slides over
/// first and only then says that it was tapped, and one that is gone by then says nothing. 300 ms are enough for that.
fn draw_waiting() {
    glib::timeout_add_local_once(std::time::Duration::from_millis(300), || {
        for draw in WAITING.with(|l| l.take()) {
            if let Some(draw) = draw.upgrade() {
                after_press(&draw);
            }
        }
    });
}

/// `draw` as [after_press] runs it.
pub fn gently(draw: Rc<dyn Fn()>) -> Rc<dyn Fn()> {
    Rc::new(move || after_press(&draw))
}

/// A finger is on the window. (One that never went up, as far as the window saw, counts for 15 s.)
fn pressed() -> bool {
    PRESSED.get().is_some_and(|t| t.elapsed().as_secs() < 15)
}

/// Runs `draw`, which makes a page's cards anew: now, or as soon as no finger is down. (The button under the finger would go
/// with its card, and that tap did nothing.)
fn after_press(draw: &Rc<dyn Fn()>) {
    if !pressed() {
        return draw();
    }
    // (Its end missed, and nothing else to ask again: once more when the 15 s are over.)
    if !ASKS_AGAIN.replace(true) {
        glib::timeout_add_local_once(std::time::Duration::from_secs(15), || {
            ASKS_AGAIN.set(false);
            draw_waiting();
        });
    }
    let draw = Rc::downgrade(draw);
    WAITING.with(|l| {
        let mut l = l.borrow_mut();
        if !l.iter().any(|d| d.ptr_eq(&draw)) {
            l.push(draw);
        }
    });
}

/// `draw` as [gently] runs it, and not while the carousel `c` still glides to a page after a swipe: drawn anew there, it went
/// back to the middle and that swipe was lost.
pub fn when_still(c: &adw::Carousel, draw: Rc<dyn Fn()>) -> Rc<dyn Fn()> {
    let (c, waits) = (c.downgrade(), Rc::new(std::cell::Cell::new(false)));
    gently(Rc::new(move || {
        let Some(c) = c.upgrade() else { return };
        let still = |c: &adw::Carousel| !c.is_mapped() || (c.position() - 1.0).abs() < 0.01;
        if still(&c) {
            return draw();
        }
        if waits.replace(true) {
            return;
        }
        let (draw, waits, tries) = (draw.clone(), waits.clone(), std::cell::Cell::new(0));
        glib::timeout_add_local(std::time::Duration::from_millis(50), move || {
            // (A drag begun while it waits: the page isn't changed under the finger.)
            if pressed() {
                return glib::ControlFlow::Continue;
            }
            tries.set(tries.get() + 1);
            if !still(&c) && tries.get() < 60 {
                return glib::ControlFlow::Continue;
            }
            waits.set(false);
            draw();
            glib::ControlFlow::Break
        });
    }))
}

/// The three places of a carousel: before, now, after. They stay, only what is in them changes: with pages taken out and put
/// in, the carousel stood at the one before under the title of this one, and stayed there after a swipe.
pub fn three_places(c: &adw::Carousel) -> [adw::Bin; 3] {
    let places = [adw::Bin::new(), adw::Bin::new(), adw::Bin::new()];
    for p in &places {
        p.set_hexpand(true);
        c.append(p);
    }
    places
}

/// Goes to the place in the middle, then calls `done`. At the start (and under the lock screen) the carousel puts a scroll off
/// until it has been laid out, or forgets it: then its pages don't show until it is there. Pages on screen take it at once, and
/// stay. (A tick comes only while they are on screen.)
pub fn to_middle(c: &adw::Carousel, middle: &adw::Bin, done: impl Fn() + 'static) {
    let shows = c.is_mapped() && c.width() > 0 && c.opacity() > 0.0;
    if !shows {
        c.set_opacity(0.0);
    }
    c.scroll_to(middle, false);
    if shows && (c.position() - 1.0).abs() < 0.01 {
        // (Looked at again at the next frame, a drag begun by then was taken back.)
        return done();
    }
    let (tries, middle) = (std::cell::Cell::new(0), middle.clone());
    c.add_tick_callback(move |c, _| {
        tries.set(tries.get() + 1);
        let there = (shows || tries.get() > 1) && (c.position() - 1.0).abs() < 0.01;
        if !there && tries.get() <= 120 {
            c.scroll_to(&middle, false);
            return glib::ControlFlow::Continue;
        }
        c.set_opacity(1.0);
        done();
        glib::ControlFlow::Break
    });
}

pub fn vbox(spacing: i32) -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Vertical, spacing)
}

pub fn hbox(spacing: i32) -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Horizontal, spacing)
}

/// A page's scrolling column, clamped to a readable width, with room for the tab bar.
pub fn scrolled(child: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    let clamp = adw::Clamp::builder().maximum_size(640).child(child).build();
    gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).child(&clamp).build()
}

pub fn column() -> gtk::Box {
    let b = vbox(12);
    // Android's 20 gutter on both sides.
    b.set_margin_start(20);
    b.set_margin_end(20);
    b.set_margin_top(8);
    b.set_margin_bottom(24);
    b
}

pub fn clear(b: &gtk::Box) {
    // (The focus of what goes would move to the first button of the page, and the page would scroll there.)
    if let Some(root) = b.root().filter(|r| r.focus().is_some_and(|w| w.is_ancestor(b))) {
        root.set_focus(None::<&gtk::Widget>);
    }
    while let Some(c) = b.first_child() {
        b.remove(&c);
        // Rebuilt content goes for good once it isn't put back (its closures hold it, release.rs).
        crate::ui::release::removed(&c);
    }
}

/// A long heading goes over two lines (GTK's own cuts it off with "…").
fn wrap_title(w: &gtk::Widget) {
    let mut c = w.first_child();
    while let Some(ch) = c {
        match ch.downcast_ref::<gtk::Label>() {
            Some(l) if l.has_css_class("heading") => {
                l.set_ellipsize(gtk::pango::EllipsizeMode::None);
                l.set_wrap(true);
                l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
            }
            Some(_) => {}
            None => wrap_title(&ch),
        }
        c = ch.next_sibling();
    }
}

pub fn group(title: Option<&str>, footer: Option<&str>) -> adw::PreferencesGroup {
    let g = adw::PreferencesGroup::new();
    if let Some(t) = title {
        // CtrlSectionLabel: mono, upper case, in the muted tone.
        g.set_title(&glib::markup_escape_text(&t.to_uppercase()));
        wrap_title(g.upcast_ref());
    }
    g.add_css_class("ctrl-group");
    if let Some(f) = footer {
        let l = label(f, &["dim-label", "caption"]);
        l.set_margin_top(8);
        l.set_margin_start(16);
        l.set_margin_end(6);
        g.add(&l);
    }
    g
}

/// A row's icon in its small rounded tile (GroupRow: 36dp, 12dp corners, the raised tone).
pub fn row_tile(name: &str) -> gtk::Image {
    let i = gtk::Image::from_icon_name(name);
    i.add_css_class("row-tile");
    i.set_valign(gtk::Align::Center);
    i
}

fn row_icon(row: &adw::ActionRow, name: Option<&str>, class: Option<&str>) {
    if let Some(n) = name {
        let i = row_tile(n);
        if let Some(c) = class {
            i.add_css_class(c);
        }
        row.add_prefix(&i);
    }
}

/// A row: title, subtitle, optional icon; [on] makes it tappable (with a chevron when [chevron]).
pub fn row(title: &str, subtitle: Option<&str>, icon_name: Option<&str>) -> adw::ActionRow {
    let r = adw::ActionRow::builder().title(glib::markup_escape_text(title)).use_markup(true).build();
    r.set_title_lines(0);
    if let Some(s) = subtitle.filter(|s| !s.is_empty()) {
        r.set_subtitle(&glib::markup_escape_text(s));
        r.set_subtitle_lines(0);
    }
    row_icon(&r, icon_name, None);
    r
}

pub fn nav_row(title: &str, subtitle: Option<&str>, icon_name: Option<&str>, on: impl Fn() + 'static) -> adw::ActionRow {
    let r = row(title, subtitle, icon_name);
    r.set_activatable(true);
    r.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
    r.connect_activated(move |_| on());
    r
}

pub fn action_row(title: &str, subtitle: Option<&str>, icon_name: Option<&str>, on: impl Fn() + 'static) -> adw::ActionRow {
    let r = row(title, subtitle, icon_name);
    r.set_activatable(true);
    r.connect_activated(move |_| on());
    r
}

/// A switch row that only calls [on] when the user flips it (not when set from code).
pub fn switch_row(title: &str, subtitle: Option<&str>, icon_name: Option<&str>, active: bool, on: impl Fn(bool) + 'static) -> adw::SwitchRow {
    let r = adw::SwitchRow::builder().title(glib::markup_escape_text(title)).active(active).build();
    r.set_title_lines(0);
    if let Some(s) = subtitle.filter(|s| !s.is_empty()) {
        r.set_subtitle(&glib::markup_escape_text(s));
        r.set_subtitle_lines(0);
    }
    if let Some(n) = icon_name {
        r.add_prefix(&row_tile(n));
    }
    r.connect_active_notify(move |r| {
        if r.widget_name() != "quiet" {
            // A light tick when flipped, like the system switches (islandToggle).
            crate::app::haptic(if r.is_active() { crate::haptic::ON } else { crate::haptic::OFF });
            on(r.is_active());
        }
    });
    r
}

pub fn flat(text: &str, on: impl Fn(&gtk::Button) + 'static) -> gtk::Button {
    let b = gtk::Button::builder().label(text).css_classes(["flat"]).build();
    b.connect_clicked(on);
    b
}

/// The buttons of a question show their whole text, on two lines when it's long in large text.
fn whole_buttons(w: &gtk::Widget) {
    if let Some(l) = w.downcast_ref::<gtk::Button>().and_then(|b| b.child()).and_downcast::<gtk::Label>() {
        l.set_ellipsize(gtk::pango::EllipsizeMode::None);
        l.set_wrap(true);
        l.set_justify(gtk::Justification::Center);
        // (The dialog counts with one line: the room for a second one is asked for when its width is known.)
        l.add_tick_callback(|l, _| {
            if l.width() == 0 {
                return glib::ControlFlow::Continue;
            }
            l.set_height_request(-1); // (what was asked for a longer text)
            l.set_height_request(l.measure(gtk::Orientation::Vertical, l.width()).1);
            glib::ControlFlow::Break
        });
        return;
    }
    let mut c = w.first_child();
    while let Some(ch) = c {
        whole_buttons(&ch);
        c = ch.next_sibling();
    }
}

/// A confirmation dialog (ConfirmDialog in Ui.kt).
pub fn confirm(parent: &impl IsA<gtk::Widget>, title: &str, body: &str, confirm_label: &str, danger: bool, on: impl Fn() + 'static) {
    let d = adw::AlertDialog::new(Some(title), Some(body));
    d.add_responses(&[("cancel", t("Cancel")), ("ok", confirm_label)]);
    d.set_response_appearance("ok", if danger { adw::ResponseAppearance::Destructive } else { adw::ResponseAppearance::Suggested });
    d.set_default_response(Some("cancel"));
    d.connect_response(None, move |_, r| {
        if r == "ok" {
            on();
        }
    });
    d.connect_map(|d| whole_buttons(d.upcast_ref()));
    d.present(Some(parent));
    auto_respond(&d);
}

/// Opens a link in the browser (doesn't count as leaving for the app lock).
pub fn open_uri(parent: &impl IsA<gtk::Window>, uri: &str) {
    crate::data::lock::expect_return();
    gtk::UriLauncher::new(uri).launch(Some(parent), gtk::gio::Cancellable::NONE, |_| {});
}

/// For checking flows on a device: DATECTRL_AUTO=ok answers the next dialog with "ok" after 3 seconds.
pub fn auto_respond(d: &adw::AlertDialog) {
    if crate::test_env("DATECTRL_AUTO").as_deref() != Ok("ok") {
        return;
    }
    unsafe { std::env::remove_var("DATECTRL_AUTO") };
    let d = d.clone();
    glib::timeout_add_local_once(std::time::Duration::from_secs(3), move || {
        d.emit_by_name::<()>("response", &[&"ok"]);
        d.close();
    });
}

// ---------- More building blocks ----------

/// A big message in the middle of a page (MessageView): an icon tile, a title, a body and an
/// optional button.
pub fn message_view(icon_name: &str, title: &str, body: Option<&str>, action: Option<(&str, Box<dyn Fn()>)>) -> gtk::Box {
    let b = vbox(12);
    b.set_valign(gtk::Align::Center);
    b.set_halign(gtk::Align::Center);
    b.set_vexpand(true);
    b.set_margin_top(32);
    b.set_margin_bottom(32);
    b.set_margin_start(32);
    b.set_margin_end(32);
    let tile = gtk::Box::builder().css_classes(["message-tile"]).halign(gtk::Align::Center).build();
    let i = icon(icon_name, 30, &["dim-label"]);
    i.set_hexpand(true);
    tile.append(&i);
    b.append(&tile);
    let tl = gtk::Label::builder().label(title).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).justify(gtk::Justification::Center).max_width_chars(28).css_classes(["title-3"]).build();
    tl.set_margin_top(4);
    b.append(&tl);
    if let Some(body) = body {
        b.append(&gtk::Label::builder().label(body).wrap(true).justify(gtk::Justification::Center).max_width_chars(36).css_classes(["dim-label"]).build());
    }
    if let Some((l, on)) = action {
        let btn = gtk::Button::builder().label(l).css_classes(["pill", "suggested-action"]).halign(gtk::Align::Center).build();
        btn.connect_clicked(move |_| on());
        b.append(&btn);
    }
    b
}

/// An empty state that sits under other content (the month grid, the agenda's ring): no icon tile
/// and no stretching, so its button is on screen above the floating tab bar without scrolling.
pub fn message_inline(title: &str, body: Option<&str>, action: (&str, Box<dyn Fn()>)) -> gtk::Box {
    let b = vbox(10);
    b.set_halign(gtk::Align::Center);
    b.set_margin_top(8);
    b.set_margin_bottom(8);
    b.set_margin_start(24);
    b.set_margin_end(24);
    b.append(&gtk::Label::builder().label(title).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).justify(gtk::Justification::Center).max_width_chars(28).css_classes(["title-3"]).build());
    if let Some(body) = body {
        b.append(&gtk::Label::builder().label(body).wrap(true).justify(gtk::Justification::Center).max_width_chars(36).css_classes(["dim-label"]).build());
    }
    let (l, on) = action;
    let btn = gtk::Button::builder().label(l).css_classes(["pill", "suggested-action"]).halign(gtk::Align::Center).margin_top(4).build();
    crate::ui::fit::button(&btn);
    btn.connect_clicked(move |_| on());
    b.append(&btn);
    b
}

/// The top bar of a sheet: a long title goes over two lines (GTK's own cuts it off with "…").
pub fn sheet_bar(title: &str) -> adw::HeaderBar {
    let l = gtk::Label::builder().label(title).justify(gtk::Justification::Center).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).natural_wrap_mode(gtk::NaturalWrapMode::None).lines(2).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["heading"]).build();
    adw::HeaderBar::builder().title_widget(&crate::ui::title_slot::Slot::around(&l)).build()
}

/// How wide a sheet asks to be: 480, or the window where that's narrower. (Its height is measured at this width: at 480
/// on a phone the text took fewer lines than on the page, and the buttons stood on the edge of the screen.)
pub fn sheet_width(parent: &impl IsA<gtk::Widget>) -> i32 {
    match parent.as_ref().root().map_or(0, |r| r.width()) {
        w if w > 0 => w.min(480),
        _ => 480,
    }
}

/// Picks one of [options] in a bottom sheet (ChoiceSheet); the current one has a check mark.
pub fn choice_sheet<T: Clone + PartialEq + 'static>(parent: &impl IsA<gtk::Widget>, title: &str, options: Vec<(T, String)>, selected: Option<T>, on: impl Fn(T) + 'static) -> adw::Dialog {
    let list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).css_classes(["boxed-list"]).margin_start(12).margin_end(12).margin_bottom(16).build();
    let d = adw::Dialog::builder().content_width(sheet_width(parent)).title(title).build();
    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&sheet_bar(title));
    let sc = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).propagate_natural_height(true).max_content_height(560).child(&list).build();
    tv.set_content(Some(&sc));
    d.set_child(Some(&tv));
    let on = Rc::new(on);
    for (v, name) in options {
        let r = adw::ActionRow::builder().title(glib::markup_escape_text(&name)).activatable(true).build();
        r.set_title_lines(0);
        if selected.as_ref() == Some(&v) {
            r.add_suffix(&gtk::Image::from_icon_name("object-select-symbolic"));
        }
        let (d2, on) = (d.clone(), on.clone());
        r.connect_activated(move |_| {
            d2.close();
            on(v.clone());
        });
        list.append(&r);
    }
    d.present(Some(parent));
    d
}

/// A small, bold, spaced label above a group of things (CtrlLabel).
pub fn ctrl_label(text: &str) -> gtk::Label {
    let l = gtk::Label::builder().label(text.to_uppercase()).xalign(0.0).css_classes(["ctrl-label"]).build();
    l.set_wrap(true);
    l
}

pub fn icon(name: &str, size: i32, classes: &[&str]) -> gtk::Image {
    let i = gtk::Image::from_icon_name(name);
    i.set_pixel_size(size);
    for c in classes {
        i.add_css_class(c);
    }
    i
}

/// A square icon button (CtrlSquareButton): 44 px, a hairline border, a tooltip.
pub fn square_button(icon_name: &str, tooltip: &str, on: impl Fn() + 'static) -> gtk::Button {
    let b = gtk::Button::builder().icon_name(icon_name).tooltip_text(tooltip).css_classes(["square-button"]).valign(gtk::Align::Center).build();
    b.update_property(&[gtk::accessible::Property::Label(tooltip)]);
    b.connect_clicked(move |_| on());
    b
}

/// A full-width button with an icon and a label: [accent] for the main action, else outlined.
pub fn wide_button(icon_name: &str, text: &str, accent: bool, on: impl Fn() + 'static) -> gtk::Button {
    let content = adw::ButtonContent::builder().icon_name(icon_name).label(text).build();
    let b = gtk::Button::builder().child(&content).css_classes([if accent { "accent-button" } else { "outline-button" }]).build();
    crate::ui::fit::button(&b);
    b.connect_clicked(move |_| on());
    b
}

/// The buttons under a sheet, on the right; below each other where they don't fit beside each other (large text).
pub fn button_row() -> adw::WrapBox {
    adw::WrapBox::builder().child_spacing(8).line_spacing(8).align(1.0).build()
}

/// A small, muted note under a form (FieldNote).
pub fn note(text: &str) -> gtk::Label {
    let l = label(text, &["dim-label", "caption"]);
    l.set_margin_start(4);
    l.set_margin_end(4);
    l
}

// ---------- Screens ----------

/// The title of a top bar: up to three lines at large text, two else, then "…". A word that alone is wider than the room
/// the buttons leave gets smaller letters first, and breaks only when they'd be too small. `bar`: what stands in the bar.
pub fn title_fits(title: &gtk::Label, bar: &adw::HeaderBar) {
    fn fit(l: &gtk::Label, room: i32) {
        use gtk::pango::{AttrFloat, AttrList, EllipsizeMode, WrapMode};
        l.set_attributes(None);
        if room <= 0 {
            return;
        }
        l.set_lines(if gtk::Settings::default().is_some_and(|s| s.gtk_xft_dpi() > 98304) { 3 } else { 2 });
        l.set_ellipsize(EllipsizeMode::None);
        l.set_wrap_mode(WrapMode::Word);
        let mut scale = 1.0;
        for _ in 0..3 {
            let word = l.measure(gtk::Orientation::Horizontal, -1).0;
            if word <= room {
                break;
            }
            scale = f64::max(scale * room as f64 / word as f64 * 0.98, 0.65);
            let small = AttrList::new();
            small.insert(AttrFloat::new_scale(scale));
            l.set_attributes(Some(&small));
        }
        l.set_wrap_mode(WrapMode::WordChar);
        l.set_ellipsize(EllipsizeMode::End);
    }
    // (The bar's own padding, and the gaps between what stands in it.)
    fn beside(l: &gtk::Label, bar: &adw::HeaderBar) -> i32 {
        fn walk(w: &gtk::Widget, title: &gtk::Widget) -> i32 {
            if w == title || !w.is_visible() {
                return 0;
            }
            if w.is::<gtk::Button>() || w.is::<gtk::MenuButton>() {
                return w.measure(gtk::Orientation::Horizontal, -1).1 + 7;
            }
            let (mut sum, mut c) = (0, w.first_child());
            while let Some(x) = c {
                sum += walk(&x, title);
                c = x.next_sibling();
            }
            sum
        }
        walk(bar.upcast_ref(), l.upcast_ref()) + 40
    }
    let b = bar.downgrade();
    let again = move |l: &gtk::Label, width: i32| {
        if let Some(b) = b.upgrade().filter(|_| width > 0) {
            fit(l, width - beside(l, &b));
        }
    };
    let b2 = again.clone();
    crate::ui::fit::when_sized(title, move |l, width| again(l, width));
    title.connect_label_notify(move |l| {
        if l.is_mapped() {
            b2(l, l.root().map_or(0, |r| r.width()));
        }
    });
}

/// A sub screen's top bar (ScreenTopBar / CtrlBackBar): a 44 square back button with a thin edge, then
/// the title on the left (titleLarge) with an optional mono subtitle under it, and square actions on
/// the right (pack_end).
#[derive(Clone)]
pub struct BackBar {
    pub hb: adw::HeaderBar,
    pub back: gtk::Button,
    title: gtk::Label,
    subtitle: gtk::Label,
}

impl BackBar {
    /// [on_back]: None goes back a page (navigation.pop).
    pub fn new(title: &str, on_back: Option<Box<dyn Fn()>>) -> BackBar {
        Self::with_icon(title, "go-previous-symbolic", t("Back"), on_back)
    }

    pub fn with_icon(title: &str, icon_name: &str, tooltip: &str, on_back: Option<Box<dyn Fn()>>) -> BackBar {
        let hb = adw::HeaderBar::builder().show_back_button(false).show_start_title_buttons(false).show_end_title_buttons(false).css_classes(["ctrl-backbar"]).build();
        hb.set_title_widget(Some(&gtk::Box::new(gtk::Orientation::Horizontal, 0)));
        let back = gtk::Button::builder().icon_name(icon_name).tooltip_text(tooltip).css_classes(["square-button"]).valign(gtk::Align::Center).build();
        back.update_property(&[gtk::accessible::Property::Label(tooltip)]);
        match on_back {
            Some(f) => {
                back.connect_clicked(move |_| f());
            }
            None => back.set_action_name(Some("navigation.pop")),
        }
        hb.pack_start(&back);
        let tl = gtk::Label::builder().xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).natural_wrap_mode(gtk::NaturalWrapMode::None).lines(2).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["back-title"]).build();
        let sl = gtk::Label::builder().xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["back-sub"]).visible(false).build();
        let tb = vbox(0);
        tb.set_valign(gtk::Align::Center);
        tb.append(&tl);
        tb.append(&sl);
        hb.pack_start(&crate::ui::title_slot::Slot::around(&tb));
        title_fits(&tl, &hb);
        let me = BackBar { hb, back, title: tl, subtitle: sl };
        me.set_title(title);
        me
    }

    pub fn set_title(&self, text: &str) {
        self.title.set_label(text);
        self.title.set_visible(!text.is_empty());
    }

    #[allow(dead_code)]
    pub fn set_subtitle(&self, text: &str) {
        self.subtitle.set_label(text);
        self.subtitle.set_visible(!text.is_empty());
    }

    pub fn pack_end(&self, w: &impl IsA<gtk::Widget>) {
        self.hb.pack_end(w);
    }
}

/// A pushed screen (ScreenTopBar): back button, title, square action buttons on the right.
pub fn sub_page(title: &str, tag: &str, content: &impl IsA<gtk::Widget>, actions: Vec<gtk::Widget>) -> adw::NavigationPage {
    let tv = adw::ToolbarView::new();
    let bar = BackBar::new(title, None);
    for a in actions.into_iter().rev() {
        bar.pack_end(&a);
    }
    tv.add_top_bar(&bar.hb);
    tv.set_content(Some(content));
    adw::NavigationPage::builder().title(title).name(tag).child(&tv).build()
}

/// A boxed list of rows (Group), with an optional mono heading above and a note below.
pub fn list_group(title: Option<&str>, footer: Option<&str>) -> (gtk::Box, gtk::ListBox) {
    let b = vbox(8);
    if let Some(tl) = title {
        let l = ctrl_label(tl);
        l.set_margin_start(16);
        l.set_margin_top(10);
        b.append(&l);
    }
    let lb = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).css_classes(["boxed-list"]).build();
    b.append(&lb);
    if let Some(f) = footer {
        b.append(&note(f));
    }
    (b, lb)
}

/// The hero card (CtrlHeroCard): no box (Ctrl Tonal), a mono label row on top ([label] left, [meta]
/// right) and big content, all in the text colour.
pub fn hero_card(label_text: &str, meta: Option<&str>, content: &impl IsA<gtk::Widget>) -> gtk::Box {
    let b = vbox(12);
    b.add_css_class("hero-card");
    let top = hbox(8);
    let l = gtk::Label::builder().label(label_text).xalign(0.0).hexpand(true).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["mono-strong"]).build();
    top.append(&l);
    if let Some(m) = meta {
        top.append(&gtk::Label::builder().label(m).css_classes(["mono-strong"]).build());
    }
    b.append(&top);
    b.append(content);
    b
}

/// A page body: a clamped scrolling column. [build] fills it, and runs again when the logs or
/// settings change (keeping the scroll position).
pub fn live_column(build: impl Fn(&gtk::Box) + 'static) -> gtk::ScrolledWindow {
    let col = column();
    build(&col);
    let sc = scrolled(&col);
    let (c, s) = (col.clone(), sc.clone());
    let again = gently(Rc::new(move || {
        let v = s.vadjustment().value();
        clear(&c);
        build(&c);
        let s2 = s.clone();
        glib::idle_add_local_once(move || s2.vadjustment().set_value(v));
    }));
    for e in [crate::events::Event::Data, crate::events::Event::Settings] {
        let again = again.clone();
        crate::events::on(e, &col, move || again());
    }
    sc
}

/// A button with an icon and a label in the outline style (CtrlSecondaryButton).
pub fn secondary_button(text: &str, on: impl Fn() + 'static) -> gtk::Button {
    let b = gtk::Button::builder().label(text).css_classes(["outline-button"]).build();
    crate::ui::fit::button(&b);
    if let Some(l) = b.child().and_downcast::<gtk::Label>() {
        l.set_justify(gtk::Justification::Center);
    }
    b.connect_clicked(move |_| on());
    b
}

/// A text view without a scroller of its own only knows its own lines: while you type past the edge, its page stays where it
/// is and you no longer see what you write. So after each change you make, the page follows the line with the cursor, if that
/// is out of sight or under the floating tab bar.
pub fn follows_cursor(view: &gtk::TextView) {
    use gtk::prelude::*;
    let (view, asked) = (view.downgrade(), std::rc::Rc::new(std::cell::Cell::new(false)));
    let Some(buffer) = view.upgrade().map(|v| v.buffer()) else { return };
    // (Typing, Enter, deleting and pasting; not a text the app puts in.)
    buffer.connect_end_user_action(move |_| {
        let Some(v) = view.upgrade().filter(|v| v.has_focus() && !asked.replace(true)) else { return };
        // The text, and with it the page, gets its new height in the frames after this.
        let (asked, height, frames) = (asked.clone(), std::cell::Cell::new(-1.0), std::cell::Cell::new(0));
        v.add_tick_callback(move |v, _| {
            frames.set(frames.get() + 1);
            let page = v.ancestor(gtk::ScrolledWindow::static_type()).and_downcast::<gtk::ScrolledWindow>();
            let upper = page.as_ref().map_or(0.0, |p| p.vadjustment().upper());
            if frames.get() < 3 || (height.replace(upper) != upper && frames.get() < 12) {
                return gtk::glib::ControlFlow::Continue;
            }
            asked.set(false);
            if let Some(page) = page {
                line_in_sight(v, &page);
            }
            gtk::glib::ControlFlow::Break
        });
    });
}

fn line_in_sight(v: &gtk::TextView, page: &gtk::ScrolledWindow) {
    use gtk::prelude::*;
    let line = v.cursor_locations(None).0;
    let (x, y) = v.buffer_to_window_coords(gtk::TextWindowType::Widget, line.x(), line.y());
    let at = |w: &gtk::Widget, x: i32, y: i32| v.compute_point(w, &gtk::graphene::Point::new(x as f32, y as f32));
    let Some(top) = at(page.upcast_ref(), x, y).map(|p| f64::from(p.y())) else { return };
    let (a, bottom) = (page.vadjustment(), top + f64::from(line.height()));
    let room = a.page_size();
    // The tab bar lies over the middle of the end of the page.
    let covered = || {
        let root = v.root()?.upcast::<gtk::Widget>();
        let p = at(&root, v.width() / 2, y + line.height() / 2)?;
        let on = root.pick(f64::from(p.x()), f64::from(p.y()), gtk::PickFlags::INSENSITIVE)?;
        Some(on != *v.upcast_ref::<gtk::Widget>() && !on.is_ancestor(v) && !v.is_ancestor(&on))
    };
    let by = if top < 0.0 {
        top - 8.0
    } else if bottom > room {
        bottom + 8.0 - room
    } else if top > room / 2.0 && covered().unwrap_or(false) {
        (bottom + 96.0 - room).clamp(0.0, top)
    } else {
        return;
    };
    a.set_value(a.value() + by);
}

/// Smaller letters when the widest word of `l` is wider than `room`.
pub fn word_fits(l: &gtk::Label, room: i32) {
    l.set_attributes(None);
    l.set_wrap_mode(gtk::pango::WrapMode::Word);
    let mut scale = 1.0;
    for _ in 0..3 {
        let word = l.measure(gtk::Orientation::Horizontal, -1).0;
        if word <= room || room <= 0 {
            break;
        }
        scale = f64::max(scale * room as f64 / word as f64 * 0.98, 0.65);
        let small = gtk::pango::AttrList::new();
        small.insert(gtk::pango::AttrFloat::new_scale(scale));
        l.set_attributes(Some(&small));
    }
    l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
}
