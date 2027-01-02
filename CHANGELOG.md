# Changelog

What changed in each release of DateCtrl for Linux, newest first. Every release on the [Releases page](https://github.com/VoidedKN0X/DateCtrl-Linux/releases) has the same notes, with the download and its SHA-256.

This file follows the release list in the app's AppStream metadata (`data/com.vknxworks.DateCtrl.metainfo.xml`), which is what GNOME Software shows.

## v1.0.30 (2027-01-02)

**Fixed:** a typed time or number could be saved as another one. 71 as the hour became 23, and a repeat or a reminder took the nearest number without a word. Now the field turns red, a line says what is wrong, and OK waits until it is right. Please look once at events whose time you typed in.

**Fixed:** in the sheet for a custom repeat, scrolling with a finger that began on a number changed it on the way.

**Fixed:** tapping an hour, a minute or another number opens the on-screen keyboard. And confirming a custom repeat could end the app while the cursor was still in the number.

**Improved:** With the phone on its side and the keyboard open, a long title takes one line instead of two, and the field you type in stays in sight in a few more cases.

**Under the hood:** the libraries for the connection to the keyring are up to date. A file that is being saved for the first time at the very moment it is read is no longer taken for a damaged one.

## v1.0.29 (2026-12-31)

**Fixed: a rare crash.** DateCtrl could, rarely, close by itself while a window to save a file closed.

Nothing else in it is different to use.

Seen on a PC with the phone's system: a settings file saved, cancelled and replaced; a new event with every third day, ten times and a guest, an existing event and a calendar changed, saved and read back; every page in German and French on a screen of 360 points; at rest at most 10 ms of processor time in 30 seconds. On a Fairphone 6: the update from 1.0.28 with a PIN, a wrong and the right PIN, and three fresh starts. Not tried: the window to save a file on the phone itself. The crash was too rare to show that it is gone in the app itself.

## v1.0.28 (2026-12-31)

**Fixed: "Forgot PIN?" asks the keyring first.** When the keyring's password question was closed or not answered, DateCtrl's settings were already reset although the app lock stayed on. Now nothing is erased until the keyring is open.

**Better: the month.** The number of the day stands in the middle of its circle. The birthday cake is a little smaller, so the dots under it stay clear at a large text size.

Tested on a Fairphone 6: updating over 1.0.27 with an app PIN, a wrong and a right PIN, and five starts from the lock page. "Forgot PIN?" with the keyring's question closed, unanswered and answered late was tested on a PC with the phone's system. Not tried: turning the phone itself and a real finger on the screen.

## v1.0.27 (2026-12-30)

**Fixed: "Quick add" was a line too short.** On a phone its buttons stood on the bottom edge of the screen; now the whole sheet is in sight.

**New event:** "Ends" stands right under "Starts".

**Large text:** the hints in empty fields get smaller instead of being cut off, a choice on two lines is centred, and the text on the PIN page keeps clear of the edges of the screen.

Tested on a Fairphone 6: updating over 1.0.26 with an app PIN, a wrong and a right PIN, five starts from the lock page, and large text. The rest was seen in the same system on a PC, with a made-up calendar; the start was repeated 200 times there. Turning the phone itself and a finger on the screen were not tried.

## v1.0.26 (2026-12-30)

**Fixed: a keyring that answers late.** If your phone's keyring still waits for its password when you type your PIN, the lock page now says "Waiting for the keyring" and DateCtrl opens by itself as soon as the password is given. Before, it gave up and you had to type the PIN again.

**Large text:** long titles of pages and sheets, and the headings above lists, show their whole text on more lines instead of ending in "…". On a phone on its side, "Quick add" keeps the field you type in on the screen: its explanation scrolls now.

Tested on a Fairphone 6: updating over 1.0.25 with an app PIN, a wrong and a right PIN, five starts from the lock page, and large text. The rest was seen in the same system on a PC, with a made-up calendar; the start was repeated 200 times there. Turning the phone itself and a finger on the screen were not tried.

## v1.0.25 (2026-12-30)

With the phone on its side, the page for your PIN goes back to its top after a wrong PIN, so you see "Wrong PIN" or how long to wait. Before, that text stayed out of sight when you had scrolled down to the lower digits. When you close the question for the phone's password after "Forgot PIN?", DateCtrl says that nothing was deleted and you can go on with your PIN. At a large text size, a long month name gets smaller letters instead of being broken in two. Checked on a Fairphone 6 with made-up data and a test build of the same code: updated from 1.0.24 with a PIN, a wrong PIN refused, "Forgot PIN?" refused, PIN changed, after a restart the old one is refused and the new one opens. On a PC with the phone's system: the lock page on its side at two text sizes with wrong PINs, the wait and the right PIN, "Forgot PIN?" in every way with a stand-in for the phone's password, the month names in German, and 100 starts with and without a PIN. Not tried: turning the phone itself, a real finger.

## v1.0.24 (2026-12-29)

An event's page also scrolls when your finger starts on the description; before, that marked the text. A tap or click in a long description no longer makes the page jump. With a mouse you can still mark text. Scrolling by finger was tested on a PC with a simulated touch screen, not yet with a real finger on the phone.

## v1.0.23 (2026-12-29)

Long descriptions: when you typed past the bottom of the screen in the description of an event, the page stayed where it was and you no longer saw what you wrote. Now the page follows the line you type. In a low window (the phone on its side, with the keyboard open) the tab bar steps aside and the month ends above it, the search field of the Agenda stands at the top, and the field you type in comes back into sight when you turn the phone. Tested on a PC with the phone's system, at normal and double text size; typing a long description and the update from 1.0.22 with an app PIN, a change of the PIN and a restart were also checked on a Fairphone 6. Not tried: typing with the phone's own keyboard while it lies on its side.

## v1.0.22 (2026-12-28)

The PIN of the app lock is now saved more carefully: if the phone's storage is full or the keyring doesn't take it, the change is refused, DateCtrl says so and your old PIN keeps working. A rare case in which the app wouldn't have opened is gone; it was found by reading the code and never seen in DateCtrl. Found by testing on a PC; the update, a change of the PIN, opening with the new PIN after a restart and a new event were also checked on a Fairphone 6.

## v1.0.21 (2026-12-28)

"Show 12 more months" at the end of the Agenda no longer takes you back to today: your place stays, with the new months below it. A page also comes up to date when a finger stays on the screen.

## v1.0.20 (2026-12-27)

A change that came in while you swiped to another month, week or day no longer sends you back to the page before, and the title and the page belong together again (in 1.0.19 this went wrong, in the week and day views on a Fairphone 6 too). At midnight every page marks the new day as today, also the agenda, and the week and day when you come back to them. When you make or change an event with very large text, "Start" and "End" are whole words and the date and time stand under each other. When the app lock comes on while your PIN is being checked or while "Turn off app lock" is still at work, the lock now stays on and the PIN is asked again; before, the lock could go off anyway (found by reading the code). Unlocking with your fingerprint: the app asks for your finger on every lock while it is in front, stops asking when you leave it, and tries once more when another program has the reader. Before, the reader could stay busy after you left, so that nothing else could use it. After this update the app asks for your PIN once before your fingerprint opens it again. When the app locks while you are changing your PIN and a finger opens it again, the current PIN is asked first once more; before, a new PIN could be set without it. When you turn on "Unlock with fingerprint" and leave Settings before you touch the reader, the question for your finger ends; before, it went on, and a later touch still turned it on. The dots of a long PIN fit on the screen with very large text too, and the delete key of the PIN page has a name for screen readers. Short messages at the bottom are no longer broken inside a word, and long ones stay inside their frame. With very large text, pages are no longer wider than the screen: long words go on a second line.

Checked on a PC with the phone's system: swiping through months, weeks and days with changes coming in at every moment, midnight in every view, the pages at three text sizes in four languages, the lock while the PIN is being changed, and the fingerprint with a stand-in reader. Checked on a Fairphone 6: the update keeps your PIN, a wrong one is refused, changing it, the app locks when another app covers it, and swiping months, weeks and days, with the title and the page together. Not tried: a real finger, a screen reader.

## v1.0.19 (2026-12-26)

**Fixed:** DateCtrl now says so when a setting can't be saved, for example because the phone's storage is full, and shows the setting as it really is. A snoozed reminder that couldn't be saved is named in Settings (only checked by an automatic test). Turning on fingerprint unlock asks for your PIN first. Tried on the phone with a made-up calendar: a setting that couldn't be saved and the update from 1.0.18 with a PIN. The fingerprint part was tried with a stand-in reader, not with a real finger.

## v1.0.18 (2026-12-25)

**Fixed:** a damaged settings, reminder or lock file is no longer written over: it is kept under another name and you are told once, and the app lock stays on. "Forgot PIN?" now says so when the old settings couldn't be removed. The keys of the PIN page no longer move when a message appears.

**New:** haptic feedback in the same places as the Android version. It follows the phone's own feedback setting.

Tested on a Fairphone 6 with a made-up calendar: a damaged reminder file and lock files, a silent keyring, the PIN page, and updating from 1.0.17 with a PIN set. A damaged settings file was only tried in automatic tests. The haptics were checked without anyone feeling them on the phone.

## v1.0.17 (2026-12-24)

**Fixed:** the app lock now covers everything of DateCtrl, open dialogs included. After unlocking, what was open is still there.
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

**New:** add and remove guests of your own events, in calendars that have their own e-mail address. Everyone's answer is kept. Your calendar's server sends the invitations, when it offers that.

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
