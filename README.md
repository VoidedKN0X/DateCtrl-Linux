# DateCtrl for Linux phones

[![Tests](https://github.com/VoidedKN0X/DateCtrl-Linux/actions/workflows/ci.yml/badge.svg?branch=main&event=push)](https://github.com/VoidedKN0X/DateCtrl-Linux/actions/workflows/ci.yml) [![Latest release](https://img.shields.io/github/v/release/VoidedKN0X/DateCtrl-Linux?label=release)](https://github.com/VoidedKN0X/DateCtrl-Linux/releases/latest) [![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0-blue)](LICENSE)

**A private, offline calendar that replaces your phone's calendar.** A native GTK4/libadwaita port of the Android app [DateCtrl](https://github.com/VoidedKN0X/DateCtrl) for Linux phones (postmarketOS, Mobian, any distribution with Phosh or another mobile shell).

DateCtrl shows and edits the events in your phone's calendar storage, Evolution Data Server: calendars on the phone itself and from your accounts (GNOME Online Accounts, CalDAV, Google, Exchange and others that sync through their own apps). Month, week and day view, an agenda with search, repeating events, reminders as notifications, and "Add to calendar" for other apps. It never goes online and keeps no copy of your events of its own.

Part of the Ctrl series by VKNXWorks.

## Screenshots

<p>
  <img src="data/screenshots/1-agenda.png" width="200" alt="Agenda: what&#x27;s coming up">
  <img src="data/screenshots/2-month.png" width="200" alt="The month with the day&#x27;s events">
  <img src="data/screenshots/3-event.png" width="200" alt="An event">
</p>

## Features

- **Works fully offline.** DateCtrl never goes online. It reads and writes the phone's own calendar storage (Evolution Data Server, the same storage GNOME Calendar uses), so accounts keep syncing through their own apps
- **Month view** with a dot per event under each day, swipe between months, Today, week numbers if you want them, and the chosen day's events below
- **Week and day view** with the hours: switch above the month, swipe or use the arrows for other weeks and days, a line shows the time now, whole-day events stand on top, and a tap on an empty hour starts a new event there. The app remembers which view you used
- **Agenda:** today in a ring that fills as the day goes by, then upcoming events day by day, three months ahead and more on request. **Search** looks through every event in your calendars, past and future, by title, place or description
- **Quick add:** type "dentist friday 14:00", "tandarts vrijdag om 14u", "dentiste vendredi à 14h30" or "Zahnarzt Freitag um 14 Uhr" (English, Dutch, French or German), check what it understood and finish in the editor. Read on the phone, never sent anywhere
- **Events** with title, all-day or start and end time, repeat (daily, weekly, monthly, yearly, or custom: every N days, weeks, months or years, until a date or a number of times; other repeats from other apps are kept), its own time zone, calendar, place, description and up to five reminders from 5 minutes to 2 weeks before or a custom time up to 4 weeks. A warning shows when it overlaps another event. Repeating events can be changed or deleted for one occurrence or the whole series
- **Guests:** in a calendar that has its own e-mail address (one from an account), add and remove guests of your own events; everyone's answer is kept. The calendar's server sends the invitations, when it offers that
- **Event details:** time, calendar, repeat, place (opens in your maps app), description, reminders and the guest list with replies
- **Reminders** as notifications with Snooze (10 minutes, on time, and still there after a restart) and Dismiss. Each reminder carries a secret made once on your phone, so another app can't cancel or put off a snooze. Reminders missed while the phone was off show when DateCtrl starts (unless the event ended over an hour ago)
- **Calendars:** show or hide each calendar, grouped by account; add, rename, recolour and delete calendars on this phone
- **Works with other apps:** DateCtrl can be the default calendar app (Settings > Default calendar app, the same setting as Default Apps in GNOME Settings). It then opens .ics files and webcal links; `datectrl --add --title … --start …` is "Add to calendar", `datectrl --date YYYY-MM-DD` opens a day and `datectrl --uuid SOURCE:UID` an event. The app grid entry has New event and Quick add
- **Subscribe to calendars on the web:** opening a webcal link adds it as a read-only calendar that the calendar storage downloads and keeps up to date
- **Import and export .ics files:** import an .ics file (from the file picker, or opened from another app) into the calendar you pick, after seeing what's in it, with events already in that calendar skipped; export a whole calendar or a date range as an .ics file, or save one event as a file to share
- **Export and import your settings** as a file (never events, calendars or the app lock), in the same format as the Android app
- **App lock** with its own PIN (at least 6 digits, 600,000 rounds of PBKDF2, the key in the phone's keyring) and optional fingerprint unlock (fprintd); wrong PINs make you wait from 30 seconds up to 15 minutes (deleting DateCtrl's files neither turns the lock off nor skips the wait: the keyring remembers both); DateCtrl locks when the phone's screen locks or the phone sleeps; lock again as soon as you leave, after 1, 5 or 15 minutes or 1 hour away, or only when the app restarts. Forgot your PIN? DateCtrl resets its own settings and turns the lock off, after you confirm with your phone's password; your calendars and events are not touched
- **English, Dutch, French and German**, following your phone's language (Quick add reads all four)
- **Ctrl Tonal look**, as in DateCtrl for Android: every screen built from deep tones of one colour family (soft light ones in light mode), worked out from DateCtrl's indigo or, with **Colour from wallpaper** (on by default), from your phone's accent colour; cards and settings lists as solid rounded blocks, row icons in small tiles, accent switches that tick, today's ring with a soft glow, and a floating pill tab bar (see-through over a blur of what scrolls under it, or solid with nothing blurred with **Reduce transparency**). System, Light, Dark or Pure black; the phone's own fonts only. Tablet and landscape layouts put the tabs in the header
- **Short vibrations** when you switch tabs, flip a switch or type your PIN; a firmer one after a wrong PIN. They follow the phone's own feedback setting (feedbackd): on silent nothing vibrates. The app has no switch of its own for them.
- **A hidden easter egg** in the month view

## Install

**With apk (recommended).** Add the [Ctrl apk repository](https://github.com/VoidedKN0X/ctrl-apk) to the phone once (three commands, in its README), then:

```sh
sudo apk add datectrl
```

It installs in `/usr` with everything it needs, and updates with the rest of the system (`sudo apk upgrade`, or GNOME Software's updates).

**Or by hand, from a release:**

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

It installs for your user only (no root): `~/.local/bin/datectrl`, the app grid entry and the icon. While reminders are on, DateCtrl starts with your phone without a window (an entry in `~/.config/autostart`) so reminders arrive on time; turning reminders off, or *Settings > Run in the background* off, removes it (reminders then only show while DateCtrl is open).

**Use it as your calendar app:** Settings > Default calendar app > Use as default calendar. If another calendar app shows reminders (Evolution's reminder service), DateCtrl notices it and leaves the reminders to it, so you don't get each one twice.

## Built by GitHub

**Built by GitHub, not on a personal computer.** Releases are built by [GitHub Actions](.github/workflows/ci.yml)
from the code in this repository, natively on aarch64 in Alpine edge, after the tests pass; the job that
builds has no secrets and the job that publishes runs none of the app's code.

**Check a download.** Compare `sha256sum DateCtrl-Linux-<version>-aarch64-alpine.tar.gz` with the SHA-256 in
the release notes, and check where it was built with the [GitHub CLI](https://cli.github.com/):
`gh attestation verify DateCtrl-Linux-<version>-aarch64-alpine.tar.gz -R VoidedKN0X/DateCtrl-Linux --signer-workflow VoidedKN0X/ctrl-apk/.github/workflows/app-release.yml`
(the release workflow is shared by all Ctrl apps and lives in the Ctrl apk repository).

## Privacy

DateCtrl itself never goes online: it has no network code, no server of its own and no analytics. The
phone's calendar storage (Evolution Data Server) is what syncs your accounts and fetches the web
calendars you add, with their own servers. The links on the You page and the links you tap open in your
browser.

## Security

Found a security problem? Please don't open a public issue: [report it privately](https://github.com/VoidedKN0X/DateCtrl-Linux/security/advisories/new). [SECURITY.md](SECURITY.md) says what counts, which versions get fixes and how releases are built and protected.

## What is different from Android

Android's calendar storage maps to Evolution Data Server: calendars from accounts are added in the phone's settings (Online Accounts) instead of with DAVx⁵, and "Accounts and sync" opens those settings. Android's reminder broadcasts and exact alarms don't exist on Linux, so DateCtrl's own process works out when reminders are due (running in the background while reminders are on). Phosh has no per-app "private notification content" on the lock screen, no way for an app to keep itself out of screenshots or the app switcher, and no screen-lock prompt an app can ask for: **Hide in screenshots** and **Hide in recent apps** aren't there (a settings file from Android keeps them, they just do nothing here), and "Forgot PIN?" asks for your phone's password instead of its screen lock. Android's share sheet becomes saving the event as an .ics file. "Reminder sound and pop-up" opens the notification settings of the phone instead of an Android notification channel. **Colour from wallpaper**: Phosh offers apps no wallpaper colours (Material You), so DateCtrl works its tones out from the accent colour chosen in the phone's settings (libadwaita's system accent) the same way Android does from its own colour. **The app icon** is the Android one on its dark tile: a desktop icon can't switch between the light and dark tile with the theme, and Phosh has no themed (monochrome) icons. Android has no theme choice of its own (it follows the phone); here System, Light, Dark and Pure black stay in Appearance.

## Development

Building from source and testing: [DEVELOPMENT.md](DEVELOPMENT.md).

## Support the project

DateCtrl is free and open source. If it's useful to you, you can support development on [GitHub Sponsors](https://github.com/sponsors/VoidedKN0X). Bugs and ideas are welcome in the [issue tracker](https://github.com/VoidedKN0X/DateCtrl-Linux/issues). Starring the repo helps too.

## The Ctrl series

Native apps for self-hosted services and everyday tools, all with the same design. Most of them exist for Android and for Linux phones (postmarketOS / Phosh). The Android apps install from their Releases page or the [CtrlF-Droid](https://github.com/VoidedKN0X/CtrlF-Droid) F-Droid repo, the Linux apps with apk from the [Ctrl apk repository](https://github.com/VoidedKN0X/ctrl-apk).

| App | What it's for | Android | Linux |
| --- | --- | --- | --- |
| AdCtrl | Control your AdGuard Home DNS server | [AdCtrl](https://github.com/VoidedKN0X/AdCtrl) | [AdCtrl-Linux](https://github.com/VoidedKN0X/AdCtrl-Linux) |
| ArrCtrl | Radarr, Sonarr, Prowlarr, Bazarr, qBittorrent, autobrr and Cleanuparr in one app | [ArrCtrl](https://github.com/VoidedKN0X/ArrCtrl) | [ArrCtrl-Linux](https://github.com/VoidedKN0X/ArrCtrl-Linux) |
| AskCtrl | Chat with Claude, OpenAI and your own AI servers, with your own keys | [AskCtrl](https://github.com/VoidedKN0X/AskCtrl) | [AskCtrl-Linux](https://github.com/VoidedKN0X/AskCtrl-Linux) |
| AuthCtrl | Offline two-factor authenticator with an encrypted vault | [AuthCtrl](https://github.com/VoidedKN0X/AuthCtrl) | [AuthCtrl-Linux](https://github.com/VoidedKN0X/AuthCtrl-Linux) |
| BeamCtrl | TV remote for phones with an IR blaster | [BeamCtrl](https://github.com/VoidedKN0X/BeamCtrl) | – |
| BinCtrl | Waste collection calendar for Belgium, with reminders | [BinCtrl](https://github.com/VoidedKN0X/BinCtrl) | [BinCtrl-Linux](https://github.com/VoidedKN0X/BinCtrl-Linux) |
| CallCtrl | Phone app: dialer, call history and in-call screen | [CallCtrl](https://github.com/VoidedKN0X/CallCtrl) | – |
| CameraCtrl | Private camera with RAW (DNG) on every lens | [CameraCtrl](https://github.com/VoidedKN0X/CameraCtrl) | [CameraCtrl-Linux](https://github.com/VoidedKN0X/CameraCtrl-Linux) |
| ChatCtrl | Matrix chat client for matrix.org and self-hosted Synapse | [ChatCtrl](https://github.com/VoidedKN0X/ChatCtrl) | [ChatCtrl-Linux](https://github.com/VoidedKN0X/ChatCtrl-Linux) |
| ClockCtrl | Alarms, timers, stopwatch and world clock | [ClockCtrl](https://github.com/VoidedKN0X/ClockCtrl) | [ClockCtrl-Linux](https://github.com/VoidedKN0X/ClockCtrl-Linux) |
| ContactCtrl | Contacts: browse, edit, import and export | [ContactCtrl](https://github.com/VoidedKN0X/ContactCtrl) | – |
| CordCtrl | Unofficial, native Discord client | [CordCtrl](https://github.com/VoidedKN0X/CordCtrl) | [CordCtrl-Linux](https://github.com/VoidedKN0X/CordCtrl-Linux) |
| CraftyCtrl | Manage Minecraft servers on Crafty Controller | [CraftyCtrl](https://github.com/VoidedKN0X/CraftyCtrl) | [CraftyCtrl-Linux](https://github.com/VoidedKN0X/CraftyCtrl-Linux) |
| **DateCtrl** (this app) | Calendar for the calendars on your phone and your accounts | [DateCtrl](https://github.com/VoidedKN0X/DateCtrl) | [DateCtrl-Linux](https://github.com/VoidedKN0X/DateCtrl-Linux) |
| DiagCtrl | Offline phone tests and reports | [DiagCtrl](https://github.com/VoidedKN0X/DiagCtrl) | – |
| DocCtrl | Private, offline viewer for PDFs, e-books and comics | [DocCtrl](https://github.com/VoidedKN0X/DocCtrl) | [DocCtrl-Linux](https://github.com/VoidedKN0X/DocCtrl-Linux) |
| FilesCtrl | File manager with NFS, SMB, SFTP, FTP and WebDAV | [FilesCtrl](https://github.com/VoidedKN0X/FilesCtrl) | [FilesCtrl-Linux](https://github.com/VoidedKN0X/FilesCtrl-Linux) |
| FluxCtrl | Native Fluxer chat client with voice and video calls | [FluxCtrl](https://github.com/VoidedKN0X/FluxCtrl) | [FluxCtrl-Linux](https://github.com/VoidedKN0X/FluxCtrl-Linux) |
| FrigateCtrl | Watch and review your Frigate NVR cameras | [FrigateCtrl](https://github.com/VoidedKN0X/FrigateCtrl) | [FrigateCtrl-Linux](https://github.com/VoidedKN0X/FrigateCtrl-Linux) |
| GalleryCtrl | Private, offline gallery with an encrypted vault | [GalleryCtrl](https://github.com/VoidedKN0X/GalleryCtrl) | [GalleryCtrl-Linux](https://github.com/VoidedKN0X/GalleryCtrl-Linux) |
| HomeCtrl | Native app for your Home Assistant | [HomeCtrl](https://github.com/VoidedKN0X/HomeCtrl) | [HomeCtrl-Linux](https://github.com/VoidedKN0X/HomeCtrl-Linux) |
| ImmichCtrl | Photos and backup for your Immich server | [ImmichCtrl](https://github.com/VoidedKN0X/ImmichCtrl) | [ImmichCtrl-Linux](https://github.com/VoidedKN0X/ImmichCtrl-Linux) |
| JellyCtrl | Movies, shows, music and Live TV from Jellyfin | [JellyCtrl](https://github.com/VoidedKN0X/JellyCtrl) | [JellyCtrl-Linux](https://github.com/VoidedKN0X/JellyCtrl-Linux) |
| LijnCtrl | Live De Lijn bus and tram departures | [LijnCtrl](https://github.com/VoidedKN0X/LijnCtrl) | [LijnCtrl-Linux](https://github.com/VoidedKN0X/LijnCtrl-Linux) |
| LinkCtrl | Connect your phone and computer (KDE Connect) | [LinkCtrl](https://github.com/VoidedKN0X/LinkCtrl) | [LinkCtrl-Linux](https://github.com/VoidedKN0X/LinkCtrl-Linux) |
| LumenCtrl | Private, offline photo and video editor | [LumenCtrl](https://github.com/VoidedKN0X/LumenCtrl) | [LumenCtrl-Linux](https://github.com/VoidedKN0X/LumenCtrl-Linux) |
| MailCtrl | Email for Gmail and Proton Mail | [MailCtrl](https://github.com/VoidedKN0X/MailCtrl) | [MailCtrl-Linux](https://github.com/VoidedKN0X/MailCtrl-Linux) |
| MapsCtrl | Private, offline maps and navigation | [MapsCtrl](https://github.com/VoidedKN0X/MapsCtrl) | [MapsCtrl-Linux](https://github.com/VoidedKN0X/MapsCtrl-Linux) |
| MemoCtrl | Notes on your Memos server | [MemoCtrl](https://github.com/VoidedKN0X/MemoCtrl) | [MemoCtrl-Linux](https://github.com/VoidedKN0X/MemoCtrl-Linux) |
| NaviCtrl | Music player for Navidrome servers | [NaviCtrl](https://github.com/VoidedKN0X/NaviCtrl) | [NaviCtrl-Linux](https://github.com/VoidedKN0X/NaviCtrl-Linux) |
| NtfyCtrl | Shared ntfy push service for the Ctrl apps, with topics and history | – | [NtfyCtrl-Linux](https://github.com/VoidedKN0X/NtfyCtrl-Linux) |
| PaperCtrl | Scan and browse documents on Paperless-ngx | [PaperCtrl](https://github.com/VoidedKN0X/PaperCtrl) | [PaperCtrl-Linux](https://github.com/VoidedKN0X/PaperCtrl-Linux) |
| PrintCtrl | Bambu Lab printers through Bambuddy, and Spoolman spools | [PrintCtrl](https://github.com/VoidedKN0X/PrintCtrl) | [PrintCtrl-Linux](https://github.com/VoidedKN0X/PrintCtrl-Linux) |
| ProxCtrl | Manage your Proxmox VE server | [ProxCtrl](https://github.com/VoidedKN0X/ProxCtrl) | [ProxCtrl-Linux](https://github.com/VoidedKN0X/ProxCtrl-Linux) |
| RecorderCtrl | Private, offline voice recorder | [RecorderCtrl](https://github.com/VoidedKN0X/RecorderCtrl) | [RecorderCtrl-Linux](https://github.com/VoidedKN0X/RecorderCtrl-Linux) |
| ReelCtrl | Video and music player for the files on your phone and network streams | [ReelCtrl](https://github.com/VoidedKN0X/ReelCtrl) | [ReelCtrl-Linux](https://github.com/VoidedKN0X/ReelCtrl-Linux) |
| RideCtrl | Offline maintenance, fuel and mod log for your vehicles | [RideCtrl](https://github.com/VoidedKN0X/RideCtrl) | [RideCtrl-Linux](https://github.com/VoidedKN0X/RideCtrl-Linux) |
| SeerrCtrl | Request movies and shows on Seerr / Jellyseerr | [SeerrCtrl](https://github.com/VoidedKN0X/SeerrCtrl) | [SeerrCtrl-Linux](https://github.com/VoidedKN0X/SeerrCtrl-Linux) |
| SendCtrl | Send files and text to nearby devices with LocalSend | [SendCtrl](https://github.com/VoidedKN0X/SendCtrl) | [SendCtrl-Linux](https://github.com/VoidedKN0X/SendCtrl-Linux) |
| ShutterCtrl | Remote control and photo transfer for Canon cameras | [ShutterCtrl](https://github.com/VoidedKN0X/ShutterCtrl) | – |
| SkyCtrl | Weather, air quality, pollen and warnings for your places | [SkyCtrl](https://github.com/VoidedKN0X/SkyCtrl) | [SkyCtrl-Linux](https://github.com/VoidedKN0X/SkyCtrl-Linux) |
| SoundCtrl | JBL headphones and speakers, without the account | [SoundCtrl](https://github.com/VoidedKN0X/SoundCtrl) | – |
| SumCtrl | Offline calculator, unit converter and work tools | [SumCtrl](https://github.com/VoidedKN0X/SumCtrl) | [SumCtrl-Linux](https://github.com/VoidedKN0X/SumCtrl-Linux) |
| SynapseCtrl | Administer your Matrix Synapse server | [SynapseCtrl](https://github.com/VoidedKN0X/SynapseCtrl) | [SynapseCtrl-Linux](https://github.com/VoidedKN0X/SynapseCtrl-Linux) |
| TalkCtrl | Cardo intercom settings, radio and updates | [TalkCtrl](https://github.com/VoidedKN0X/TalkCtrl) | – |
| TapoCtrl | Tapo plugs, bulbs and cameras on your home network | [TapoCtrl](https://github.com/VoidedKN0X/TapoCtrl) | [TapoCtrl-Linux](https://github.com/VoidedKN0X/TapoCtrl-Linux) |
| TextCtrl | Private SMS and MMS messaging | [TextCtrl](https://github.com/VoidedKN0X/TextCtrl) | – |
| TrueCtrl | Monitor and manage your TrueNAS server | [TrueCtrl](https://github.com/VoidedKN0X/TrueCtrl) | [TrueCtrl-Linux](https://github.com/VoidedKN0X/TrueCtrl-Linux) |
| TubeCtrl | YouTube without ads, with SponsorBlock, Return YouTube Dislike and DeArrow | [TubeCtrl](https://github.com/VoidedKN0X/TubeCtrl) | [TubeCtrl-Linux](https://github.com/VoidedKN0X/TubeCtrl-Linux) |
| VaultCtrl | Bitwarden and Vaultwarden password manager | [VaultCtrl](https://github.com/VoidedKN0X/VaultCtrl) | [VaultCtrl-Linux](https://github.com/VoidedKN0X/VaultCtrl-Linux) |
| WakeCtrl | Keep the screen awake, per app or while charging | [WakeCtrl](https://github.com/VoidedKN0X/WakeCtrl) | – |
| WrtCtrl | Manage your OpenWrt router | [WrtCtrl](https://github.com/VoidedKN0X/WrtCtrl) | [WrtCtrl-Linux](https://github.com/VoidedKN0X/WrtCtrl-Linux) |

## License

DateCtrl is licensed under the [GNU General Public License v3.0](LICENSE). © VKNXWorks
