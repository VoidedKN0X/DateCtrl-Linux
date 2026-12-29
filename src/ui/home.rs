// SPDX-License-Identifier: GPL-3.0-only
//! The tabs on the floating pill tab bar (AppRoot.kt): Month, Agenda and Calendars. The profile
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

/// The floating tab bar (CtrlBottomBar): a pill only as wide as its tabs, centred, in the see-through
/// bar tone with a thin edge and a soft shadow. The selected tab is a soft pill of a deeper accent tone
/// with its icon and name; the others show just their icon.
fn bottom_bar(stack: &adw::ViewStack, tabs: &[(&'static str, &'static str, &'static str)]) -> gtk::Box {
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    bar.add_css_class("ctrl-tabbar");
    bar.set_halign(gtk::Align::Center);
    bar.set_valign(gtk::Align::End);
    let mut parts: Vec<(&'static str, gtk::Button, gtk::Label)> = vec![];
    for (name, title, icon_name) in tabs {
        let img = gtk::Image::from_icon_name(icon_name);
        img.set_pixel_size(20);
        let label = gtk::Label::builder().label(*title).css_classes(["ctrl-tab-label"]).build();
        let inner = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        inner.set_halign(gtk::Align::Center);
        inner.append(&img);
        inner.append(&label);
        let b = gtk::Button::builder().child(&inner).css_classes(["ctrl-tab"]).tooltip_text(*title).build();
        b.update_property(&[gtk::accessible::Property::Label(title)]);
        let (st, n) = (stack.clone(), *name);
        b.connect_clicked(move |_| {
            if st.visible_child_name().as_deref() != Some(n) {
                crate::app::haptic(crate::haptic::TOUCH);
            } else if let Some(page) = st.visible_child() {
                // The tab you are on: back to the top of its list.
                to_top(&page);
            }
            st.set_visible_child_name(n);
        });
        bar.append(&b);
        parts.push((name, b, label));
    }
    let update = move |st: &adw::ViewStack| {
        let cur = st.visible_child_name();
        for (name, b, label) in &parts {
            let sel = cur.as_deref() == Some(*name);
            if sel {
                b.add_css_class("selected");
            } else {
                b.remove_css_class("selected");
            }
            label.set_visible(sel);
            b.set_has_tooltip(!sel);
        }
    };
    update(stack);
    stack.connect_visible_child_name_notify(update);
    bar
}

/// The top of a tab (TabTitle): the wordmark and the profile picture.
fn tab_bar(win: &Window) -> adw::HeaderBar {
    let h = adw::HeaderBar::builder().show_title(false).show_end_title_buttons(false).show_start_title_buttons(false).css_classes(["tab-top"]).build();
    h.pack_start(&gtk::Label::builder().label("DateCtrl").css_classes(["wordmark"]).build());
    h.pack_end(&profile_button(win));
    h
}

/// The big title of a tab with an optional mono label above it and square buttons on the right.
pub fn tab_title(title: &str, label_text: Option<&str>, trailing: &[gtk::Button]) -> (gtk::Box, gtk::Label, Option<gtk::Label>) {
    let row = hbox(8);
    row.set_margin_bottom(6);
    let b = vbox(6);
    b.set_hexpand(true);
    let l = label_text.map(|l| {
        let c = ctrl_label(l);
        b.append(&c);
        c
    });
    let tl = gtk::Label::builder().label(title).xalign(0.0).css_classes(["tab-title"]).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).build();
    b.append(&tl);
    row.append(&b);
    for btn in trailing {
        btn.set_valign(gtk::Align::End);
        row.append(btn);
    }
    (row, tl, l)
}

pub fn page(win: &Window) -> adw::NavigationPage {
    // (A page that is not shown says nothing about how wide the shown one is.)
    let stack = adw::ViewStack::builder().hhomogeneous(false).vhomogeneous(false).build();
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
    let bar = bottom_bar(&stack, &[("month", t("Month"), "x-office-calendar-symbolic"), ("agenda", t("Agenda"), "view-list-bullet-symbolic"), ("calendars", t("Calendars"), "datectrl-layers-symbolic")]);
    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(&stack));
    // It floats over the page with the page blurred behind it (blurbar.rs): Island.kt's islandBar blurs
    // 44 dp (blurbar's default) under its 42% bar tone.
    let bar_blur = crate::ui::blurbar::BlurBar::new(&bar, &stack, 999.0, false);
    bar_blur.set_halign(gtk::Align::Center);
    bar_blur.set_valign(gtk::Align::End);
    overlay.add_overlay(&bar_blur);
    crate::ui::room::bar(win.widget(), &bar_blur);
    // DATECTRL_TEST_FRAMES=12: after 12 s, scrolls the visible list for 4 s and prints the frame times.
    #[cfg(feature = "testhooks")]
    if crate::test_mode() {
        crate::ui::frametest::schedule(&stack, "DATECTRL_TEST_FRAMES");
    }
    // Tablets and landscape: the tabs move to the header (Android's side rail).
    let wide = adw::Breakpoint::new(adw::BreakpointCondition::new_length(adw::BreakpointConditionLengthType::MinWidth, 700.0, adw::LengthUnit::Sp));
    wide.add_setter(&bar_blur, "visible", Some(&false.to_value()));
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
    if let Ok(tab) = crate::test_env("DATECTRL_TAB") {
        stack.set_visible_child_name(&tab);
    }
    if let Ok(p) = crate::test_env("DATECTRL_PAGE") {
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
    // DATECTRL_TEST_SOAK=<secs> (test builds): every few seconds the next tab or screen, round and round,
    // for long runs (soak.rs). "tab:<name>" picks a tab, the rest are DATECTRL_PAGE screens.
    #[cfg(feature = "testhooks")]
    {
        let steps = ["tab:month", "tab:agenda", "tab:calendars", "you", "settings-end", "export", "new"]
            .into_iter()
            .map(|t| {
                let w = win.clone();
                let f: std::rc::Rc<dyn Fn()> = std::rc::Rc::new(move || match t.strip_prefix("tab:") {
                    Some(tab) => w.select_tab(tab),
                    None => crate::ui::you::open_named(&w, t),
                });
                (t, f)
            })
            .collect();
        crate::ui::soak::start(win.widget(), "DATECTRL_TEST_SOAK", "DATECTRL_TEST_FONT", steps);
    }
    adw::NavigationPage::builder().title("DateCtrl").tag("home").child(&overlay).build()
}

/// Scrolls the tab's main list back to its top (a tap on the tab that is already open): the first
/// scrolled list on screen under `page` that isn't at its top. Animated over a quarter of a second;
/// at once when animations are off or the way is long. At the top already: nothing happens.
fn to_top(page: &gtk::Widget) {
    use adw::prelude::*;
    let mut queue = std::collections::VecDeque::from([page.clone()]);
    while let Some(w) = queue.pop_front() {
        if !w.is_mapped() {
            continue;
        }
        if let Some(sc) = w.downcast_ref::<gtk::ScrolledWindow>() {
            let adj = sc.vadjustment();
            let from = adj.value();
            if from > adj.lower() {
                let animate = gtk::Settings::default().is_none_or(|s| s.is_gtk_enable_animations()) && from - adj.lower() < 20.0 * adj.page_size().max(1.0);
                if animate {
                    let (a2, to) = (adj.clone(), adj.lower());
                    let target = adw::CallbackAnimationTarget::new(move |v| a2.set_value(v));
                    adw::TimedAnimation::builder().widget(sc).value_from(from).value_to(to).duration(250).easing(adw::Easing::EaseOutCubic).target(&target).build().play();
                } else {
                    adj.set_value(adj.lower());
                }
                return;
            }
        }
        let mut c = w.first_child();
        while let Some(x) = c {
            c = x.next_sibling();
            queue.push_back(x);
        }
    }
}
