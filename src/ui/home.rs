// SPDX-License-Identifier: GPL-3.0-only
//! The tabs on the floating glass tab bar (AppRoot.kt): Month, Agenda and Calendars. The profile
//! picture at the top right of every tab opens You (Settings and About).

use std::rc::Rc;

use adw::prelude::*;

use crate::i18n::t;
use crate::ui::widgets::*;
use crate::ui::window::Window;

/// The profile picture (ProfileButton): a person on a square tile, with the accent badge while
/// the app lock is on.
pub fn profile_button(win: &Window) -> gtk::Widget {
    let b = gtk::Button::builder().icon_name("avatar-default-symbolic").css_classes(["profile-button"]).tooltip_text(t("You")).valign(gtk::Align::Center).build();
    let w = win.clone();
    b.connect_clicked(move |_| w.push(&crate::ui::you::page(&w)));
    let o = gtk::Overlay::new();
    o.set_child(Some(&b));
    if crate::data::lock::enabled() {
        let badge = gtk::Box::builder().css_classes(["profile-badge"]).halign(gtk::Align::End).valign(gtk::Align::Start).can_target(false).build();
        o.add_overlay(&badge);
    }
    o.set_valign(gtk::Align::Center);
    o.upcast()
}

/// The top of a tab (TabTitle): the wordmark and the profile picture.
fn tab_bar(win: &Window) -> adw::HeaderBar {
    let h = adw::HeaderBar::builder().show_title(false).show_end_title_buttons(false).show_start_title_buttons(false).build();
    h.pack_start(&gtk::Label::builder().label("DateCtrl").css_classes(["wordmark"]).build());
    h.pack_end(&profile_button(win));
    h
}

/// The big title of a tab with an optional mono label above it and square buttons on the right.
pub fn tab_title(title: &str, label_text: Option<&str>, trailing: &[gtk::Button]) -> (gtk::Box, gtk::Label, Option<gtk::Label>) {
    let row = hbox(8);
    row.set_margin_start(4);
    row.set_margin_bottom(6);
    let b = vbox(6);
    b.set_hexpand(true);
    let l = label_text.map(|l| {
        let c = ctrl_label(l);
        b.append(&c);
        c
    });
    let tl = gtk::Label::builder().label(title).xalign(0.0).css_classes(["tab-title"]).wrap(true).build();
    b.append(&tl);
    row.append(&b);
    for btn in trailing {
        btn.set_valign(gtk::Align::End);
        row.append(btn);
    }
    (row, tl, l)
}

pub fn page(win: &Window) -> adw::NavigationPage {
    let stack = adw::ViewStack::new();
    let tabs = [("month", t("Month"), "x-office-calendar-symbolic"), ("agenda", t("Agenda"), "view-list-bullet-symbolic"), ("calendars", t("Calendars"), "datectrl-layers-symbolic")];
    let mut headers = vec![];
    for (name, title, icon_name) in tabs {
        let content: gtk::Widget = match name {
            "month" => crate::ui::month::view(win),
            "agenda" => crate::ui::agenda::view(win),
            _ => crate::ui::calendars::view(win),
        };
        content.add_css_class("tab-content");
        let header = tab_bar(win);
        let tv = adw::ToolbarView::new();
        tv.add_top_bar(&header);
        tv.set_content(Some(&content));
        stack.add_titled_with_icon(&tv, Some(name), title, icon_name);
        headers.push(header);
    }
    let switcher = adw::ViewSwitcher::builder().stack(&stack).policy(adw::ViewSwitcherPolicy::Narrow).build();
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    bar.add_css_class("ctrl-tabbar");
    bar.set_halign(gtk::Align::Center);
    bar.set_valign(gtk::Align::End);
    bar.append(&switcher);
    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(&stack));
    overlay.add_overlay(&bar);
    // Tablets and landscape: the tabs move to the header (Android's side rail).
    let wide = adw::Breakpoint::new(adw::BreakpointCondition::new_length(adw::BreakpointConditionLengthType::MinWidth, 700.0, adw::LengthUnit::Sp));
    wide.add_setter(&bar, "visible", Some(&false.to_value()));
    for h in &headers {
        let top = adw::ViewSwitcher::builder().stack(&stack).policy(adw::ViewSwitcherPolicy::Wide).visible(false).build();
        h.set_title_widget(Some(&top));
        h.set_show_title(true);
        wide.add_setter(&top, "visible", Some(&true.to_value()));
    }
    win.widget().add_breakpoint(wide);
    {
        let s = stack.clone();
        win.set_select_tab(Rc::new(move |name: &str| s.set_visible_child_name(name)));
    }
    // For checking screens on a device: DATECTRL_TAB=agenda, DATECTRL_PAGE=you|settings|…
    if let Ok(tab) = std::env::var("DATECTRL_TAB") {
        stack.set_visible_child_name(&tab);
    }
    if let Ok(p) = std::env::var("DATECTRL_PAGE") {
        unsafe { std::env::remove_var("DATECTRL_PAGE") };
        let w = win.clone();
        // After unlocking, when the app lock is on.
        gtk::glib::timeout_add_local(std::time::Duration::from_millis(600), move || {
            if crate::data::lock::enabled() && crate::data::lock::is_locked() {
                return gtk::glib::ControlFlow::Continue;
            }
            crate::ui::you::open_named(&w, &p);
            gtk::glib::ControlFlow::Break
        });
    }
    adw::NavigationPage::builder().title("DateCtrl").tag("home").child(&overlay).build()
}
