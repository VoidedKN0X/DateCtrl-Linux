# DateCtrl for Linux phones

**A private, offline calendar that replaces your phone's calendar.** A native GTK4/libadwaita port of the Android app [DateCtrl](https://github.com/VoidedKN0X/DateCtrl) for Linux phones (postmarketOS, Mobian, any distribution with Phosh or another mobile shell).

DateCtrl shows and edits the events in your phone's calendar storage, Evolution Data Server: calendars on the phone itself and from your accounts (GNOME Online Accounts, CalDAV, Google, Exchange and others that sync through their own apps). Month view, an agenda with search, repeating events, reminders as notifications, and "Add to calendar" for other apps. It never goes online and keeps no copy of your events of its own.

Part of the Ctrl series by VKNXWorks.

## Features

- **Works fully offline.** DateCtrl never goes online. It reads and writes the phone's own calendar storage (Evolution Data Server, the same storage GNOME Calendar uses), so accounts keep syncing through their own apps
- **Month view** with a dot per event under each day, swipe between months, Today, week numbers if you want them, and the chosen day's events below
- **Agenda:** today in a ring that fills as the day goes by, then upcoming events day by day, three months ahead and more on request. **Search** looks through every event in your calendars, past and future, by title, place or description
- **Quick add:** type "dentist friday 14:00", "tandarts vrijdag om 14u", "dentiste vendredi à 14h30" or "Zahnarzt Freitag um 14 Uhr" (English, Dutch, French or German), check what it understood and finish in the editor. Read on the phone, never sent anywhere
- **Events** with title, all-day or start and end time, repeat (daily, weekly, monthly, yearly, or custom: every N days, weeks, months or years, until a date or a number of times; other repeats from other apps are kept), its own time zone, calendar, place, description and up to five reminders from 5 minutes to 2 weeks before or a custom time up to 4 weeks. A warning shows when it overlaps another event. Repeating events can be changed or deleted for one occurrence or the whole series
- **Event details:** time, calendar, repeat, place (opens in your maps app), description, reminders and the guest list with replies
- **Reminders** as notifications with Snooze (10 minutes, on time, and still there after a restart) and Dismiss. Each reminder carries a secret made once on your phone, so another app can't cancel or put off a snooze. Reminders missed while the phone was off show when DateCtrl starts (unless the event ended over an hour ago)
- **Calendars:** show or hide each calendar, grouped by account; add, rename, recolour and delete calendars on this phone
- **Works with other apps:** DateCtrl can be the default calendar app (Settings > Default calendar app, the same setting as Default Apps in GNOME Settings). It then opens .ics files and webcal links; `datectrl --add --title … --start …` is "Add to calendar", `datectrl --date YYYY-MM-DD` opens a day and `datectrl --uuid SOURCE:UID` an event. The app grid entry has New event and Quick add
- **Subscribe to calendars on the web:** opening a webcal link adds it as a read-only calendar that the calendar storage downloads and keeps up to date
- **Import and export .ics files:** import an .ics file (from the file picker, or opened from another app) into the calendar you pick, after seeing what's in it, with events already in that calendar skipped; export a whole calendar or a date range as an .ics file, or save one event as a file to share
- **Export and import your settings** as a file (never events, calendars or the app lock), in the same format as the Android app
- **App lock** with its own PIN (at least 6 digits, 600,000 rounds of PBKDF2, the key in the phone's keyring) and optional fingerprint unlock (fprintd); wrong PINs make you wait from 30 seconds up to 15 minutes; lock again as soon as you leave, after 1, 5 or 15 minutes or 1 hour away, or only when the app restarts. Forgot your PIN? DateCtrl resets its own settings and turns the lock off, after you confirm with your fingerprint (when the phone has one); your calendars and events are not touched
- **English, Dutch, French and German**, following your phone's language (Quick add reads all four)
- **Ctrl Tonal look**, as in DateCtrl 0.13 for Android: every screen built from deep tones of one colour family (soft light ones in light mode), worked out from DateCtrl's indigo or, with **Colour from wallpaper** (on by default), from your phone's accent colour; cards and settings lists as solid rounded blocks, row icons in small tiles, accent switches that tick, today's ring with a soft glow, and a floating pill tab bar (see-through over a blur of what scrolls under it, or solid with nothing blurred with **Reduce transparency**). System, Light, Dark or Pure black; the phone's own fonts only. Tablet and landscape layouts put the tabs in the header
- **A hidden easter egg** in the month view

## Install

On postmarketOS or Alpine (aarch64), DateCtrl needs GTK 4, libadwaita, gnome-keyring and Evolution Data Server, which Phosh already brings:

```sh
sudo apk add gtk4.0 libadwaita gnome-keyring evolution-data-server
```

Then download `DateCtrl-Linux-<version>-aarch64-alpine.tar.gz` from the latest release, and on the phone:

```sh
tar -xzf DateCtrl-Linux-*-aarch64-alpine.tar.gz
cd DateCtrl-Linux-*-aarch64-alpine
sh install.sh
```

It installs for your user only (no root): `~/.local/bin/datectrl`, the app grid entry and the icon. While reminders are on, DateCtrl starts with your phone without a window (an entry in `~/.config/autostart`) so reminders arrive on time; turning reminders off removes it.

**Use it as your calendar app:** Settings > Default calendar app > Use as default calendar. If another calendar app shows reminders (Evolution's reminder service), DateCtrl notices it and leaves the reminders to it, so you don't get each one twice.

## Build

Rust (stable) and, for the phone build, clang, lld and an Alpine aarch64 sysroot:

```sh
cargo build --release                      # for this computer
sh scripts/make-sysroot.sh                 # once: the phone's libraries
sh scripts/build-phone.sh --release        # for the phone
sh scripts/make-release.sh                 # the release tarball
python3 scripts/make-icon.py <Android app>/app/src/main/res/ data/icons/com.vknxworks.DateCtrl.png night   # the app icon
PHONE=user@phone sh scripts/install-phone.sh   # build and install over SSH
cargo test                                 # repeats, time zones, quick add, .ics files, tones
```

Translations: `python3 -I scripts/i18n.py table . <Android app>/app/src/main/res` builds `data/i18n/{nl,fr,de}.json` from the Android app's strings plus `data/i18n/manual-*.json`.

For checking screens: `DATECTRL_TAB=agenda|calendars`, `DATECTRL_PAGE=you|settings|settings-end|export|new|quickadd|lockon|lockoff|event:<n>|edit:<n>|day:<date>|import:<path>|webcal:<url>|editor:repeat|custom|zone|reminder|customreminder|date|time|calendar:new|edit`, `DATECTRL_SEARCH=<text>`, `DATECTRL_SWIPE=-1|1`, `DATECTRL_AUTOSAVE=1` (the editor saves itself), `DATECTRL_TEST_REMINDER=1` (a reminder for the next event, taken away again after a few seconds), `DATECTRL_DATA=<dir>` (DateCtrl's own files elsewhere), `DATECTRL_TEST=1` (a separate test instance: its own app id `com.vknxworks.DateCtrl.Test` and keyring items, no autostart entry, so it never talks to a DateCtrl that is running) and `DATECTRL_EDS_BUS=<address>` (a private Evolution Data Server on another D-Bus bus, so tests never touch your real calendars). `DATECTRL_EDS_BUS=<address> datectrl --selftest <calendar uid>` adds, changes, moves, deletes, imports and exports events and calendars on that private bus and reports what worked; it refuses to run on the session bus. `DATECTRL_TEST_FRAMES=12` scrolls the visible list for 4 s after 12 s and prints the frame times (`CTRL_BLUR=0` turns the blur behind the tab bar off, `CTRL_BLUR_RADIUS=<px>` changes its radius).

## Licence

DateCtrl is licensed under the [GNU General Public License v3.0](LICENSE). © VKNXWorks

## What is different from Android

Android's calendar storage maps to Evolution Data Server: calendars from accounts are added in the phone's settings (Online Accounts) instead of with DAVx⁵, and "Accounts and sync" opens those settings. Android's reminder broadcasts and exact alarms don't exist on Linux, so DateCtrl's own process works out when reminders are due (running in the background while reminders are on). Phosh has no per-app "private notification content" on the lock screen, no way for an app to keep itself out of screenshots or the app switcher, and no screen-lock prompt an app can ask for: **Hide in screenshots** and **Hide in recent apps** aren't there (a settings file from Android keeps them, they just do nothing here), and "Forgot PIN?" confirms with your fingerprint instead of the phone's screen lock. Android's share sheet becomes saving the event as an .ics file. "Reminder sound and pop-up" opens the notification settings of the phone instead of an Android notification channel. **Colour from wallpaper**: Phosh offers apps no wallpaper colours (Material You), so DateCtrl works its tones out from the accent colour chosen in the phone's settings (libadwaita's system accent) the same way Android does from its own colour. **The app icon** is the Android one on its dark tile: a desktop icon can't switch between the light and dark tile with the theme, and Phosh has no themed (monochrome) icons. Android has no theme choice of its own (it follows the phone); here System, Light, Dark and Pure black stay in Appearance.
