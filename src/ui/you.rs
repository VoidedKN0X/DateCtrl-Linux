// SPDX-License-Identifier: GPL-3.0-only
//! You (YouScreen.kt), opened from the profile picture on every tab. DateCtrl has no accounts of
//! its own, so the card at the top is this phone. Then Settings, and the About section every Ctrl
//! app ends with.

use adw::prelude::*;

use crate::cal::store;
use crate::cal::time::{now_ms, DAY_MS};
use crate::i18n::{f, t};
use crate::ui::widgets::*;
use crate::ui::window::Window;

const SPONSOR_URL: &str = "https://github.com/sponsors/VoidedKN0X";
const REPO_URL: &str = "https://github.com/VoidedKN0X/DateCtrl-Linux";
const ISSUES_URL: &str = "https://github.com/VoidedKN0X/DateCtrl-Linux/issues";
const LICENCE_URL: &str = "https://www.gnu.org/licenses/gpl-3.0.html";

/// For checking screens on a device (DATECTRL_PAGE): you, settings, export, new, quickadd,
/// lockon, lockoff, event:<n> and edit:<n> (the n-th upcoming occurrence), import:<path>,
/// webcal:<url>, day:<YYYY-MM-DD>.
pub fn open_named(w: &Window, name: &str) {
    let nth = |s: &str| {
        let n = s.parse::<usize>().unwrap_or(0);
        store::instances(now_ms() - DAY_MS, now_ms() + 400 * DAY_MS).into_iter().nth(n)
    };
    match name {
        "you" => w.push(&page(w)),
        "settings" => w.push(&crate::ui::settings::page(w)),
        "settings-end" => {
            let p = crate::ui::settings::page(w);
            w.push(&p);
            // Scrolled to the bottom (privacy and security).
            gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                let mut c = p.first_child();
                while let Some(x) = c {
                    if let Ok(sc) = x.clone().downcast::<gtk::ScrolledWindow>() {
                        let a = sc.vadjustment();
                        a.set_value(a.upper());
                        return;
                    }
                    c = x.first_child().or_else(|| x.next_sibling());
                }
            });
        }
        "export" => w.push(&crate::ui::export::page(w, None)),
        "toast" => w.toast("A message that is long enough to wrap over two lines"),
        "lockon" => crate::ui::lock::enable(w),
        "lockoff" => crate::ui::lock::disable(w),
        "new" | "quickadd" => w.open_action(name),
        n => {
            let Some((what, rest)) = n.split_once(':') else { return };
            match what {
                "event" => {
                    if let Some(i) = nth(rest) {
                        w.push(&crate::ui::event::page(w, i.r.clone(), i.begin, i.end));
                    }
                }
                "edit" => {
                    if let Some(i) = nth(rest) {
                        crate::ui::edit::edit_event(w, i.r.clone(), i.begin);
                    }
                }
                "import" | "webcal" | "day" => w.open_action(n),
                "editor" => crate::ui::edit::test_dialog(w, rest),
                "calendar" => crate::ui::calendars::test_dialog(w, rest),
                _ => {}
            }
        }
    }
}

fn device_name() -> String {
    // The phone's name as the system knows it (hostnamectl's pretty name), else its model.
    let pretty = std::fs::read_to_string("/etc/machine-info").ok().and_then(|s| s.lines().find_map(|l| l.strip_prefix("PRETTY_HOSTNAME=").map(|v| v.trim_matches('"').to_string())));
    let model = std::fs::read_to_string("/proc/device-tree/model").ok().map(|s| s.trim_matches(char::from(0)).trim().to_string());
    pretty.filter(|s| !s.is_empty()).or(model.filter(|s| !s.is_empty())).unwrap_or_else(|| t("This phone").to_string())
}

pub fn page(win: &Window) -> adw::NavigationPage {
    let col = column();
    let card = hbox(16);
    card.set_margin_top(10);
    card.set_margin_bottom(14);
    card.set_margin_start(4);
    let tile = gtk::Box::builder().css_classes(["avatar-tile"]).hexpand(false).valign(gtk::Align::Center).build();
    let i = icon("phone-symbolic", 30, &[]);
    i.set_hexpand(true);
    tile.append(&i);
    card.append(&tile);
    let who = vbox(4);
    who.set_valign(gtk::Align::Center);
    who.append(&gtk::Label::builder().label(device_name()).xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).lines(2).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["title-2"]).build());
    who.append(&label(t("Offline · nothing leaves this phone"), &["mono", "dim-label"]));
    card.append(&who);
    col.append(&card);

    let g = group(Some(t("App")), None);
    let w = win.clone();
    g.add(&nav_row(t("Settings"), Some(t("Month view, new events, reminders and privacy")), Some("preferences-system-symbolic"), move || w.push(&crate::ui::settings::page(&w))));
    col.append(&g);

    let g = group(Some(t("About")), None);
    let w = win.clone();
    g.add(&nav_row(t("Report a bug"), Some(t("Found a problem or have an idea? Open an issue on GitHub")), Some("datectrl-bug-symbolic"), move || open_uri(w.widget(), ISSUES_URL)));
    let w = win.clone();
    g.add(&nav_row(t("Source code"), Some("github.com/VoidedKN0X/DateCtrl-Linux"), Some("datectrl-code-symbolic"), move || open_uri(w.widget(), REPO_URL)));
    let w = win.clone();
    let lic = action_row(t("Licence"), Some(t("GNU General Public License v3.0")), Some("datectrl-gavel-symbolic"), move || open_uri(w.widget(), LICENCE_URL));
    lic.add_suffix(&gtk::Label::builder().label("GPL-3.0").css_classes(["mono", "dim-label"]).build());
    g.add(&lic);
    col.append(&g);

    let foot = vbox(12);
    foot.set_margin_top(18);
    let w = win.clone();
    foot.append(&wide_button("datectrl-heart-symbolic", t("Support DateCtrl"), true, move || open_uri(w.widget(), SPONSOR_URL)));
    foot.append(&gtk::Label::builder().label(t("Google-free · Telemetry-free · arm64").to_uppercase()).justify(gtk::Justification::Center).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).css_classes(["footer-badges"]).build());
    foot.append(&gtk::Label::builder().label(f("DateCtrl {version} · VKNXWorks", &[("version", &env!("CARGO_PKG_VERSION"))])).justify(gtk::Justification::Center).wrap(true).css_classes(["mono", "dim-label"]).build());
    col.append(&foot);

    // A close button and a mono PROFILE label in the middle, like every Ctrl app's profile page.
    let tv = adw::ToolbarView::new();
    let bar = BackBar::with_icon("", "window-close-symbolic", t("Back"), None);
    bar.hb.set_title_widget(Some(&ctrl_label(t("Profile"))));
    tv.add_top_bar(&bar.hb);
    tv.set_content(Some(&scrolled(&col)));
    adw::NavigationPage::builder().title(t("You")).child(&tv).build()
}
