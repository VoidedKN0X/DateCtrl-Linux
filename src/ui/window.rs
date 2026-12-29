// SPDX-License-Identifier: GPL-3.0-only
//! The window (MainActivity.kt, AppRoot.kt): navigation, toasts, the app lock, the tabs, "Can't
//! reach your calendars", and what other apps, the command line and reminders ask for (Launch.kt).

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use crate::cal::event::EventRef;
use crate::cal::store;
use crate::cal::time::Date;
use crate::data::lock;
use crate::i18n::t;
use crate::ui::widgets::*;

#[derive(Clone)]
pub struct Window(Rc<Inner>);

struct Inner {
    win: adw::ApplicationWindow,
    nav: adw::NavigationView,
    toasts: adw::ToastOverlay,
    pending: RefCell<Vec<String>>,
    select_tab: RefCell<Option<Rc<dyn Fn(&str)>>>,
    /// The day picked in the month view (shared with "open this day" and new events).
    selected: RefCell<Date>,
    select_day: RefCell<Option<Rc<dyn Fn(Date)>>>,
}

thread_local! {
    static CURRENT: RefCell<Option<Window>> = const { RefCell::new(None) };
}

impl Window {
    pub fn new(app: &adw::Application) -> Self {
        let nav = adw::NavigationView::new();
        let toasts = adw::ToastOverlay::new();
        toasts.set_child(Some(&nav));
        let win = adw::ApplicationWindow::builder().application(app).title("DateCtrl").default_width(400).default_height(800).width_request(360).height_request(120).build();
        crate::ui::cover::install(&win, &toasts);
        crate::ui::widgets::watch_press(&win);
        // Typing in a question goes on when the window gets lower or is turned (calm.rs).
        crate::ui::calm::dialogs(&win);
        // A page scrolls by finger from a text that can be marked (touchtext.rs).
        crate::ui::touchtext::install(&win);
        crate::ui::inview::pages(&win);
        // Closed screens and dialogs are freed (release.rs).
        crate::ui::release::watch(&win, &nav);
        win.connect_close_request(|_| {
            // Reminders keep going without the window (bg.rs).
            lock::left_app();
            CURRENT.with(|c| c.replace(None));
            glib::Propagation::Proceed
        });
        win.connect_is_active_notify(|w| {
            let Some(me) = Window::current() else { return };
            if !w.is_active() {
                lock::left_app();
            } else {
                if lock::needs_unlock() {
                    me.show_lock();
                }
                crate::data::away::here();
            }
        });
        let today = crate::cal::time::Zone::local().today();
        let this = Self(Rc::new(Inner { win, nav, toasts, pending: RefCell::new(vec![]), select_tab: RefCell::new(None), selected: RefCell::new(today), select_day: RefCell::new(None) }));
        CURRENT.with(|c| c.replace(Some(this.clone())));
        this
    }

    pub fn current() -> Option<Window> {
        CURRENT.with(|c| c.borrow().clone())
    }
    pub fn present(&self) {
        // Locked before it's on the screen again, not once it is.
        if lock::enabled() && lock::needs_unlock() {
            self.show_lock();
        }
        self.0.win.present();
    }
    pub fn widget(&self) -> &adw::ApplicationWindow {
        &self.0.win
    }
    pub fn nav(&self) -> &adw::NavigationView {
        &self.0.nav
    }
    pub fn push(&self, p: &adw::NavigationPage) {
        self.0.nav.push(p);
    }
    pub fn pop(&self) {
        self.0.nav.pop();
    }
    /// Messages sit above the floating tab bar while the tabs show, not on it.
    fn lift_toasts(&self) {
        if self.0.nav.visible_page().and_then(|p| p.tag()).is_some_and(|t| t == "home") {
            self.0.toasts.add_css_class("above-bar");
        } else {
            self.0.toasts.remove_css_class("above-bar");
        }
    }
    pub fn toast(&self, text: &str) {
        // A long text wraps instead of being cut off ("No maps app on this phone can show the place").
        let toast = adw::Toast::new("");
        // Fewer characters a line when the text is large, or the message is measured wider than the screen,
        // too low for its lines, and the first and last line are cut off.
        let chars = (30.0 * 98304.0 / gtk::Settings::default().map_or(98304, |s| s.gtk_xft_dpi()).max(98304) as f64) as i32;
        let label = gtk::Label::builder().label(text).wrap(text.chars().count() as i32 > chars).wrap_mode(gtk::pango::WrapMode::WordChar).max_width_chars(chars).justify(gtk::Justification::Center).build();
        toast.set_custom_title(Some(&label));
        toast.set_timeout(4);
        self.lift_toasts();
        self.0.toasts.add_toast(toast);
    }
    pub fn set_select_tab(&self, f: Rc<dyn Fn(&str)>) {
        self.0.select_tab.replace(Some(f));
    }
    /// Back to the tabs, on [name] ("month", "agenda" or "calendars").
    pub fn select_tab(&self, name: &str) {
        if let Some(h) = self.0.nav.find_page("home") {
            self.0.nav.pop_to_page(&h);
        }
        let f = self.0.select_tab.borrow().clone();
        if let Some(f) = f {
            f(name);
        }
    }
    pub fn selected_day(&self) -> Date {
        *self.0.selected.borrow()
    }
    pub fn set_selected(&self, d: Date) {
        self.0.selected.replace(d);
    }
    pub fn set_select_day(&self, f: Rc<dyn Fn(Date)>) {
        self.0.select_day.replace(Some(f));
    }
    /// Picks a day in the month view (turning the page when needed).
    pub fn pick_day(&self, d: Date) {
        self.0.selected.replace(d);
        let f = self.0.select_day.borrow().clone();
        if let Some(f) = f {
            f(d);
        }
    }

    pub fn start(&self) {
        if lock::needs_unlock() {
            lock::lock();
        }
        self.show_main();
        if lock::enabled() && lock::is_locked() {
            self.show_lock();
        }
        crate::reminders::check();
        tell_unreadable(self.widget());
        let me = self.clone();
        crate::saved::on_failure(move || {
            let now = me.widget().is_visible() && !(crate::data::lock::enabled() && !crate::data::lock::is_open());
            if now {
                me.toast(crate::i18n::t("This couldn't be saved. Is this phone's storage full?"));
            }
            now
        });
        crate::saved::later();
    }

    /// The calendars finished loading (they load while the window opens).
    pub fn data_ready(&self) {
        if lock::enabled() && lock::is_locked() {
            let lock_page = self.0.nav.find_page("lock");
            self.show_main();
            if let Some(p) = lock_page {
                self.0.nav.push(&p);
            }
            return;
        }
        self.show_main();
    }

    pub fn show_main(&self) {
        self.0.select_tab.replace(None);
        self.0.select_day.replace(None);
        let root = if !store::ready() {
            loading_page()
        } else if store::failed() {
            unreachable_page(self)
        } else {
            crate::ui::home::page(self)
        };
        self.0.nav.replace(&[root]);
        self.run_pending();
    }

    pub fn show_lock(&self) {
        if crate::ui::cover::shown(&self.0.win) {
            return;
        }
        lock::lock();
        crate::ui::lock::lock_screen(self);
    }

    /// After unlocking.
    pub fn unlocked(&self) {
        self.run_pending();
    }

    /// "import:<path>", "webcal:<url>", "day:<date>", "event:<key>␞<begin>␞<end>", "uuid:…",
    /// "new", "quickadd", "add:<json>".
    pub fn open_action(&self, a: &str) {
        self.0.pending.borrow_mut().push(a.to_string());
        self.run_pending();
    }

    fn run_pending(&self) {
        if (lock::enabled() && lock::is_locked()) || !store::ready() || store::failed() {
            return;
        }
        let list = std::mem::take(&mut *self.0.pending.borrow_mut());
        for a in list {
            self.run_action(&a);
        }
    }

    fn run_action(&self, a: &str) {
        let (kind, rest) = a.split_once(':').unwrap_or((a, ""));
        match kind {
            "import" => {
                self.select_tab("calendars");
                self.push(&crate::ui::import::page(self, std::path::PathBuf::from(rest)));
            }
            "webcal" => crate::ui::calendars::subscribe(self, rest),
            "day" => {
                if let Some(d) = Date::parse_iso(rest) {
                    self.select_tab("month");
                    self.pick_day(d);
                }
            }
            "event" => {
                let mut p = rest.split('\u{1e}');
                let (Some(key), Some(b), Some(e)) = (p.next(), p.next().and_then(|x| x.parse().ok()), p.next().and_then(|x| x.parse().ok())) else { return };
                if let Some(r) = EventRef::from_key(key) {
                    self.push(&crate::ui::event::page(self, r, b, e));
                }
            }
            "uuid" => {
                // SOURCE:UID[:RID], as GNOME's calendar links name events.
                let mut p = rest.splitn(3, ':');
                if let (Some(cal), Some(uid)) = (p.next(), p.next()) {
                    let r = EventRef { cal: cal.to_string(), uid: uid.to_string(), rid: p.next().unwrap_or("").to_string() };
                    if let Some(e) = store::event(&r) {
                        self.push(&crate::ui::event::page(self, r, e.start, e.end));
                    } else {
                        self.toast(t("This event doesn't exist any more"));
                    }
                }
            }
            "new" => crate::ui::edit::new_event(self, self.selected_day()),
            "quickadd" => crate::ui::quick::open(self, None),
            "add" => {
                let map: std::collections::BTreeMap<String, String> = serde_json::from_str(rest).unwrap_or_default();
                crate::ui::edit::add_from(self, &map);
            }
            _ => {}
        }
    }
}

fn loading_page() -> adw::NavigationPage {
    let s = adw::Spinner::builder().width_request(32).height_request(32).halign(gtk::Align::Center).valign(gtk::Align::Center).build();
    adw::NavigationPage::builder().title("DateCtrl").child(&s).build()
}

/// Evolution Data Server can't be reached: nothing to show, nothing changed. Try again.
fn unreachable_page(win: &Window) -> adw::NavigationPage {
    let w = win.clone();
    let mv = message_view(
        "x-office-calendar-symbolic",
        t("Can't reach your calendars"),
        Some(t("DateCtrl reads your events from the phone's calendar storage (Evolution Data Server), and it isn't answering. Nothing has been changed. Try again; restarting the phone can help too.")),
        Some((t("Try again"), Box::new(move || {
            let w2 = w.clone();
            glib::MainContext::default().spawn_local(async move {
                store::refresh().await;
                w2.show_main();
            });
        }))),
    );
    adw::NavigationPage::builder().title("DateCtrl").child(&mv).build()
}

/// Says once what of the app's own files couldn't be read.
pub fn tell_unreadable(win: &impl IsA<gtk::Widget>) {
    // Behind the app lock the note stays where it is: unlocking calls this again.
    if win.as_ref().downcast_ref::<adw::ApplicationWindow>().is_some_and(crate::ui::cover::shown) {
        return;
    }
    crate::ui::unreadable::tell(win, &[
        (crate::reminders::path(), t("Snoozed reminders: some may be missing.")),
        (crate::data::settings::path(), t("Settings: some are back to what they were at the start. Check them.")),
        (crate::data::lock::lost_file(), t("App lock: what it saved was damaged, so the lock is off now. Set a PIN again.")),
    ]);
}
