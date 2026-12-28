// SPDX-License-Identifier: GPL-3.0-only
//! DateCtrl for Linux phones: a private, offline calendar for the calendars on your phone and your
//! accounts, on GTK4/libadwaita. Events live in Evolution Data Server, the phone's calendar
//! storage, so accounts keep syncing through their own apps. DateCtrl never goes online.

mod app;
mod bg;
mod cal;
mod data;
mod events;
mod fmt;
mod haptic;
mod i18n;
mod intact;
mod reminders;
mod rt;
mod saved;
#[cfg(feature = "testhooks")]
mod selftest;
mod theme;
mod ui;

use adw::prelude::*;
use gtk::{gio, glib};

pub const APP_ID: &str = "com.vknxworks.DateCtrl";

/// DATECTRL_TEST=1: a test instance with its own app id (com.vknxworks.DateCtrl.Test), keyring items
/// and no autostart entry, so it never talks to a running DateCtrl or touches its data.
pub fn test_mode() -> bool {
    crate::test_env("DATECTRL_TEST").as_deref() == Ok("1")
}

pub fn app_id() -> &'static str {
    if test_mode() { "com.vknxworks.DateCtrl.Test" } else { APP_ID }
}

const USAGE: &str = "Usage: datectrl [options] [FILE.ics | webcal://… ]

  FILE.ics, file://…        import the events in an iCalendar file
  webcal://…, webcals://…   subscribe to a calendar on the web
  --new                     add an event
  --quick-add               quick add
  --date YYYY-MM-DD         open this day in the month view
  --uuid SOURCE:UID[:RID]   open this event
  --add                     \"Add to calendar\" with what follows filled in:
      --title TEXT --location TEXT --description TEXT
      --start YYYY-MM-DD[THH:MM] --end YYYY-MM-DD[THH:MM] --all-day --rrule RULE
  --background              start without a window (event reminders)
";


/// Test runs only (the `testhooks` feature, and unit tests): an environment hook. Release builds
/// never read these (and don't contain their names).
#[allow(dead_code)]
pub fn test_env(name: &str) -> Result<String, std::env::VarError> {
    if cfg!(any(test, feature = "testhooks")) { std::env::var(name) } else { Err(std::env::VarError::NotPresent) }
}

/// [test_env] for `var_os`.
#[allow(dead_code)]
pub fn test_env_os(name: &str) -> Option<std::ffi::OsString> {
    if cfg!(any(test, feature = "testhooks")) { std::env::var_os(name) } else { None }
}

/// SIGTERM (logout, `kill`) quits like Quit, so shutdown runs (notifications withdrawn, files
/// closed). The handler only writes to a pipe; a thread waiting on it asks the main loop to quit,
/// so nothing polls.
fn quit_on_term() {
    use std::sync::atomic::{AtomicI32, Ordering};
    static FD: AtomicI32 = AtomicI32::new(-1);
    extern "C" fn on_term(_: libc::c_int) {
        let fd = FD.load(Ordering::Relaxed);
        if fd >= 0 {
            // write() is async-signal-safe.
            unsafe { libc::write(fd, b"q".as_ptr().cast(), 1) };
        }
    }
    let mut p = [0; 2];
    if unsafe { libc::pipe2(p.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
        return;
    }
    FD.store(p[1], Ordering::Relaxed);
    unsafe { libc::signal(libc::SIGTERM, on_term as *const () as libc::sighandler_t) };
    let rd = p[0];
    let _ = std::thread::Builder::new().name("term".into()).spawn(move || {
        let mut b = [0u8; 1];
        loop {
            let n = unsafe { libc::read(rd, b.as_mut_ptr().cast(), 1) };
            if n == 1 {
                break;
            }
            if n < 0 && std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            return;
        }
        glib::MainContext::default().invoke(|| {
            if let Some(a) = crate::app::get() {
                a.quit();
            }
        });
    });
}

fn main() -> glib::ExitCode {
    // The main thread owns the main context from here on: a thread that is ready before run() starts would take it otherwise, and the app wouldn't open.
    let context = gtk::glib::MainContext::default();
    let _main = context.acquire();
    let args: Vec<String> = std::env::args().collect();
    #[cfg(feature = "testhooks")]
    if args.get(1).map(String::as_str) == Some("--selftest") {
        return selftest::run(args.get(2).cloned().unwrap_or_default());
    }
    data::guard::harden_process();
    let _ = rt::rt();
    // How the lock's file is, before anything is written.
    data::lock::init();
    // The app lock's state in the keyring and in the app's files are brought in line, off the start
    // path (it asks the keyring). A lock that was taken off by deleting a file comes back on.
    std::thread::spawn(|| {
        let turned_on = data::lock::reconcile();
        gtk::glib::MainContext::default().invoke(move || ui::lock::settled(turned_on));
    });
    gio::resources_register_include!("datectrl.gresource").expect("bundled resources");
    let app = adw::Application::builder().application_id(app_id()).flags(gio::ApplicationFlags::HANDLES_COMMAND_LINE).build();
    app.connect_startup(|app| {
        app::set(app);
        // The phone locks its screen or goes to sleep: DateCtrl locks with it.
        data::guard::on_screen_lock(|| {
            if data::lock::enabled() {
                match ui::window::Window::current() {
                    Some(w) => w.show_lock(),
                    None => data::lock::lock(),
                }
            }
        });
        #[cfg(feature = "testhooks")]
        ui::soak::font("DATECTRL_TEST_FONT");
        events::init();
        if let Some(display) = gtk::gdk::Display::default() {
            gtk::IconTheme::for_display(&display).add_resource_path("/com/vknxworks/DateCtrl/icons");
        }
        let s = data::settings::load();
        theme::init("/com/vknxworks/DateCtrl", &s.theme, s.wallpaper_colour, s.reduce_transparency);
        install_actions(app);
        // Kept running while reminders are on (--background).
        bg::update();
        cal::store::start(|| {
            bg::start();
            if let Some(w) = ui::window::Window::current() {
                w.data_ready();
            }
        });
    });
    app.connect_command_line(|app, cl| {
        let args: Vec<String> = cl.arguments().iter().skip(1).map(|a| a.to_string_lossy().to_string()).collect();
        if args.iter().any(|a| a == "--help" || a == "-h") {
            cl.print_literal(USAGE);
            return glib::ExitCode::SUCCESS;
        }
        let actions = actions_from(&args, cl.cwd().map(|p| p.to_path_buf()));
        let background = args.iter().any(|a| a == "--background");
        activate(app, !background || !actions.is_empty(), actions);
        glib::ExitCode::SUCCESS
    });
    quit_on_term();
    app.run_with_args(&args)
}

/// What the command line asks for, as window actions ("import:<path>", "day:<date>", …).
fn actions_from(args: &[String], cwd: Option<std::path::PathBuf>) -> Vec<String> {
    let mut out = vec![];
    let mut add: Vec<(String, String)> = vec![];
    let mut adding = false;
    let mut i = 0;
    let val = |i: usize| args.get(i + 1).cloned().unwrap_or_default();
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "--background" => {}
            "--new" => out.push("new".to_string()),
            "--quick-add" => out.push("quickadd".to_string()),
            "--date" => {
                out.push(format!("day:{}", val(i)));
                i += 1;
            }
            "--uuid" => {
                out.push(format!("uuid:{}", val(i)));
                i += 1;
            }
            "--add" => adding = true,
            "--all-day" => add.push(("allDay".into(), "1".into())),
            "--title" | "--location" | "--description" | "--start" | "--end" | "--rrule" | "--calendar" => {
                add.push((a.trim_start_matches("--").to_string(), val(i)));
                i += 1;
            }
            _ if a.starts_with("webcal://") || a.starts_with("webcals://") => out.push(format!("webcal:{a}")),
            _ if !a.starts_with("--") => {
                let f = if a.contains("://") { gio::File::for_uri(a) } else { cwd.as_ref().map(|c| gio::File::for_path(c.join(a))).unwrap_or_else(|| gio::File::for_path(a)) };
                if let Some(p) = f.path() {
                    out.push(format!("import:{}", p.display()));
                }
            }
            _ => {}
        }
        i += 1;
    }
    if adding || !add.is_empty() {
        let map: std::collections::BTreeMap<String, String> = add.into_iter().collect();
        out.push(format!("add:{}", serde_json::to_string(&map).unwrap_or_default()));
    }
    out
}

fn activate(app: &adw::Application, show: bool, actions: Vec<String>) {
    let w = match ui::window::Window::current() {
        Some(w) => w,
        None if !show => return,
        None => {
            let w = ui::window::Window::new(app);
            w.start();
            w
        }
    };
    if show {
        w.present();
    }
    for a in actions {
        w.open_action(&a);
    }
}

fn install_actions(app: &adw::Application) {
    let quit = gio::SimpleAction::new("quit", None);
    quit.connect_activate(|_, _| {
        if let Some(a) = app::get() {
            a.quit();
        }
    });
    app.add_action(&quit);
    app.set_accels_for_action("app.quit", &["<Ctrl>q"]);
    let show = gio::SimpleAction::new("show", None);
    show.connect_activate(|_, _| {
        if let Some(a) = app::get() {
            activate(&a, true, vec![]);
        }
    });
    app.add_action(&show);
    // The reminder notification: opened, snoozed or dismissed.
    let open = gio::SimpleAction::new("open-reminder", Some(glib::VariantTy::STRING));
    open.connect_activate(|_, v| {
        let Some(tg) = v.and_then(|v| v.get::<String>()) else { return };
        reminders::opened(&tg);
        if let (Some(app), Some((key, begin, end, _))) = (app::get(), reminders::parse_target(&tg)) {
            activate(&app, true, vec![format!("event:{key}\u{1e}{begin}\u{1e}{end}")]);
        }
    });
    app.add_action(&open);
    let snooze = gio::SimpleAction::new("snooze", Some(glib::VariantTy::STRING));
    snooze.connect_activate(|_, v| {
        if let Some(tg) = v.and_then(|v| v.get::<String>()) {
            reminders::snooze(&tg);
        }
    });
    app.add_action(&snooze);
    let dismiss = gio::SimpleAction::new("dismiss", Some(glib::VariantTy::STRING));
    dismiss.connect_activate(|_, v| {
        if let Some(tg) = v.and_then(|v| v.get::<String>()) {
            reminders::dismiss(&tg);
        }
    });
    app.add_action(&dismiss);
    let clear = gio::SimpleAction::new("clear-reminders", None);
    clear.connect_activate(|_, _| reminders::clear_shown());
    app.add_action(&clear);
}
