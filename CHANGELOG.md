# Changelog

What changed in each release of DateCtrl for Linux, newest first. Every release on the [Releases page](https://github.com/VoidedKN0X/DateCtrl-Linux/releases) has the same notes, with the download and its SHA-256.

This file follows the release list in the app's AppStream metadata (`data/com.vknxworks.DateCtrl.metainfo.xml`), which is what GNOME Software shows.

## v1.0.19 (2026-12-26)

DateCtrl now says so when a setting can't be saved, for example because the phone's storage is full, and shows the setting as it really is. A snoozed reminder that couldn't be saved is named in Settings (only checked by an automatic test). Turning on fingerprint unlock asks for your PIN first. Tried on the phone with a made-up calendar: a setting that couldn't be saved and the update from 1.0.18 with a PIN. The fingerprint part was tried with a stand-in reader, not with a real finger.

## v1.0.18 (2026-12-25)

a damaged settings, reminder or lock file is no longer written over: it is kept under another name and you are told once, and the app lock stays on. "Forgot PIN?" now says so when the old settings couldn't be removed. The keys of the PIN page no longer move when a message appears.

**New:** haptic feedback in the same places as the Android version. It follows the phone's own feedback setting.

Tested on a Fairphone 6 with a made-up calendar: a damaged reminder file and lock files, a silent keyring, the PIN page, and updating from 1.0.17 with a PIN set. A damaged settings file was only tried in automatic tests. The haptics were checked without anyone feeling them on the phone.

## v1.0.17 (2026-12-24)

the app lock now covers everything of DateCtrl, open dialogs included. After unlocking, what was open is still there.
Fixed: opening a menu no longer counts as leaving the app, so it doesn't lock DateCtrl.

## v1.0.16 (2026-12-24)

After too many wrong PINs, a wait that has run out no longer begins again when DateCtrl is started again; a running one goes on. A phone keyring that doesn't answer is no longer taken for a wrong PIN. The app's name and description in the software store are translated into Dutch, French and German.

## v1.0.15 (2026-12-23)

Week view: long words in event names no longer break just anywhere. A word that nearly fits is written a little smaller so that it stays whole, and a longer one is broken with a hyphen, never leaving one letter alone on a line.

## v1.0.14 (2026-12-23)

New: a week view and a day view with the hours, next to the month. Swipe between weeks or days, tap an event to open it, or tap an empty hour to add one.

## v1.0.13 (2026-12-23)

The app lock's settings now say correctly that your phone checks the fingerprint.

## v1.0.12 (2026-12-23)

Fixed: after changing a single occurrence, or the time of an event, the event's page kept showing the old title and time. Long messages are no longer cut off with large text.

## v1.0.11 (2026-12-23)

Fixed: at large text, the start and the time zone were cut off on the page for a new event.

## v1.0.10 (2026-12-22)

add and remove guests of your own events, in calendars that have their own e-mail address. Everyone's answer is kept. Your calendar's server sends the invitations, when it offers that.

## v1.0.9 (2026-12-22)

Tapping the tab you are already on scrolls its list back to the top.

## v1.0.8 (2026-12-21)

Messages (for example "Couldn't save it") now sit above the tab bar and show their whole text. Reminders that came due while the phone was asleep show as soon as it wakes up.

## v1.0.7 (2026-12-16)

Security and fixes: the app lock is harder to get around (the PIN key is also protected by a secret in the keyring; deleting the app's files no longer turns the lock off or skips the wait after wrong PINs; DateCtrl locks when the phone's screen locks or the phone sleeps; "Forgot PIN?" now asks for the phone's password). No core dumps. The Custom repeat sheet shows its buttons without scrolling, and PINs of 10 to 12 digits fit the screen.

## v1.0.6 (2026-12-16)

Privacy and polish: data the app keeps (history, recents, saved forecasts and similar) is now encrypted at rest with a key in your keyring; GalleryCtrl no longer leaves thumbnails of vaulted or deleted photos behind; lower idle CPU in SkyCtrl; layout fixes found in the final review.

## v1.0.5 (2026-12-15)

The floating tab bar sits lower: 12 px above the bottom edge instead of higher up, with lists, mini player, buttons and toasts moved along.

## v1.0.4 (2026-12-15)

Fixes from a security review and testing on a real phone: the app lock checks one PIN at a time (also for Enter on a keyboard), plus app-specific fixes listed in the commits.

## v1.0.3 (2026-12-15)

Full review: memory leaks fixed, lower idle battery use, smoother scrolling with the Android blur, text grows with the system text size, no keyboard popping up on page open, a "Run in the background" switch where the app can run in the background, translations and dates in your language, and many smaller look and stability fixes.

## v1.0.2 (2026-12-14)

Screens line up with the Android app: content and top bars 20 px from both edges, no doubled top bar padding.

## v1.0.1 (2026-12-14)

The Ctrl Tonal look of the Android app (colours from one tone, floating tab bar, Agenda ring, new cards and top bars, new app icon, system fonts) and the Android 0.13.1 security fix: reminder notification actions carry a secret, so other apps can't cancel or move your snoozes.

## v1.0.0 (2026-12-14)

First release.
